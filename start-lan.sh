#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"

if [ ! -f "$ROOT_DIR/apps/web/dist/index.html" ]; then
  npm --prefix "$ROOT_DIR/apps/web" run build
fi

KG_BIN="${KG_BIN:-$ROOT_DIR/target/debug/kg}"
if [ -x "$KG_BIN" ]; then
  "$KG_BIN" serve --addr 127.0.0.1:7420 &
elif command -v cargo >/dev/null 2>&1; then
  cargo run --locked -p kg-cli -- serve --addr 127.0.0.1:7420 &
else
  printf 'kg backend not found: build target/debug/kg or install Rust/Cargo\n' >&2
  exit 1
fi
BACKEND_PID=$!
trap 'kill "$BACKEND_PID" 2>/dev/null || true' EXIT INT TERM

npm --prefix "$ROOT_DIR/apps/web" run dev:lan -- "$@"
