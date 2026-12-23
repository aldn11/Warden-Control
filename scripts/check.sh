#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

RUN_RUST=false
RUN_FRONTEND=false

if [ $# -eq 0 ]; then
  RUN_RUST=true
  RUN_FRONTEND=true
else
  for arg in "$@"; do
    case "$arg" in
      --rust)
        RUN_RUST=true
        ;;
      --frontend)
        RUN_FRONTEND=true
        ;;
      -h|--help)
        echo "Usage: $0 [--rust] [--frontend]"
        echo "Runs all checks by default, or only the selected subset."
        exit 0
        ;;
      *)
        echo "Unknown option: $arg (expected --rust or --frontend)" >&2
        exit 2
        ;;
    esac
  done
fi

export CARGO_TARGET_DIR="$ROOT_DIR/src-tauri/target"
if [ "${CI:-false}" = "true" ]; then
  export CARGO_INCREMENTAL=0
fi

if [ "$RUN_RUST" = "true" ]; then
  echo "==> [rust 1/5] Shell & packaging script checks"
  sh -n src-tauri/scripts/warden-ai.sh
  if command -v shellcheck >/dev/null 2>&1; then
    shellcheck src-tauri/scripts/warden-ai.sh
  fi
  bash -n packaging/arch/PKGBUILD
  if grep -En -- '-H[[:space:]].*\$(\{)?WARDEN_MCP_TOKEN' src-tauri/scripts/warden-ai.sh; then
    echo "ERROR: WARDEN_MCP_TOKEN must never be passed via curl -H (leaks in /proc/<pid>/cmdline); use curl -K with a 0600 config file." >&2
    exit 1
  fi

  echo "==> [rust 2/5] Rust secret Debug derive check"
  awk '
    BEGIN { failed = 0 }
    FNR == 1 { pending_debug = 0; in_derive = 0; in_struct = 0; seen_open = 0; depth = 0 }
    {
      line = $0
      if (in_struct) {
        if (line ~ /Zeroizing</) {
          printf "ERROR: %s:%d derives Debug on a type containing Zeroizing<T>: %s\n", FILENAME, struct_line, struct_header > "/dev/stderr"
          failed = 1
        }
        tmp = line
        opens = gsub(/\{/, "", tmp)
        tmp = line
        closes = gsub(/\}/, "", tmp)
        if (opens > 0) seen_open = 1
        depth += opens - closes
        if ((seen_open && depth <= 0) || (!seen_open && line ~ /;/)) {
          in_struct = 0
          seen_open = 0
          depth = 0
        }
        next
      }

      if (line ~ /^[[:space:]]*#\[derive\(/) {
        in_derive = 1
      }
      if (in_derive) {
        if (line ~ /(^|[^A-Za-z0-9_])Debug([^A-Za-z0-9_]|$)/) {
          pending_debug = 1
        }
        if (line ~ /\)\][[:space:]]*$/) {
          in_derive = 0
        }
        next
      }

      if (line ~ /^[[:space:]]*#\[/ || line ~ /^[[:space:]]*\/\// || line ~ /^[[:space:]]*$/) {
        next
      }

      if (pending_debug && line ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?(struct|enum)[[:space:]]+/) {
        in_struct = 1
        struct_line = FNR
        struct_header = line
        pending_debug = 0
        tmp = line
        opens = gsub(/\{/, "", tmp)
        tmp = line
        closes = gsub(/\}/, "", tmp)
        seen_open = (opens > 0) ? 1 : 0
        depth = opens - closes
        if (line ~ /Zeroizing</) {
          printf "ERROR: %s:%d derives Debug on a type containing Zeroizing<T>: %s\n", FILENAME, struct_line, struct_header > "/dev/stderr"
          failed = 1
        }
        if ((seen_open && depth <= 0) || (!seen_open && line ~ /;/)) {
          in_struct = 0
          seen_open = 0
          depth = 0
        }
        next
      }

      pending_debug = 0
    }
    END { exit failed }
  ' $(find src-tauri/src -name '*.rs' | sort)

  echo "==> [rust 3/5] Rust fmt"
  (cd src-tauri && cargo fmt --check)

  echo "==> [rust 4/5] Rust clippy"
  (cd src-tauri && cargo clippy --all-targets -- -D warnings)

  echo "==> [rust 5/5] Rust tests"
  (cd src-tauri && cargo test)
fi

if [ "$RUN_FRONTEND" = "true" ]; then
  echo "==> [frontend 1/4] TypeScript typecheck"
  npm run typecheck

  echo "==> [frontend 2/4] ESLint"
  npm run lint

  echo "==> [frontend 3/4] Frontend tests"
  npm run test

  echo "==> [frontend 4/4] Frontend build"
  npx vite build
fi

echo "==> All checks passed."
