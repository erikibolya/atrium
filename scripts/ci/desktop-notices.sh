#!/usr/bin/env bash
set -euo pipefail

cargo fetch --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --target x86_64-pc-windows-msvc
for project in packages/tokens packages/annotations packages/ui apps/desktop apps/ops; do
  npm ci --prefix "$project" --include=dev --ignore-scripts --no-audit --no-fund
done

# Report every unresolved inventory. pipefail also catches a failed generator.
failed=0
check() {
  node "$@" | node "$@" --check || failed=1
}
check scripts/notices/assets.mjs
check scripts/notices/rust.mjs desktop windows
check scripts/notices/web.mjs
exit "$failed"
