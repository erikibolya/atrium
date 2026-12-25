"""Verify the optional Atrium development worker with an isolated child environment."""

import subprocess
import sys


PROBE = r"""
set -eu
test "$(id -u)" != 0
test -x /opt/atrium/bin/atrium-worker
test -x /opt/atrium/bin/atrium-renderer-static-html
test -r /opt/atrium/bin/atrium-modulator/profile.json
test ! -w /opt/atrium/bin
cd "$HOME"
git --version
bwrap --version
node -e 'if (process.versions.node.split(".")[0] !== "24") process.exit(1)'
npm --version
test ! -w "$(command -v node)"
rustc --version
cargo --version
test ! -w "$(rustc --print sysroot)/bin/cargo"
test ! -w "$(command -v sccache)"
sccache --version | grep 'sccache 0.23.0'
export CARGO_INCREMENTAL=0 RUSTC_WRAPPER="$(command -v sccache)"
export SCCACHE_DIR="$HOME/atrium-sccache" SCCACHE_CACHE_SIZE=20G SCCACHE_SERVER_UDS="$HOME/sccache.sock"
mkdir src
printf '[package]\nname="worker_probe"\nversion="0.1.0"\nedition="2024"\n' >Cargo.toml
printf '[toolchain]\nchannel="stable"\n' >rust-toolchain.toml
printf '#[test] fn worker_can_link() { assert_eq!(2 + 2, 4); }\n' >src/lib.rs
cargo fmt --all
cargo fmt --all -- --check
cargo clippy --offline --workspace --all-targets -- -D warnings
cargo test --offline --workspace --all-targets
cargo build --offline --lib --target-dir first
cargo build --offline --lib --target-dir second
test -S "$SCCACHE_SERVER_UDS"
test -d "$SCCACHE_DIR"
sccache --show-stats | grep -E '^Cache hits +[1-9][0-9]* *$'
sccache --show-stats | grep -E '^Max cache size +20 GiB'
sccache --stop-server
printf '{"name":"worker-probe","private":true,"scripts":{"test":"node --test"}}\n' >package.json
printf 'require("node:test")("worker can run Node", () => {});\n' >worker.test.cjs
npm test --offline
"""


def main(image: str) -> None:
    default_path = "/usr/local/bin:/usr/bin:/bin"
    for user, path in ((None, default_path), ("1000:1000", f"/usr/local/cargo/bin:{default_path}")):
        command = [
            "docker", "run", "--pull=never", "--rm", "--network=none", "--read-only",
            "--cap-drop=ALL", "--security-opt=no-new-privileges", "--cpus=1",
            "--pids-limit=96", "--memory=1g", "--tmpfs",
            "/tmp:rw,exec,nosuid,nodev,size=128m,mode=1777",
        ]
        if user:
            command.extend(["--user", user])
        command.extend([
            "--entrypoint", "/usr/bin/env", image, "-i", "HOME=/tmp",
            f"PATH={path}", "/bin/sh", "-c", PROBE,
        ])
        subprocess.run(command, timeout=60, check=True)
        print(f"Isolated Rust and Node checks passed: {user or 'image user'}")


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        raise SystemExit("usage: python3 deploy/worker/smoke-toolchain.py LOCAL_IMAGE")
    main(sys.argv[1])
