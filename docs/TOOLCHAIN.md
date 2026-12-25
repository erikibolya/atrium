# Atrium — Toolchain Policy (P0-02)

Status: accepted policy; local bootstrap scripts are a follow-up (see §9).
Scope: Rust workspace, Node/npm frontend/extension packages, Tauri v2 desktop on Windows, WSL
worker/server development, local Postgres and CI.

## 1. Principles

- **Project-local or CI-managed only.** Do not write the Windows registry, machine/user `PATH`,
  shell profiles, global git config, WSL configuration or system packages. Do not install global
  `cargo`/`npm` tools for project work. The owner must explicitly approve any host/container
  change.
- **No dependency on host toolchain state.** The host may have partial installs (e.g. Rust under
  `%USERPROFILE%\.rustup` that is not on `PATH`). Project commands must work through the
  repository wrapper and `.tools/`, not by relying on host state.
- **CI is authoritative until the local toolchain is ready.** Green GitHub Actions on `dev`/PR is
  the acceptance gate for Rust workspace changes; desktop/extension Node checks become gates
  once P0-04 adds those jobs.
- **Everything machine-local lives in `.tools/`** (already ignored by `.gitignore`), `node_modules/`
  and build output directories. Commit lockfiles (`Cargo.lock` for the workspace binary crates and
  `package-lock.json` for npm workspaces), never `.tools/`, `.env`, keys or caches.
- Old repos `D:\dev\AgentAtrium` and `Z:\repos\redline` are read-only references. Never reuse their
  toolchain directories or mutate their files/containers.

## 2. Verified local environment (2026-12-15)

Read-only checks on this host:

| Component | Windows host | WSL `Ubuntu-24.04` | Notes / impact |
|---|---|---|---|
| OS | Windows, Git Bash | Ubuntu 24.04.5, kernel 6.18.58.1 WSL2 | WSL has `automount.enabled=false`, `interop.enabled=false`, `appendWindowsPath=false` |
| Repo access | `D:\dev\Atrium` | **No** — `/mnt/d` is an empty directory; `/mnt/d/dev/Atrium` does not exist | Worker/server checkout for WSL must be native Linux filesystem; do not edit `/etc/wsl.conf` without owner approval |
| Node / npm | `v20.11.1` / `10.2.4` | `v20.20.2` / `10.8.2` | **Too old** for current Vite 8 (`^20.19 \|\| >=22.12`), Vitest 5 (`^22.12 \|\| ^24 \|\| >=26`) and jsdom 31 (`^22.22.2 \|\| ^24.15 \|\| >=26`). Use project-local Node 24 LTS |
| Rust | `rustc 1.100.1`, `cargo 1.100.1` under `%USERPROFILE%\.cargo\bin` / `.rustup` (appeared during the check, **not on `PATH`**, not project-local) | none (`rustc`/`cargo` not found, no `~/.cargo/bin`) | Do not rely on the host install; use `.tools/` wrappers. CI Rust job is green |
| .NET | `11.0.101` | `10.0.405` | External toolchain for .NET/Blazor projects (`blazor-static` adapter); not the Atrium core |
| MSVC / Windows SDK | VS Community 2026 `18.13`, MSVC `14.52.37025` (`cl.exe`/`link.exe` present), Windows SDK `10.0.26100.0` | n/a | Installed, but not on `PATH`. Git Bash exposes GNU `link.exe` from Git's `usr/bin` — prepend MSVC per-process when building Tauri |
| WebView2 | Runtime `159.0.4402.55` installed (`EdgeWebView\Application`) | n/a | Tauri v2 prerequisite present; still configure installer bootstrapper |
| Browsers | Edge `159.0.4402.55`, Chrome installed (`C:\Program Files\Google\Chrome\Application\chrome.exe`) | none; no `xvfb-run`/Playwright cache | Extension manual smoke possible on Windows; CI e2e needs Playwright Chromium |
| NSIS / WiX | not on `PATH`; `%LOCALAPPDATA%\tauri` cache absent | n/a | Tauri CLI downloads NSIS/WiX on first bundle; no system install needed |
| Docker | CLI `29.10.1`, **Docker Desktop daemon not running** (`npipe:////./pipe/dockerDesktopLinuxEngine` missing) | Docker Engine `29.1.3` running natively; `postgres:17` image present; **no `docker compose` plugin** | WSL runs existing old container `agentatrium-db` (Postgres 17, port `5433 -> 5432`, up 8h) — leave it untouched. Compose smoke on Windows blocked until daemon is started |
| OpenCode / sandbox | n/a | `/home/erik/.local/bin/opencode`, `/usr/bin/bwrap` present; no Rust/Playwright | Worker smoke prerequisites partly present; project-local worker toolchains still needed |
| CI | GitHub Actions run #2 on `dev` (`64419c0`) **success** 2026-12-15; only the `rust` job exists (fmt/clippy/test + Postgres 17 service) | — | CI authoritative for Rust; extension/desktop jobs are a P0-04 follow-up |

