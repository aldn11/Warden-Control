# Warden Control

A Linux-first desktop remote session manager and **secure MCP control plane** for local AI agents — built natively for the **Omarchy / Hyprland** ecosystem.

Warden Control brings encrypted credential management, multi-tab SSH/SFTP workflows, live host telemetry, and deterministic, human-in-the-loop AI agent governance into a single fast, native desktop workspace powered by **Tauri v2**, **Rust**, **TypeScript**, **React**, **Tailwind CSS**, and **xterm.js**.

> **Language Policy:** English is the official language of this project (source code, UI copy, comments, tests, commits, and documentation).

---

## Key Capabilities

### Remote Workspace & Vault
- **Encrypted Portable Vault:** Local SQLite database (`$XDG_DATA_HOME/warden-control/vault.db`) protected by a Master Password with `Argon2id` key derivation, `AES-256-GCM` encryption, `zeroize` memory scrubbing, optional inactivity auto-lock (disabled by default), and single-file backup/restore.
- **Reusable Credentials & Session Bookmarks:** Manage shared credentials (password, local SSH key path, or private key imported encrypted into the Vault) alongside a 10-protocol session catalog (`SSH`, `SFTP`, and `Shell` active in V1; additional protocols structured in the architecture) with customizable default ports and double-click connect.
- **SSH Terminal & Embedded Local Shell:** Multi-tab `xterm.js` backed by `russh` and `portable-pty`, responsive `SIGWINCH` resizing, TOFU SSH host key verification, and Wayland clipboard support (`Ctrl+Shift+C` / `Ctrl+Shift+V`).
- **Integrated SFTP Browser + Follow Folder:** Automatic SFTP sidebar synchronized with terminal directory navigation (`OSC 7` + heuristic fallback with lock/unlock toggle), drag-and-drop upload, download, create/rename/delete, and a built-in remote file quick editor.
- **Non-Intrusive Host Telemetry:** Real-time OS, CPU %, RAM, network Up/Down, current user, and disk usage over a parallel SSH `exec` channel — compatible with standard Linux servers and Termux (Android), degrading silently on network devices and Windows SSH.
- **Terminal Semantic Highlighting:** Built-in color-coding for log levels (`INFO`, `WARN`, `ERROR`, `OK`), CLI flags, IP addresses, and file paths with per-tab toggle and custom regex rules.
- **Encrypted Macros:** Manual authoring and terminal keystroke recording, stored encrypted in the Vault and triggered via double-click or TUI-safe keyboard shortcuts.

### Agentic Control Plane (MCP + Security)
- **Active Sessions & Default-OFF Policy:** Every SSH session starts with `AI Access Policy = OFF` and can be switched per tab to `READ_ONLY` or `READ_WRITE_GATED`.
- **Scoped Local MCP Server:** Localhost MCP server protected by a per-run ephemeral Bearer token, automatically injected only into the **Embedded Local Shell** (`WARDEN_MCP_URL`, `WARDEN_MCP_TOKEN`, `WARDEN_CONTROL_EMBEDDED=1`). Exposes `list_active_sessions`, `run_command`, `read_file`, and `list_directory`.
- **AST Security Engine (`tree-sitter-bash`):** Deterministic shell AST parsing against a strict read-only allowlist (never regex blacklists). Compound commands, redirections, subshells, and mutating commands always require human approval.
- **Parallel Execution & Live Command Mirroring:** AI commands run on a parallel SSH `exec` channel (never colliding with interactive `vim`/`htop` PTY sessions) and mirror live `[AI] $ command` blocks directly into the remote tab.
- **Synchronous Approval Gate:** Pauses gated write commands in the UI with **Approve**, **Edit & Approve**, and **Deny** actions, automatically cancelling pending approvals if the tab closes.
- **Themed `sudo` Elevation Prompt:** Prompts for elevation passwords in a keyboard-focused modal matching the active desktop theme, injects via `sudo -S` on stdin, scrubs memory with `zeroize`, and strips password echo from mirroring, audit logs, and LLM responses.
- **AI Action Audit Log:** Persists every AI execution attempt (timestamp, session/host, command, edited command, AST classification, decision, exit code) in the local database with a filterable viewer (`Ctrl+Shift+A`).

### Omarchy / Hyprland Native Experience
- **Live Theme Sync:** File watcher on `~/.config/omarchy/current/theme/` synchronizing CSS variables and the `xterm.js` ANSI palette in real time, alongside 5 built-in themes (Tokyo Night, Catppuccin Mocha, Gruvbox Dark, Nord, Rose Pine).
- **Native Linux Packaging:** FreeDesktop `.desktop` launcher entry, hicolor SVG/PNG icons, and Arch Linux `PKGBUILD`.

---

## Keyboard Shortcuts

All application shortcuts are TUI-safe (never intercepting `Ctrl+C`, `Ctrl+B`, `Ctrl+W`, `Ctrl+R`, etc.):

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+B` | Toggle sidebar |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Switch sidebar tab (Sessions / SFTP / Macros) |
| `Ctrl+Shift+T` | Open new Embedded Local Shell tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous session tab |
| `Ctrl+Shift+A` | Open AI Action Audit Log |
| `Ctrl+,` | Open Theme Selector |
| `Ctrl+0` | Reset terminal zoom |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / Paste in terminal (Wayland) |

---

## Installation on Arch Linux / Omarchy

### Build and Install with `makepkg`

```bash
git clone <repository-url> warden-control
cd warden-control/packaging/arch
makepkg -si
```

This builds the frontend and Rust release binary, installs `/usr/bin/warden-control`, registers `/usr/share/applications/warden-control.desktop`, and installs icons into `/usr/share/icons/hicolor/`. **Warden Control** will appear automatically in the Omarchy app launcher.

### Wayland / Hyprland Note

On certain GPU drivers with WebKitGTK on Wayland, if you encounter blank rendering or compositor glitches, launch with:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 warden-control
```

---

## Development

### Requirements (Arch Linux / Omarchy)

- Rust toolchain (`rust`, `cargo`, `clippy`, `rustfmt`)
- Node.js + npm
- Tauri v2 system libraries: `webkit2gtk-4.1`, `gtk3`, `openssl`, `hicolor-icon-theme`

### Commands

```bash
# Install frontend dependencies
npm install

# Run in development mode
npm run tauri dev

# Run full quality gate (Rust secret check, fmt, clippy, tests + TS typecheck, eslint, vitest, vite build)
npm run check

# Run frontend unit tests only
npm run test

# Run Rust unit/integration tests only
cargo test --manifest-path src-tauri/Cargo.toml
```
