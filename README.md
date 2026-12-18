# Warden Control

Linux-first desktop remote session manager (built for the **Omarchy / Hyprland** ecosystem) powered by **Tauri v2**, **Rust**, **TypeScript**, **React**, **Tailwind CSS**, and **xterm.js**.

> **Language Policy:** English is the official language of this project (code, UI copy, docs, comments, tests, and commits).

## Features (V1 — In Development)

- **Encrypted Vault:** Local SQLite database with `Argon2id` key derivation and `AES-256-GCM` encryption (protected by a Master Password, `zeroize` memory scrubbing, and portable single-file backup/restore).
- **User Credentials & Session Bookmarks:** Reusable credentials (password, local SSH key path, or private key imported into the Vault) and multi-protocol catalog (`SSH`, `SFTP`, `Shell` in V1; additional protocols prepared for V2+).
- **SSH Terminal & Embedded Local Shell:** Multi-tab `xterm.js` backed by `russh` and `portable-pty`, responsive resizing (`SIGWINCH`), and Wayland clipboard support.
- **Omarchy Theme Sync:** Real-time synchronization with `~/.config/omarchy/current/theme/` plus built-in themes (Tokyo Night, Catppuccin Mocha, Gruvbox Dark, Nord, Rose Pine).

## Development Requirements (Arch Linux / Omarchy)

- Rust (`rustc`, `cargo`, `clippy`, `rustfmt`)
- Node.js + npm
- Tauri v2 system libraries: `webkit2gtk-4.1`, `gtk3`, `openssl`, `libappindicator-gtk3`

## Commands

```bash
# Install frontend dependencies
npm install

# Run in development mode
npm run tauri dev

# Run full quality gate (Rust fmt/clippy/test + TS typecheck/lint/build)
npm run check

# Run frontend unit tests
npm run test
```