## 3. Project-local layout

```
.tools/                         # gitignored (see .gitignore); never committed
  win-x64/
    rustup/                     # RUSTUP_HOME (toolchains, metadata)
    cargo/                      # CARGO_HOME (bin proxies, registry/git cache)
    node/                       # portable Node 24 LTS (node.exe, npm.cmd, ...)
    npm-cache/                  # npm_config_cache (optional isolation)
  linux-x64/
    rustup/                     # separate OS/architecture toolchain
    cargo/
    node/                       # official linux-x64 tarball
    npm-cache/
```

Keep Windows and Linux toolchains separate under the same repo tree. Never point `CARGO_HOME`,
`RUSTUP_HOME`, npm cache or build targets at `Z:`/network shares or at `/mnt/d` from WSL; keep
native checkouts/caches on local disk. Cargo targets stay in the normal workspace `target/`
(ignored); when the same checkout is ever built from both OSes, keep toolchains separate and run
`cargo clean` or use a platform-named `CARGO_TARGET_DIR` per process.

### 3.1 Environment wrapper contract

P0-02 follow-up should add repo scripts (e.g. `scripts/toolchain.sh` for Git Bash/WSL and
`scripts/toolchain.ps1` for PowerShell) that:

1. Resolve the repository root and detect `win-x64` vs `linux-x64`.
2. Export, **for the child process only**, the platform's `RUSTUP_HOME`, `CARGO_HOME`,
   `CARGO_TARGET_DIR` (if needed), `npm_config_cache`, and prepend
   `$CARGO_HOME/bin`, platform Node and (for Tauri builds on Windows) MSVC/SDK paths to `PATH`.
3. Execute a command with those variables (`scripts/toolchain.sh cargo fmt --all -- --check`), or
   start an interactive subshell (`scripts/toolchain.sh shell`).
4. Never edit `~/.bashrc`, `~/.profile`, PowerShell profiles, Windows environment variables or the
   registry. CI does not use these scripts; CI uses pinned setup actions.

## 4. Rust stable policy

- The workspace pins toolchain intent in `rust-toolchain.toml` (`channel = "stable"`, components
  `rustfmt` and `clippy`, profile `minimal`; edition 2024 requires Rust >= 1.85).
- Recommendation (P0-01/P0-04 follow-up): replace floating `channel = "stable"` with the exact
  validated stable version (e.g. `1.100.1`) once confirmed, and make CI use the same version so
  local and CI `clippy`/fmt behavior cannot drift. Until then CI's `stable` is the source of truth.
- Use `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --all-targets`. Use `cargo` subcommands (fmt/clippy/test) only; do not
  `cargo install` global tools. Tauri CLI comes from the project's npm devDependency.
- Commit `Cargo.lock` (workspace contains binaries: server, worker, renderer, CLI).

### 4.1 Windows (Git Bash) setup — project-local rustup

```bash
cd /d/dev/Atrium   # or your checkout root
ROOT="$PWD"
PLAT="$ROOT/.tools/win-x64"
mkdir -p "$PLAT/rustup" "$PLAT/cargo" "$ROOT/.tools/dl"

# 1. Download rustup-init and verify its published SHA-256
curl -fsSLo "$ROOT/.tools/dl/rustup-init.exe" https://win.rustup.rs/x86_64
curl -fsSLo "$ROOT/.tools/dl/rustup-init.exe.sha256" \
  https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe.sha256
expected=$(tr -d '[:space:]' < "$ROOT/.tools/dl/rustup-init.exe.sha256")
actual=$(sha256sum "$ROOT/.tools/dl/rustup-init.exe" | awk '{print $1}')
test "$expected" = "$actual" || { echo "rustup-init checksum mismatch"; exit 1; }

# 2. Install rustup into .tools with no PATH/profile modifications
export RUSTUP_HOME="$PLAT/rustup"
export CARGO_HOME="$PLAT/cargo"
"$ROOT/.tools/dl/rustup-init.exe" -y --no-modify-path --profile minimal --default-toolchain none

# 3. Install the toolchain/components declared by rust-toolchain.toml
export PATH="$CARGO_HOME/bin:$PATH"
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
rustup show active-toolchain   # run from repo root; should report stable-x86_64-pc-windows-msvc

# 4. Run Cargo checks with the local toolchain
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
```

