#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
unset KG_PROJETO

ADDR="${KG_ADDR:-${KG_HOST:-0.0.0.0}:${KG_PORTA:-8765}}"

if command -v kg >/dev/null 2>&1; then
  exec kg serve --addr "$ADDR"
elif [ -x "$ROOT/target/release/kg" ]; then
  exec "$ROOT/target/release/kg" serve --addr "$ADDR"
else
  exec cargo run --release -q -p kg-cli -- serve --addr "$ADDR"
fi
