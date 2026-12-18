#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> [1/6] Rust fmt"
(cd src-tauri && cargo fmt --check)

echo "==> [2/6] Rust clippy"
(cd src-tauri && cargo clippy --all-targets -- -D warnings)

echo "==> [3/6] Rust tests"
(cd src-tauri && cargo test)

echo "==> [4/6] TypeScript typecheck"
npm run typecheck

echo "==> [5/6] ESLint"
npm run lint

echo "==> [6/6] Frontend build"
npm run build

echo "==> All checks passed."