`--no-modify-path` plus project-local `RUSTUP_HOME`/`CARGO_HOME` is what keeps this off the host
registry/profile. `.tools/dl/` is ignored with the rest of `.tools/`.

### 4.2 Linux / WSL setup — project-local rustup

Use the same pattern with the Linux archive (inside a native Linux checkout, see §5):

```bash
ROOT="$PWD"
PLAT="$ROOT/.tools/linux-x64"
mkdir -p "$PLAT/rustup" "$PLAT/cargo" "$ROOT/.tools/dl"

curl -fsSLo "$ROOT/.tools/dl/rustup-init" \
  https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
curl -fsSLo "$ROOT/.tools/dl/rustup-init.sha256" \
  https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init.sha256
expected=$(tr -d '[:space:]' < "$ROOT/.tools/dl/rustup-init.sha256")
actual=$(sha256sum "$ROOT/.tools/dl/rustup-init" | awk '{print $1}')
test "$expected" = "$actual" || { echo "rustup-init checksum mismatch"; exit 1; }
chmod +x "$ROOT/.tools/dl/rustup-init"

export RUSTUP_HOME="$PLAT/rustup"
export CARGO_HOME="$PLAT/cargo"
"$ROOT/.tools/dl/rustup-init" -y --no-modify-path --profile minimal --default-toolchain none
export PATH="$CARGO_HOME/bin:$PATH"
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
```

CI installs Rust with `dtolnay/rust-toolchain` + `Swatinem/rust-cache`; no `.tools/` is created in
CI.

## 5. Node / npm policy

- **Pin Node 24 LTS (`24.24.0` Krypton, verified latest Node 24 on nodejs.org/dist 2026-12-15).**
  Node 26.15.0 (Active LTS) also satisfies current engine ranges; standardize on one version across
  Windows dev, WSL and CI. Do not use host Node 20.11.1/20.20.2 — current Vite 8, Vitest 5 and
  jsdom 31 reject them (see §2). Add `.node-version`/`.nvmrc` and root `engines` matching the
  chosen line (Node 24.24.0), and use `actions/setup-node` with that exact version in CI.
- **npm workspaces at the repo root**, one committed `package-lock.json`, `npm ci` in CI, no mixed
  package managers. Dependencies are pinned exactly (`npm install --save-exact` / exact versions in
  manifests) and upgraded only through reviewed lockfile changes with CI green. Pin dev tooling
  (`vite`, `typescript`, `vitest`, `@tauri-apps/cli`, `esbuild`, `shadcn`) as well; the `tauri` npm
  CLI downloads the matching platform CLI binary as a project dependency — never install
  `cargo install tauri-cli` globally.
- Use project-local npm cache if host cache isolation is desired: `export
  npm_config_cache="$PWD/.tools/win-x64/npm-cache"` (or `linux-x64`) inside wrapper scripts. Never
  use `npm install -g`.
- Verify download checksums for portable Node archives against the published `SHASUMS256.txt`.

### 5.1 Portable Node 24 on Windows (Git Bash)

```bash
NODE_VERSION=24.24.0
ROOT="$PWD"
mkdir -p .tools/dl .tools/win-x64
curl -fsSLo ".tools/dl/node-v$NODE_VERSION-win-x64.zip" \
  "https://nodejs.org/dist/v$NODE_VERSION/node-v$NODE_VERSION-win-x64.zip"
curl -fsSLo .tools/dl/SHASUMS256.txt \
  "https://nodejs.org/dist/v$NODE_VERSION/SHASUMS256.txt"
(cd .tools/dl && grep " node-v$NODE_VERSION-win-x64.zip$" SHASUMS256.txt | sha256sum -c -)
powershell.exe -NoProfile -Command \
  "Expand-Archive -Force '.tools\\dl\\node-v$NODE_VERSION-win-x64.zip' '.tools\\win-x64'"
mv ".tools/win-x64/node-v$NODE_VERSION-win-x64" .tools/win-x64/node

# Per-process only; wrappers will do this automatically
export PATH="$ROOT/.tools/win-x64/node:$PATH"
node --version   # v24.24.0
npm --version
```

