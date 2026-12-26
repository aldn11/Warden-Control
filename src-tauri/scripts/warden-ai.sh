#!/usr/bin/env sh
set -eu

require_embedded_env() {
  if [ -z "${WARDEN_MCP_URL:-}" ] || [ -z "${WARDEN_MCP_TOKEN:-}" ]; then
    echo "warden-ai must be run inside a Warden Control Embedded Local Shell." >&2
    exit 1
  fi
}

install_warden_skill() {
  home_dir="${HOME:-}"
  if [ -z "$home_dir" ]; then
    echo "HOME environment variable is not set; cannot install /warden skill." >&2
    exit 1
  fi
  script_dir="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"
  skill_src="${script_dir}/warden-skill.md"
  if [ ! -r "$skill_src" ]; then
    echo "Bundled /warden skill template not found at: $skill_src" >&2
    exit 1
  fi
  for rel in \
    ".agents/skills/warden/SKILL.md" \
    ".claude/skills/warden/SKILL.md" \
    ".codex/skills/warden/SKILL.md" \
    ".gemini/antigravity-cli/skills/warden/SKILL.md"
  do
    target="${home_dir}/${rel}"
    mkdir -p "$(dirname "$target")"
    cp "$skill_src" "$target"
    printf 'Installed /warden skill: %s\n' "$target"
  done
}

format_mcp_output() {
  resp="$1"
  if command -v jq >/dev/null 2>&1; then
    if printf '%s' "$resp" | jq -e '.error != null or (.result.isError == true)' >/dev/null 2>&1; then
      printf '%s' "$resp" | jq -r '.error.message // .result.content[0].text // .' >&2
      return 1
    fi
    printf '%s' "$resp" | jq -r '.result.content[0].text // .'
    return 0
  elif command -v python3 >/dev/null 2>&1; then
    printf '%s' "$resp" | python3 -c '
import json, sys
data = json.load(sys.stdin)
if data.get("error"):
    print(data["error"].get("message", json.dumps(data["error"])), file=sys.stderr)
    sys.exit(1)
res = data.get("result", {})
content = res.get("content") or []
text = content[0].get("text") if content and isinstance(content[0], dict) else None
if res.get("isError"):
    print(text if text is not None else json.dumps(res, indent=2), file=sys.stderr)
    sys.exit(1)
print(text if text is not None else json.dumps(res, indent=2))
'
    return $?
  fi
  printf '%s\n' "$resp"
}

write_curl_auth_config() {
  cfg_path="$1"
  printf 'header = "Authorization: Bearer %s"\n' "$WARDEN_MCP_TOKEN" > "$cfg_path"
}

