#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="$ROOT_DIR/src-tauri/target"
export CARGO_INCREMENTAL=0

echo "==> [1/8] Rust secret Debug derive check"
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

echo "==> [2/8] Rust fmt"
(cd src-tauri && cargo fmt --check)

echo "==> [3/8] Rust clippy"
(cd src-tauri && cargo clippy --all-targets -- -D warnings)

echo "==> [4/8] Rust tests"
(cd src-tauri && cargo test)

echo "==> [5/8] TypeScript typecheck"
npm run typecheck

echo "==> [6/8] ESLint"
npm run lint

echo "==> [7/8] Frontend tests"
npm run test

echo "==> [8/8] Frontend build"
npx vite build

echo "==> All checks passed."