### 5.2 Portable Node 24 on WSL/Linux

```bash
NODE_VERSION=24.24.0
mkdir -p .tools/dl .tools/linux-x64
curl -fsSLo ".tools/dl/node-v$NODE_VERSION-linux-x64.tar.xz" \
  "https://nodejs.org/dist/v$NODE_VERSION/node-v$NODE_VERSION-linux-x64.tar.xz"
curl -fsSLo .tools/dl/SHASUMS256.txt \
  "https://nodejs.org/dist/v$NODE_VERSION/SHASUMS256.txt"
(cd .tools/dl && grep " node-v$NODE_VERSION-linux-x64.tar.xz$" SHASUMS256.txt | sha256sum -c -)
tar -xJf ".tools/dl/node-v$NODE_VERSION-linux-x64.tar.xz" -C .tools/linux-x64
mv ".tools/linux-x64/node-v$NODE_VERSION-linux-x64" .tools/linux-x64/node

export PATH="$PWD/.tools/linux-x64/node/bin:$PATH"
node --version   # v24.24.0
```

## 6. Tauri v2 prerequisites (Windows)

Tauri v2 on Windows needs:

1. **Rust stable MSVC toolchain** — project-local per §4.1.
2. **MSVC build tools + Windows SDK** — present at VS Community 2026 `18.13` (MSVC
   `14.52.37025`, SDK `10.0.26100.0`). No install needed. Use the VS Developer environment or a
   wrapper that locates MSVC via `vswhere.exe` and prepends
   `VC\Tools\MSVC\<ver>\bin\Hostx64\x64` and the SDK `bin\...\x64` to the child process `PATH`.
   The Git-for-Windows `link.exe` must not win linker lookup.
3. **WebView2 Runtime** — Evergreen runtime `159.0.4402.55` is already installed. Configure the
   bundle `webviewInstallMode` (`downloadBootstrapper` default; `embedBootstrapper` for fewer
   network prompts; `offlineInstaller` for offline installs; `fixedRuntime` only if pinning a
   WebView2 version is required). Do not require a system-wide WebView2 install in dev.
4. **NSIS (and WiX only if MSI is chosen)** — not preinstalled and not on `PATH`. The Tauri CLI
   downloads bundler tools into its per-user cache (`%LOCALAPPDATA%\tauri`) on first bundle. This
   is a tool cache, not a system-wide installation; if even that is undesirable, run bundling in
   CI. Atrium's primary Windows target is NSIS with `installMode: "currentUser"`; WiX/MSI is
   optional later.
5. **Tauri CLI from npm** — `@tauri-apps/cli` as a workspace devDependency
   (`npm run tauri:dev -w @atrium/desktop` / `npm run tauri:build -w @atrium/desktop`). It selects
   the platform binary locally; no global install.
6. **Rust crates/targets** — cached under `.tools/win-x64/cargo` and workspace `target/`; Tauri
   desktop is a separate Cargo workspace (`apps/desktop/src-tauri`) so headless `cargo test
   --workspace` never requires a WebView library (see P0-07 spike).

MSVC linker setup in Git Bash (per-process example; wrapper should automate):

```bash
VSWHERE="/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe"
VSINSTALL=$("$VSWHERE" -latest -products '*' \
  -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
# Typical: C:\Program Files\Microsoft Visual Studio\18\Community
MSVC=$(ls -d "$VSINSTALL/VC/Tools/MSVC/"*/bin/Hostx64/x64 | head -1)
SDKBIN="/c/Program Files (x86)/Windows Kits/10/bin/10.0.26100.0/x64"
export PATH="$MSVC:$SDKBIN:$PATH"
where.exe link   # must resolve to the MSVC link.exe, not D:\Program Files\Git\usr\bin\link.exe
```

For a Developer Command Prompt instead, run `call <VSINSTALL>\Common7\Tools\VsDevCmd.bat -arch=x64
-host_arch=x64` before Cargo. Do not persist these variables globally.

## 7. WSL worker / Linux toolchain notes

- **Isolation is intentional.** WSL has `automount.enabled=false`, `interop.enabled=false`,
  `appendWindowsPath=false`. Workers stage checkouts on a native Linux filesystem (configured
  worker root) and never touch Windows paths/host config. Do not change `/etc/wsl.conf`, WSL
  settings or mounts without explicit owner approval.