call_mcp() {
  tool_name="$1"
  if [ $# -ge 2 ] && [ -n "$2" ]; then
    args_json="$2"
  else
    args_json="{}"
  fi
  payload="{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"${tool_name}\",\"arguments\":${args_json}}}"
  old_umask="$(umask)"
  umask 077
  hdr_file="$(mktemp "${TMPDIR:-/tmp}/warden-mcp-hdr.XXXXXX")"
  umask "$old_umask"
  trap 'rm -f "$hdr_file"' EXIT INT TERM
  write_curl_auth_config "$hdr_file"
  if ! resp=$(printf '%s' "$payload" | curl -fsS -X POST "$WARDEN_MCP_URL" \
    -K "$hdr_file" \
    -H "Content-Type: application/json" \
    -H "Expect:" \
    --data-binary @- 2>&1); then
    rm -f "$hdr_file"
    echo "Failed to reach Warden Internal MCP Server at $WARDEN_MCP_URL: $resp" >&2
    echo "Hint: If your AI CLI runs commands in a network sandbox, localhost requests may fail with 'Operation not permitted'. Launch Codex with 'warden-ai codex' or configure stdio MCP via 'warden-ai mcp-config'." >&2
    exit 1
  fi
  rm -f "$hdr_file"
  trap - EXIT INT TERM
  if [ "${WARDEN_AI_RAW:-0}" = "1" ]; then
    printf '%s\n' "$resp"
  else
    format_mcp_output "$resp"
  fi
}

run_mcp_stdio() {
  old_umask="$(umask)"
  umask 077
  lock_dir="$(mktemp -d "${TMPDIR:-/tmp}/warden-stdio-lock.XXXXXX")"
  hdr_file="$lock_dir/curl.cfg"
  write_curl_auth_config "$hdr_file"
  umask "$old_umask"
  trap 'rm -rf "$lock_dir"' EXIT INT TERM
  while IFS= read -r line || [ -n "$line" ]; do
    [ -z "$line" ] && continue
    (
      resp=$(printf '%s' "$line" | curl -sS --max-time 600 -X POST "$WARDEN_MCP_URL" \
        -K "$hdr_file" \
        -H "Content-Type: application/json" \
        -H "Expect:" \
        --data-binary @- 2>/dev/null || true)
      if [ -n "$resp" ]; then
        while ! mkdir "$lock_dir/out" 2>/dev/null; do
          sleep 0.01
        done
        printf '%s\n' "$resp"
        rmdir "$lock_dir/out" 2>/dev/null || true
      fi
    ) &
  done
  wait
}

cmd="${1:-context}"
case "$cmd" in
  context|status)
    require_embedded_env
    call_mcp "get_warden_context" "{}"
    ;;
  sessions)
    require_embedded_env
    call_mcp "list_active_sessions" "{}"
    ;;
  call)
    require_embedded_env
    shift || true
    if [ $# -lt 1 ]; then
      echo "Usage: warden-ai call <tool_name> [json_arguments]" >&2
      exit 2
    fi
    call_mcp "$1" "${2:-}"
    ;;
  mcp-stdio)
    require_embedded_env
    run_mcp_stdio
    ;;
  codex)
    require_embedded_env
    shift || true
    if ! command -v codex >/dev/null 2>&1; then
      echo "codex CLI not found in PATH." >&2
      exit 127
    fi
    exec codex \
      -c 'mcp_servers.warden_control.command="warden-ai"' \
      -c 'mcp_servers.warden_control.args=["mcp-stdio"]' \
      -c 'mcp_servers.warden_control.env_vars=["WARDEN_MCP_URL","WARDEN_MCP_TOKEN","WARDEN_CONTROL_EMBEDDED","PATH"]' \
      -c 'mcp_servers.warden_control.tool_timeout_sec=300' \
      "$@"
    ;;
  mcp-config)
    require_embedded_env
    fmt="${2:-stdio}"
    case "$fmt" in
      codex|toml)
        cat <<'EOF'
# Add to ~/.codex/config.toml (works automatically inside Warden Control's Embedded Local Shell):
[mcp_servers.warden_control]
command = "warden-ai"
args = ["mcp-stdio"]
env_vars = ["WARDEN_MCP_URL", "WARDEN_MCP_TOKEN", "WARDEN_CONTROL_EMBEDDED", "PATH"]
tool_timeout_sec = 300
EOF
        ;;
      http)
        cat <<EOF
{
  "mcpServers": {
    "warden-control": {
      "url": "$WARDEN_MCP_URL",
      "headers": {
        "Authorization": "Bearer \$WARDEN_MCP_TOKEN"
      }
    }
  }
}
EOF
        ;;
      *)
        cat <<'EOF'
{
  "mcpServers": {
    "warden-control": {
      "command": "warden-ai",
      "args": ["mcp-stdio"]
    }
  }
}
EOF
        ;;
    esac
    ;;
  install-skill)
    install_warden_skill
    ;;
  help|-h|--help)
    cat <<'EOF'
warden-ai — Warden Control Embedded Local Shell helper

Commands:
  warden-ai context                Show Warden environment, AI-enabled SSH sessions, policies, folder scopes, and tools
  warden-ai sessions               List AI-enabled active SSH sessions
  warden-ai call <tool> [json]     Invoke a Warden MCP tool directly (e.g. run_command, read_file, list_directory)
  warden-ai mcp-stdio              Run a stdio MCP bridge forwarding JSON-RPC to the active Warden MCP server
  warden-ai codex [args...]        Launch Codex CLI with the Warden Control MCP server pre-attached
  warden-ai mcp-config [codex|stdio|http]  Print MCP configuration snippets for external AI CLIs
  warden-ai install-skill          Install the default /warden Agent Skill into standard AI CLI skill directories
EOF
    ;;
  *)
    echo "Unknown subcommand: $cmd (try 'warden-ai help')" >&2
    exit 2
    ;;
esac
