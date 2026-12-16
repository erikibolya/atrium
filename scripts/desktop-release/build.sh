#!/usr/bin/env bash
# Project-local wrapper for P6-07 desktop debug/release builds (process-local PATH only).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
if [ -x "$ROOT/.tools/win-x64/node/node.exe" ]; then
    PATH="$ROOT/.tools/win-x64/node:$PATH"
fi
if [ -x "$ROOT/.tools/linux-x64/node/bin/node" ]; then
    PATH="$ROOT/.tools/linux-x64/node/bin:$PATH"
fi
exec node "$ROOT/scripts/desktop-release/build.mjs" "$@"