- **Current blocker for local WSL work:** the repo is only on `D:\dev\Atrium`; WSL `/mnt/d` is
  empty, so `wsl.exe -d Ubuntu-24.04 -- ...` cannot see the checkout. For P2-08 worker bring-up,
  clone/checkout the repo inside the WSL filesystem (e.g. a native path under the WSL user's home,
  synced through git), and install project-local Linux Rust/Node 24 under that checkout's
  `.tools/linux-x64/` using §4.2 and §5.2. Never build Rust/Node from `/mnt/*` drvfs mounts.
- **WSL already provides:** Node 20.20.2/npm 10.8.2 (upgrade to project-local Node 24 for current
  frontend tooling), .NET 10.0.405, OpenCode (`~/.local/bin/opencode`), `bwrap` (`/usr/bin/bwrap`)
  and a native Docker Engine 29.1.3 with `postgres:17` image. It lacks Rust, Playwright/Chromium,
  `xvfb-run` and the Docker Compose plugin.
- **Worker sandbox/toolchains (ADR-007/009):** each project profile declares its toolchains
  (Rust, Node, Python, .NET, Playwright Chromium). Install them under the worker's own toolchain
  root (project-local or container image), not system-wide where possible; pass environment
  allowlists and never write host user config/registry/PATH/Event Log. Use `bwrap` or Docker with
  read-only source snapshot, bounded time/memory/file size and no network unless required. Keep
  `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false` and resolve the approved `dotnet` explicitly (carry over
  AgentAtrium renderer lessons).
- **Existing containers:** leave old `agentatrium-db` (Postgres 17 on `5433 -> 5432`) running
  untouched. A new Atrium Postgres can use host port `5432` without conflict (`compose.yaml`
  default); confirm WSL-to-Windows localhost forwarding if using the WSL daemon from Windows.
- **No Windows worker.** Server/worker run in Linux/WSL/Docker (systemd in WSL2 for dogfooding);
  Windows is the desktop/dev client host.

## 8. Docker compose Postgres for development

`compose.yaml` defines `postgres:17-alpine` (container `atrium-postgres`, volume
`atrium-postgres-data`, healthcheck `pg_isready`, timezone UTC, port `${ATRIUM_DB_PORT:-5432}`).
`.env.example` documents credentials/`DATABASE_URL`; copy to `.env` (gitignored) if overriding
defaults. No secrets are committed.

```bash
cp .env.example .env          # optional; defaults work
docker compose up -d --wait postgres
docker compose ps
docker compose logs -f postgres
docker compose down           # keeps volume; add -v only when intentionally wiping dev data
```

Current local state: Docker Desktop daemon is **not running**, so `docker compose up` on Windows
fails with the named-pipe error. The WSL Docker engine is running, but it lacks the `docker
compose` plugin and cannot see the repo. Options (all require owner approval before changing host
services/containers):

1. Start Docker Desktop and run the compose command from Windows (preferred; matches docs/CI).
2. Use the WSL Docker engine with `wsl.exe -d Ubuntu-24.04 -- docker run ...` for a Postgres 17
   container on port 5432 (keep `agentatrium-db` on 5433 untouched), or approve installing the
   compose plugin in WSL and stage a checkout there.
3. Until then, rely on the CI Postgres 17 service for DB-touching tests; do not fake or mock
   Postgres transactions.

Port collisions: override `ATRIUM_DB_PORT` in `.env` and update `DATABASE_URL` if 5432 is taken.
CI uses `atrium_test` on `localhost:5432` with database name `atrium_test` (see `ci.yml`).

## 9. CI as authoritative & dev scripts follow-up

