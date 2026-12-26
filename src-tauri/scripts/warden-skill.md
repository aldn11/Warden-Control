---
name: warden
description: Operate on remote SSH hosts through Warden Control's Embedded Local Shell (`warden-ai` / Internal MCP Server) with AST policy enforcement, live terminal mirroring, and human approval gates. Invoke as `/warden <task>` to perform a task on active Warden sessions.
---

# Warden Control Remote Operations (`/warden`)

Use this skill whenever the user invokes `/warden` (for example, `/warden check disk space on prod` or `/warden restart nginx on web-01`) or asks to inspect or manage remote servers connected in **Warden Control**.

## 1. Discover Active Sessions First

Before running any remote action, discover the currently active, AI-enabled SSH sessions and their security policies:

- If Warden Control's MCP server is attached directly to your CLI, call `get_warden_context` or `list_active_sessions`.
- Otherwise (works in **any** AI CLI running inside Warden Control's Embedded Local Shell), run:

```sh
warden-ai context
```

This reports:
- Active AI-enabled SSH sessions (`id`, `shortId`, `label`, `host`, `port`)
- Each session's `aiPolicy` (`READ_ONLY` or `READ_WRITE_GATED`)
- Any folder restriction (`aiAllowedRoot`)
- Available tools and schemas

> If `warden-ai` reports that it must run inside a Warden Control Embedded Local Shell, tell the user to run their AI CLI inside a **Local Shell** tab inside Warden Control.

## 2. How to Invoke Warden Tools

Never invoke raw `ssh`, `scp`, or `sftp` directly. Always operate through Warden Control so every action is AST-checked, audited, and mirrored into the remote terminal tab.

If MCP tools are directly available, call them by name (`list_active_sessions`, `run_command`, `read_file`, `list_directory`).
Otherwise, invoke them via `warden-ai call`:

```sh
# List active AI-enabled SSH sessions
warden-ai sessions

# Run a remote command on a parallel SSH exec channel (mirrored live in the tab)
warden-ai call run_command '{"session_id":"<session_id_or_short_id>","command":"uname -a && df -h"}'

# Run a command in a specific working directory
warden-ai call run_command '{"session_id":"<session_id_or_short_id>","command":"git status","cwd":"/srv/app"}'

# List a remote directory via SFTP
warden-ai call list_directory '{"session_id":"<session_id_or_short_id>","path":"/var/log"}'

# Read a remote text file via SFTP
warden-ai call read_file '{"session_id":"<session_id_or_short_id>","path":"/etc/os-release"}'
```

## 3. Respect Security Policies & Approval Gates

- **Default `OFF`:** Every new SSH session starts with `AI Access Policy = OFF` and is hidden from AI tools. If no sessions appear (or the requested host is missing), ask the user to switch that SSH tab's AI policy to `READ_ONLY` or `READ_WRITE_GATED` in Warden Control.
- **`READ_ONLY`:** Only AST-verified read-only commands are permitted. Write/mutating commands will be rejected until the user switches the tab to `READ_WRITE_GATED`.
- **`READ_WRITE_GATED`:** Read-only commands execute automatically; mutating commands pause synchronously at Warden's **Approval Gate** until the user clicks **Approve**, **Edit & Approve**, or **Deny**. Commands requiring `sudo` trigger Warden's native **Sudo Prompt** (never ask the user to paste passwords into chat).
- **Folder Scope (`aiAllowedRoot`):** If a session specifies `aiAllowedRoot`, keep all `read_file`, `list_directory`, and `run_command` paths within that root directory.

## 4. Handling the User's Request

1. Treat any instructions following `/warden` as the goal to execute on the remote host(s).
2. Match the requested host against the discovered sessions (`label`, `host`, or `shortId`).
3. If multiple AI-enabled sessions exist and the target host is ambiguous, list the sessions and ask the user which one to target before executing mutating commands.
4. Prefer read-only inspection first to gather facts before proposing or running state-changing commands.
5. Summarize the remote command results clearly and concisely for the user.
