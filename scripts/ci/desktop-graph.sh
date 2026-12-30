#!/usr/bin/env bash
set -euo pipefail

# Targeted fetch alone can miss archives resolved for the release features
# (e.g. schannel on a Linux host targeting MSVC). Resolve the same graph as
# the offline inventory while dependency downloads are still allowed.
cargo fetch --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --target "$1"
(
  cd apps/desktop/src-tauri
  cargo tree --locked --workspace --target "$1" --edges normal,build --features tauri/custom-protocol >/dev/null
)