Current `.github/workflows/ci.yml`: `ubuntu-latest`, Postgres 17 service, Rust
`fmt`/`clippy -D warnings`/`test --workspace`, rust-cache. Verified green on `dev` (`64419c0`, run
#2) on 2026-12-15. It does not yet cover npm packages, extension or desktop; P0-04 owns adding
those jobs once the workspaces exist.

Follow-up work (P0-02 implementation / P0-04, tracked outside this doc):

- Add `scripts/toolchain.sh` + `scripts/toolchain.ps1` implementing §3.1, plus an idempotent
  bootstrap script that downloads and checksum-verifies portable Rust/Node into `.tools/`.
- Align CI's Rust toolchain with `rust-toolchain.toml` (pin exact stable version) and set up Node
  24.24.0 with `npm ci` + npm cache for frontend packages.
- Add CI jobs: packages/tokens tests, extension typecheck/unit/manifest/e2e tests, desktop
  frontend typecheck/build/tests, and a Tauri check/build job (Windows runner preferred because
  Linux Tauri needs `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev` and
  other system packages). Keep Postgres 17 service for Rust DB tests.
- Document required branch checks in README/P0-04.

## 10. Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `cargo: command not found` / `rustc: command not found` | Host Rust (if present) is under `%USERPROFILE%\.cargo\bin` and not on `PATH`; WSL has none | Use `scripts/toolchain.sh` or set project-local `RUSTUP_HOME`/`CARGO_HOME`/`PATH` per §4; never edit profiles/PATH permanently |
| `link.exe`/linker errors building on Windows | Git Bash resolves GNU `link.exe` (`Git\usr\bin\link.exe`) or MSVC tools are not in child `PATH` | Prepend MSVC `bin\Hostx64\x64` + SDK bin per-process, verify `where.exe link`; use VS Dev environment or wrapper |
| Rust version/clippy drift between local and CI | `rust-toolchain.toml` uses floating `stable`; local host install differs | Pin exact stable in `rust-toolchain.toml`, align CI action; reinstall with local rustup (`rustup toolchain install <exact>`) |
| `Vite requires Node ...` / `EBADENGINE` / Vitest/jsdom fails on Node 20 | Host Node 20.11.1 (Windows) or 20.20.2 (WSL) is below current engine ranges | Put `.tools/<platform>/node/bin` first on `PATH` via wrapper; check `node --version` through the wrapper; do not use host Node |
| `npm ci` fails because lockfile missing | No root `package-lock.json` yet (workspaces not scaffolded) | Scaffold npm workspaces, commit lockfile; CI uses `npm ci` once present |
| `failed to connect to the docker API ... dockerDesktopLinuxEngine` | Docker Desktop daemon not running | Start Docker Desktop (owner-approved) or use WSL engine per §8 |
| `docker compose: unknown command` in WSL | Compose plugin not installed in WSL | Use Windows Docker Desktop compose or owner-approved WSL plugin install; do not modify host without approval |
| WSL cannot see `D:\dev\Atrium` | `automount.enabled=false`; `/mnt/d` empty | Use a native WSL checkout synced by git; do not edit `/etc/wsl.conf` without approval |
| Tauri build fails on Linux CI/WSL | Missing WebKitGTK/GTK/tray dev packages, no display | Build/check Tauri on Windows runner or install documented Linux packages in CI (not host) |
| NSIS/WiX not found | Bundler tools not preinstalled; Tauri downloads on first bundle | Ensure network access for first bundle; tools cache in `%LOCALAPPDATA%\tauri`; bundling in CI also fine |
| WebView2 missing on another machine | Evergreen runtime absent | Use `embedBootstrapper`/`offlineInstaller` in Tauri bundle config; verify installer on clean Windows profile |
| Extension e2e fails in WSL | No Chromium/xvfb/Playwright browsers | Install Playwright Chromium project-locally under `.tools`/`PLAYWRIGHT_BROWSERS_PATH`; run headed via xvfb or use Windows Chrome/Edge; CI runner installs Chromium |
| `Cargo.lock`/`package-lock.json` missing from diff | Not yet generated or ignored | Ensure lockfiles are tracked; `.gitignore` ignores only caches/targets/node_modules/dist/.tools |

## 11. Current missing items and recommended path

Missing locally today:

1. Project-local Node 24 and project-local Rust wrapper scripts (host Rust appeared mid-check but
   is not project-local or on `PATH`; host/WSL Node 20 is below current engine requirements).
2. Running Docker Desktop daemon (or owner-approved WSL compose setup) for `compose.yaml` smoke.
3. WSL checkout/toolchains for worker bring-up (repo not mounted; no Rust/Playwright there).
4. Extension/desktop npm workspaces and their CI jobs (P0-04/P0-07 follow-ups).

Recommended path:

1. Adopt this policy + scaffold `.tools` wrappers and Node 24.24.0/Rust local bootstrap in P0-02
   implementation; keep CI green as the gate meanwhile.
2. P0-04 adds Node/extension/desktop CI jobs on Node 24.24.0, aligned Rust pin, and Windows Tauri
   check; do not block P0 on local Windows Tauri packaging.
3. Owner decides how to run local Postgres (Docker Desktop vs WSL engine); keep old
   `agentatrium-db` untouched.
4. P2-08 stages a native WSL checkout and installs local Linux toolchains; P6 does Tauri desktop
   build/packaging on the Windows host with MSVC + WebView2 + NSIS via Tauri CLI.
