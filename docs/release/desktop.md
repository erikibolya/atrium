# Atrium Desktop packaging, signing and update runbook (P6-07)

Windows x64 uses a per-user NSIS installer. Linux x86_64 uses a per-user ELF and
a separate signing key and update directory. Publishing, key provisioning and
installing on an actual workstation require owner approval. Keep the clean-profile
Windows checklist separate from Linux verification. Never commit signing secrets.

Related contracts: `docs/SECURITY.md` §4.4/§4.9, `docs/TOOLCHAIN.md` §6, `docs/tasks/P6.md`
(P6-07), `docs/spikes/P0-07-feasibility.md` §7/§11. Final brand assets/identifier verification are
owned by P8-05 (see §9).

## 1. What P6-07 ships

- `apps/desktop/src-tauri/tauri.conf.json` — frozen identifier `dev.erikibolya.atrium`, product
  name `Atrium`, NSIS `currentUser` bundle with updater artifacts, icon list, EN/CS NSIS languages,
  WebView2 `downloadBootstrapper`, and fail-closed updater plugin configuration (empty pubkey and
  endpoints). CSP, `withGlobalTauri: false`, hub window and capability files are unchanged from
  P6-01/P6-05.
- `apps/desktop/src-tauri/src/version.rs` — compile-time version/build/channel view aligned with
  the Ops/P7 version model, exposed as the read-only `version_info` Tauri command.
- `apps/desktop/src-tauri/src/updater.rs` — channel policy, fail-closed updater status, strict
  signed channel-manifest/artifact verification (minisign signature including signed version,
  SHA-256/size, explicit expected commit/version, channel, platform target, HTTPS endpoint).
- `scripts/desktop-release/` — Node 24 release tooling (`check.mjs`, `version.mjs`, `build.mjs`,
  `manifest.mjs`, `package.mjs`, `lib.mjs`, `channels.json`,
  `channel-manifest.schema.json`, `build.sh`/`build.ps1` wrappers, tests and a clearly test-only
  signing fixture).
- `.github/workflows/desktop-release.yml` — manual, owner-approved Windows release workflow; actions
  pinned to commit SHAs; signing secrets only in the packaging job; no branch push/tag creation.
- Tests: `apps/desktop/src-tauri/tests/p6_07_version_policy.rs`,
  `apps/desktop/src-tauri/tests/p6_07_updater.rs`,
  `scripts/desktop-release/tests/release-scripts.test.mjs`.

> Note: P6-01 added `tauri-plugin-updater` without plugin config. Tauri v2 plugins deserialize
> their config on startup and the updater plugin requires a `pubkey` field; P6-07 therefore adds
> the fail-closed `plugins.updater` block (`pubkey: ""`, `endpoints: []`) so the app starts cleanly
> while remaining unconfigured for real updates.

## 2. Version, build commit and channel

Version is synchronized across:

- `apps/desktop/package.json` (`version`)
- `apps/desktop/src-tauri/Cargo.toml` (`[package] version`)
- `apps/desktop/src-tauri/tauri.conf.json` (`version`)

`Cargo.lock` records `atrium-desktop`'s version; let Cargo refresh it after a version bump (or
commit the lock update with the bump). `apps/desktop/package-lock.json` is also updated by the
stamp command when present.

```bash
export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH"
node scripts/desktop-release/version.mjs check
node scripts/desktop-release/version.mjs stamp --version 0.2.0 --dry-run
node scripts/desktop-release/version.mjs stamp --version 0.2.0
```

Build metadata injection (compile-time only, never read at runtime from IPC/environment):

| Env | Meaning |
|---|---|
| `ATRIUM_BUILD_COMMIT` | Commit SHA built into the binary (`git rev-parse HEAD` fallback in release tooling; release builds require an explicit/git commit). Absent/blank → honest unknown. |
| `ATRIUM_BUILD_CHANNEL` | `dev` or `stable`; defaults to `dev` for debug builds and `stable` for release builds. |

`apps/desktop/src-tauri/build.rs` emits `cargo:rerun-if-env-changed` for both env vars.

`version_info` returns `DesktopVersionView` (read-only):

```json
{
  "service": "atrium-desktop",
  "version": "0.1.0",
  "build_commit": "0123456789abcdef0123456789abcdef01234567",
  "build_commit_label": "0123456789abcdef0123456789abcdef01234567",
  "channel": "dev"
}
```

When no commit was injected, `build_commit` is omitted (matching the Ops `OpsRuntimeView`
`build_commit: Option<String>` model) and `build_commit_label` is `"unknown"`. Nothing is
fabricated.

`updater_status` keeps its P6-01 fields (`configured`, `channel`, `current_version`, `status`) and
adds honest `build_commit` when present. With the shipped base config it returns
`configured: false`, `status: "updater_not_configured"`; a release overlay with a valid public key
and configured channel endpoint returns `status: "updater_configured"`.

**Frontend/About handoff (not edited by P6-07):** wire the status bar version item and an
About/version panel to `version_info` (desktop version, `build_commit_label`, channel) and show
the server version from the server version/health API when available. The current status bar
still renders a hard-coded `0.1.0`. The WebView must not receive endpoints, keys, tokens or
secrets from these commands.

## 3. Windows packaging / NSIS / WebView2

- Identifier: `dev.erikibolya.atrium` (frozen; final domain/trademark check in P8-05 — changing it
  resets installer/updater identity, WebView2 data directories and keyring credential targets).
- Product: `Atrium`; publisher `Erik Ibolya`; license `MIT`.
- Targets: `["nsis"]` only. `installMode: "currentUser"` (per-user install, no machine-wide
  elevation). No custom NSIS hooks. Optional MSI/WiX is not configured.
- Languages: `["English", "Czech"]`, OS-language selected (no language selector dialog); default
  fallback is English. Tauri's NSIS bundler currently warns that custom Tauri messages for Czech
  are not translated (NSIS built-in UI strings use Czech); a later owner-approved
  `customLanguageFiles` entry can supply those without changing the install mode.
- WebView2: `downloadBootstrapper` (`silent: true`) is the default. Use
  `embedBootstrapper`/`offlineInstaller` only if an owner-approved offline package is needed; add
  a separate build profile/config rather than replacing the committed default silently.
- Icons: `icons/32x32.png` (32×32), `icons/128x128.png` (128×128), `icons/128x128@2x.png`
  (256×256), `icons/icon.png` (512×512) and `icons/icon.ico` (valid ICO header). The current icons
  are the P6-01 placeholders; `check.mjs` validates file magic/dimensions. P8-05 replaces them with
  final brand assets.
- `bundle.createUpdaterArtifacts: true`; signed builds are produced by the release wrapper with
  the TLS `plugins.updater` overlay.
- NSIS is downloaded by the Tauri CLI into `%LOCALAPPDATA%\tauri` on first bundle (network needed
  once; not a system install). On Windows use the project-local Node 24 and a per-process MSVC/SDK
  PATH (see `docs/TOOLCHAIN.md` §6) — never commit host PATH/registry changes.

### Release scripts

`node scripts/desktop-release/check.mjs` validates version sync, bundle/NSIS/updater policy, icon
files, capabilities, channel templates, manifest schema, secret scan and workflow pinning. It is
also run by the release workflow `validate` job.

```bash
# Validate everything (no network, no secrets)
node scripts/desktop-release/check.mjs
node --test scripts/desktop-release/tests/release-scripts.test.mjs

# Debug build (dev channel; base updater config stays fail-closed)
scripts/desktop-release/build.sh --mode debug --channel dev
# or from PowerShell: scripts\desktop-release\build.ps1 --mode debug --channel dev
# (uses the wrapper's process-local project Node path; can also call build.mjs with Node on PATH)

# Local Windows dev loop: build debug/dev NSIS, install current-user and launch.
# Uses project-local Node + Rust and per-process MSVC/SDK PATH; never CI/CD, signing or updater.
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\desktop-release\dev-local.ps1
# or simply: scripts\desktop-release\dev-local.cmd
# optional flags: -NoInstall, -NoLaunch

# Release build (owner-configured; requires real public key + signing secret in env/CI)
export ATRIUM_UPDATER_PUBKEY="$(cat /secure/path/desktop-stable.key.pub)" # base64 .key.pub content
export ATRIUM_UPDATER_STABLE_ENDPOINT="https://<release-host>/atrium/stable/latest.json"
export ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL="https://<download-host>/atrium/stable/"
export TAURI_SIGNING_PRIVATE_KEY="<injected from CI secret store, never committed>"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="<injected from CI secret store>"
node scripts/desktop-release/build.mjs --mode release --channel stable --dry-run
node scripts/desktop-release/build.mjs --mode release --channel stable
```

`build.mjs` merges a generated config overlay inside the gitignored
`apps/desktop/src-tauri/target/desktop-release/` tree: for release builds
`tauri.<channel>.conf.json` contains the full safe updater block plus the channel endpoint and
public key; for debug builds `tauri.dev.debug.conf.json` disables updater artifact signing
(`bundle.createUpdaterArtifacts: false`) so a local unsigned debug bundle needs no private key
(direct `tauri build --debug` with the base `createUpdaterArtifacts: true` expects a signing key;
use the wrapper or `--no-bundle`). The wrapper sets `ATRIUM_BUILD_COMMIT`/`ATRIUM_BUILD_CHANNEL`
for the child build, never logs secret values, and fails closed when:

- release mode is missing the real public key (`ATRIUM_UPDATER_PUBKEY` or
  `ATRIUM_UPDATER_PUBKEY_FILE`) or it is malformed/placeholder;
- the channel endpoint/artifact base URL is still a placeholder (`.example`/`.invalid`/`.test`),
  uses `http`, contains credentials, or mixes dev/stable paths;
- release signing credentials (`TAURI_SIGNING_PRIVATE_KEY` or `_PATH`) are absent;
- `ATRIUM_BUILD_COMMIT`/git cannot provide a commit in release mode;
- any `check.mjs` rule fails.

Channel placeholders live in `scripts/desktop-release/channels.json` (reserved `.example` domains,
distinct dev/stable paths). Real endpoints are environment/CI-variable overrides only:
`ATRIUM_UPDATER_DEV_ENDPOINT`, `ATRIUM_UPDATER_STABLE_ENDPOINT`,
`ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL`, `ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL`.

After a signed build:

```bash
node scripts/desktop-release/package.mjs \
  --bundle-dir apps/desktop/src-tauri/target/release/bundle/nsis \
  --channel stable \
  --out-dir release-out/desktop-stable \
  --commit "$(git rev-parse HEAD)"
```

`package.mjs` selects exactly `Atrium_<version>_x64-setup.exe` and its `.sig` from the
Tauri 2 bundle directory. The output directory must be empty. It stages the installer and
signature, adds release notes from `docs/release/<version>.md`, signs the exact bytes of
`latest.json` into `latest.json.sig`, and writes all four checksums to `SHA256SUMS.txt`.
Run the same offline check as the release job, with the approved public key and no private
key in the verification process:

```bash
ATRIUM_UPDATER_ARTIFACT_BASE_URL="$ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL" \
  cargo run --locked --manifest-path apps/desktop/src-tauri/Cargo.toml \
  --example verify_desktop_release -- release-out/desktop-stable stable "$(git rev-parse HEAD)"
```

For inspecting a manifest during development, these commands check the structure and hash.
Use the Rust verifier above to check both signatures before distribution.

```bash
node scripts/desktop-release/manifest.mjs generate --channel dev \
  --version 0.2.0 --commit <sha> --artifact <file> --signature-file <file.sig> \
  --url https://<download-host>/atrium/dev/Atrium_0.2.0_x64-setup.exe --out latest.json
node scripts/desktop-release/manifest.mjs verify --manifest latest.json --channel dev \
  --version 0.2.0 --commit <sha> --artifact <file>
```

### Linux x86_64: build, sign and bootstrap

Use a Linux x86_64 builder with the target distribution's GTK 3, WebKitGTK 4.1,
Ayatana AppIndicator, GStreamer 1.20+ (core, app and video development files),
Rust stable, Node 24 and the locked desktop dependencies. The artifact is
dynamically linked. Check `ldd` on the target system and verify that the desktop
session provides D-Bus and an unlocked Secret Service for account credentials.

For Capture, use PipeWire, a session manager and `xdg-desktop-portal` with a
desktop backend that implements ScreenCast. The compositor determines whether
monitor and window selection are available. Install GStreamer's base, PipeWire
and good plugins (Arch: `gst-plugins-base`, `gst-plugin-pipewire`,
`gst-plugins-good`). Check these elements in the environment used to launch Atrium:

```bash
for element in pipewiresrc videoconvert appsink appsrc videoconvertscale capsfilter \
  vp8enc webmmux filesink matroskademux vp8dec autoaudiosink; do
  gst-inspect-1.0 "$element" >/dev/null || exit 1
done
```

Missing recording plugins should leave screenshots usable. Check playback
in the WebKitGTK editor as well as native encoding. See the [isolated Capture
checks](../TESTING.md#linux-capture).

1. Use a clean, approved checkout. Set `ATRIUM_BUILD_COMMIT` to the full Git SHA,
   `ATRIUM_UPDATER_PUBKEY` to the approved Linux public key and
   `ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL` to the HTTPS directory ending in
   `/linux-x86_64/dev/`. Set `ATRIUM_UPDATER_DEV_ENDPOINT` to `latest.json`
   under that path. Use the `STABLE` variables and `/linux-x86_64/stable/`
   for a separately approved stable build.
2. With no signing credentials in the build environment, run:

   ```bash
   node scripts/desktop-release/build.mjs --mode release --channel dev --target linux-x86_64-elf
   ```

   The wrapper strips symbols, uses `--no-bundle` and removes signing variables
   from its child environment. Check `target/release/atrium-desktop --version`
   under `apps/desktop/src-tauri` (or use `$CARGO_TARGET_DIR/release`).
   Require service `atrium-desktop`, the exact version, `dev` and the full SHA
   in both commit fields. Stage these bytes under the exact versioned filename.
3. Use a protected release process with the Linux key from the operator's
   credential store. Expose signing credentials only to the pinned signer.
   Never pass private keys or passwords on the command line. In this example
   `VERSION` and `SHA` have been independently verified and `bundle` contains
   the verified `Atrium_${VERSION}_linux-x86_64.bin`:

   ```bash
   node apps/desktop/node_modules/@tauri-apps/cli/tauri.js signer sign \
     --app-version "$VERSION" "bundle/Atrium_${VERSION}_linux-x86_64.bin"
   node scripts/desktop-release/package.mjs --channel dev --target linux-x86_64-elf \
     --bundle-dir bundle --out-dir release-out/linux-dev --version "$VERSION" --commit "$SHA"
   ```

   The five output files are the binary, its `.sig`, `latest.json`,
   `latest.json.sig` and `SHA256SUMS.txt`. Keep the channel files separate
   from Windows. In a clean environment with only the trusted public key and
   validated URLs, run the Linux verifier and check the file hashes:

   ```bash
   ATRIUM_UPDATER_ARTIFACT_BASE_URL="$ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL" \
     cargo run --locked --manifest-path apps/desktop/src-tauri/Cargo.toml \
     --example verify_desktop_release -- release-out/linux-dev dev "$SHA"
   (cd release-out/linux-dev && sha256sum --strict -c SHA256SUMS.txt)
   ```

4. Publish versioned files first, then switch the signed metadata together.
   Recheck all five files over HTTPS. For the **first install** use an empty,
   real directory at `~/.local/opt/atrium`, owned by the user with mode `0700`.
   Copy the verified binary there as `atrium-desktop`, also mode `0700`. Point
   the desktop launcher directly at its absolute path. Avoid links and root.
   Start Hub, confirm the running executable and `--version`, sign in, reopen
   the profile and check for updates. Confirm a second launch focuses Hub.
   A different install location disables the native Linux updater.

## 4. Updater channels, manifest schema and signing policy

### Channels

- **Dev:** `<release-host>/atrium/dev/latest.json`, artifact base `.../atrium/dev/`, compiled
  `channel: "dev"` (debug default or release with `--channel dev`).
- **Stable:** `<release-host>/atrium/stable/latest.json`, artifact base `.../atrium/stable/`,
  compiled `channel: "stable"` (release default with `--channel stable`).
- **Linux:** insert `linux-x86_64/` immediately before the channel in both URLs.
  The built-in Ops host uses `/ops/updates/linux-x86_64/dev/` and limits
  each file to 32 MiB. Keep `/ops/updates/dev/` for Windows.
- Endpoints, artifact URLs, schema `channel` and compiled channel must match; a dev manifest never
  updates a stable build and vice versa (`update_channel_not_allowed`).

### Manifest schema (`scripts/desktop-release/channel-manifest.schema.json`)

JSON Schema 2020-12, `additionalProperties: false`:

```json
{
  "schema_version": 1,
  "channel": "stable",
  "version": "0.2.0",
  "commit": "<full 40- or 64-character lowercase Git object ID>",
  "pub_date": "2026-12-16T00:00:00Z",
  "notes": "Release notes (plain text, <= 20000 chars)",
  "platforms": {
    "windows-x86_64-nsis": {
      "url": "https://<download-host>/atrium/stable/Atrium_0.2.0_x64-setup.exe",
      "signature": "<base64 contents of the .sig file>",
      "sha256": "<64 lowercase hex of artifact bytes>",
      "size_bytes": 12345678
    }
  }
}
```

The shape is compatible with Tauri's static updater manifest (`version`, `notes`, `pub_date`,
`platforms.<target>.url/signature`) and adds strict `schema_version`, `channel`, `commit`,
`sha256` and `size_bytes` fields. Each manifest contains exactly one target:
`windows-x86_64-nsis` or `linux-x86_64-elf`. The signature is
the base64 `.sig` file produced by the Tauri CLI `tauri build`/`signer sign` (minisign signature
over the artifact, with `version:<version>` in the signed trusted comment).

### Fail-closed app configuration

Committed `tauri.conf.json` → `plugins.updater`:

- `pubkey: ""`, `endpoints: []` — never a fake production public key or baked placeholder
  endpoint;
- `dangerousInsecureTransportProtocol`, `dangerousAcceptInvalidCerts`,
  `dangerousAcceptInvalidHostnames` = `false`;
- `requireSignedVersion: true`, `allowDowngrades: false`;
- `windows.installMode: "passive"` (Tauri passes `/P` to NSIS for user-visible passive updates);
- `updater_status` returns `configured: false` until a release overlay supplies both a valid
  base64 minisign public key and a non-placeholder HTTPS endpoint.

### Offline verification implemented in Rust (`src/updater.rs`)

`verify_channel_manifest(manifest_json, expectation, public_key_b64, artifact_bytes)` requires:

1. strict manifest JSON/schema (`schema_version == 1`, no unknown fields);
2. matching update channel;
3. only the expected platform target present, with a matching ELF header on Linux;
4. HTTPS non-placeholder artifact URL without credentials/fragment;
5. offered version strictly newer than running version, and equal to `expected_version` when
   pinned;
6. an explicit expected commit matching the full manifest `commit`; the offline
   Windows inspection helper alone permits a short expected prefix. Both staged
   release verifiers compare the entire ID;
7. configured valid minisign public key;
8. non-empty base64 minisign signature;
9. well-formed SHA-256, artifact `size_bytes` and SHA-256 equal to the actual artifact bytes;
10. real minisign signature verification over the artifact bytes and a signed trusted-comment
    version matching the manifest version.

Rejection codes are stable and value-free: `update_unsigned`, `update_signature_invalid`,
`update_invalid_hash`, `update_hash_mismatch`, `update_commit_mismatch`, `update_not_newer`,
`update_version_mismatch`, `update_channel_not_allowed`, `update_manifest_invalid`,
`update_unknown_platform`, `update_unconfigured`, `update_insecure_endpoint`. Tests use
public fixtures under `scripts/desktop-release/tests/fixtures/` or generate a disposable
keypair in the loopback HTTPS fixture. Never commit the private key.

### Check, install and restart

Use **Settings → General → Check for updates** or the tray menu. The tray also works before
sign-in. Base builds explain that no signed channel is configured. Windows checks on
request. An installed Linux Hub also checks once on startup, silently ignoring an
unavailable or invalid channel and leaving focused editors alone. A manual check
shows errors. Save work in every window, close other dialogs and finish recordings and
uploads. Review the channel, version, size and release notes before confirming **Install and
restart**. The app does not schedule another attempt.

The native client requests `latest.json` (128 KiB maximum) and `latest.json.sig` (16 KiB)
over HTTPS with a 15-second timeout, without app credentials, cookies or redirects. It checks
the signature and the full release identity before displaying notes. Stable rejects prereleases.
Equal semver precedence means up to date; a lower version is rejected. The WebView receives an
opaque single-use offer ID bound to its window for ten minutes. A fresh check replaces the
offer. An accepted offer pins the versioned URL under the compiled artifact base. Rust downloads
once (128 MiB / 120 seconds), verifies size, SHA-256, minisign signature and signed version, and
hands the authenticated metadata to the pinned Tauri plugin. The WebView has no updater plugin
permission.

Before handoff, the native side excludes new writes and requires affirmative replies from all
open windows, including hidden editors, within six seconds. An unsaved draft, open form,
recording, transfer, missing reply or change in window inventory cancels the restart.
This includes model changes on another Settings tab, custom theme JSON, preference edits,
audit dismissal reasons and beta candidate drafts. During preparation, opening a deep link
cannot navigate a window that has already confirmed it is ready.
`update_work_pending` means finish that work and check again. `update_expired` requires a new
check. The plugin requests relaunch after successful NSIS setup. If Windows refuses to start
the installer, the current app keeps its windows and tray. Confirm the new version after launch.

After consent on Linux, Rust writes a private temporary file in the install
directory, checks its bytes again and runs the open executable with `--version`
and an empty environment. It checks the full embedded identity and rechecks window
readiness. Under an exclusive directory lock it verifies the running inode,
exchanges names atomically with `renameat2(RENAME_EXCHANGE)` and keeps the last
version as `atrium-desktop.previous`. `execv` starts the verified file with the
same PID. If `execv` fails the old executable is restored. A crash after a
successful `execv` requires manual recovery. Check the live inode and build after
restart; a PID alone cannot prove the update succeeded.

### Upgrade an existing Windows workstation after publication

Older unsigned previews need a manual bootstrap. After the owner authorizes a particular
release, obtain the approved installer SHA-256 independently from its release evidence. From
a trusted checkout on Windows x64, run the following verification with Node 24:

```powershell
node scripts/desktop-release/workstation.mjs --channel dev --tag v0.1.2-dev.20261222 `
  --version 0.1.2 --sha256 <approved-lowercase-sha256>
```

The command reads the public GitHub release for `erikibolya/atrium`, validates the tag,
prerelease status, asset identities, size, GitHub digests and `SHA256SUMS.txt`, then checks
the installer product and file version. `--bundle-dir <directory>` uses a local copy with
the same checks. This path supports numeric Windows versions, stable tags `vX.Y.Z` and
preview tags `vX.Y.Z-dev.<number>`. The check runs without installing anything. It cannot
establish a publisher signature for an unsigned preview.

After saving work, choose **Quit Atrium** in the tray. Repeat the verified command with
`--install` only for an approved workstation upgrade. The helper requires an existing
per-user installation, refuses downgrades and running copies, rechecks the staged bytes under a
read lock and runs NSIS in passive update mode. It checks the installed file, process path,
PID and running version. Record the resulting version and SHA-256, open the previous profile,
and verify draft recovery. Never terminate the editor to make the check pass. No scheduled
task or persistent execution policy is installed.

### Owner signing-key ceremony (requires explicit owner approval)

1. Choose an offline/owner-controlled location **outside the repository and `.tools/`** for the key
   material (e.g. a password-protected secret store or offline machine). Generate the minisign
   keypair with the project-local CLI and a strong passphrase via a secure prompt.
   Use separate Linux and Windows keys. Never place key files in the repo, build
   artifacts, logs, docs or `.tools/`.
2. Record only the public key (the base64 content of `<...>.key.pub`) in the owner-approved GitHub
   repository variable `ATRIUM_UPDATER_PUBKEY` (or a future approved public config change).
   For CI signing, store the private key content and password only as GitHub Actions secrets
   `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in the owner-protected
   `desktop-release` environment. If using `TAURI_SIGNING_PRIVATE_KEY_PATH`, keep the file outside
   the repository and restrict permissions.
3. Configure channel variables `ATRIUM_UPDATER_DEV_ENDPOINT`,
   `ATRIUM_UPDATER_STABLE_ENDPOINT`, `ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL`,
   `ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL` to the real HTTPS release hosts. Serve the versioned
   artifacts first, then atomically switch `latest.json` and `latest.json.sig` at the matching
   channel path. Preserve the exact bytes, without redirects or query parameters. Publishing
    GitHub assets alone does not populate these HTTPS endpoints. The built-in Ops static
    server limits `/ops/updates/` files to 32 MiB; use a different approved HTTPS host
    for larger installers. The native download limit is 128 MiB.
4. Add required reviewers/restrictions to the GitHub `desktop-release` environment. Only the
   owner dispatches the manual release workflow.
5. Verify a real signed dev build installs and updates on a clean profile (§6) before any stable
   publication. Record evidence without secrets/tokens.
6. **Rotation:** generate a new keypair, keep the old private key available until a transition
   release signed by the old key and embedding the new public key is installed (or require a
   manual reinstall). Publish the new public key with that transition, then remove the old CI
   secret. **Revocation/loss:** remove the compromised CI secret immediately, rotate as above,
   treat the old key as untrusted, and publish an owner-approved advisory; because builds verify
   with their embedded key, old installs cannot trust a new key until updated/reinstalled.

Never commit a production public key until the owner has approved it; the base configuration
intentionally ships empty and fails closed. The P6-07 tests' fixture public key/signature are
test-only and must never be configured in CI or a release build.

## 5. Release workflow and CI handoff

`.github/workflows/desktop-release.yml`:

- trigger: **manual `workflow_dispatch` only** (no `pull_request`, no `push`); inputs `channel`
  (`dev`/`stable`), `dry_run`, `publish` (default false) and `release_tag` (existing owner-created
  release tag only when publishing);
- top-level `permissions: contents: read`; all actions pinned to full commit SHAs;
- `validate`: runs `check.mjs` and the Node release-script tests. For `publish=true`
  with `dry_run=false`, this Linux job also runs `bash scripts/ci/desktop-notices.sh`
  without signing secrets. It fetches the locked Windows MSVC desktop dependencies,
  installs the locked desktop, Ops and shared npm dependencies, then generates and
  checks the [asset](asset-notices.md), [Windows desktop Rust](rust-notices.md)
  and [web](web-notices.md) inventories. Any failure or unresolved notice blocks
  packaging, signing and publication. Private builds and dry runs skip this gate;
- `windows-tauri-check`: builds tokens, annotations, UI and desktop frontend; runs desktop UI
  tests, rustfmt, Clippy, tests and checks in `apps/desktop/src-tauri`. The loopback HTTPS test
  needs Node 24, project-local Tauri CLI and OpenSSL. At least one Tauri
  `capture::windows_video::` unit test must pass with `windows-recording` enabled.
  The distributed build keeps that feature disabled;
- `package-windows` (environment `desktop-release`): builds/signs the NSIS installer + updater
  artifacts with `build.mjs --mode release --channel <channel>`, using repository variables for
  public key/endpoints and secrets only in the build and signing steps; verifies the staged
  release against the job SHA with Rust and uploads a 14-day workflow artifact.
  `dry_run=true` only validates/prints the plan;
- `publish` (only when `publish=true` and not dry-run; environment `desktop-release`, job-scoped
  `contents: write`): downloads the workflow artifact and runs `gh release upload` against the
  existing `release_tag` only after confirming the version, channel, tag commit and checksums.
  Existing assets are never overwritten. Tag creation, publishing the channel and advancing
  `main` remain separate owner decisions.

PR CI runs the release tooling and workstation tests without signing credentials. The Windows
release job is the native updater gate.

## 6. Clean-profile Windows smoke checklist (manual, owner-gated)

This smoke is manual evidence, not an automated test. Never automate native OS dialogs, file
pickers or Explorer windows; use application flows/APIs. Record date, build commit/version/channel,
SHA-256 of artifacts, OS/WebView2 versions and pass/fail notes in a reviewed evidence file without
tokens, passwords or private keys.

Preparation:

- Owner-approved signed dev/stable artifacts + `latest.json` from the release workflow (or a
  locally test-signed build using the owner ceremony; test fixtures are not production keys).
- A clean Windows 10/11 x64 user profile with no prior Atrium install/data; snapshot VM recommended.
- Confirm `SHA256SUMS.txt` matches the copied installer/updater artifact and `latest.json`
  verifies with `manifest.mjs verify --channel <channel> --commit <commit> --artifact <file>`.

Steps:

1. **Install (currentUser):** run the NSIS `Atrium_<version>_x64-setup.exe` from the copied
   location in the clean profile. Confirm no machine-wide/admin install is required, files land
   under the user profile, Start Menu/uninstall entry exists and the app icon/title are Atrium
   (placeholder icons acceptable until P8-05).
2. **WebView2 bootstrapper:** test on a profile with WebView2 present and, if practical, with it
   removed/blocked to observe the `downloadBootstrapper` prompt/network behavior (and document the
   offline `offlineInstaller` alternative if needed).
3. **First run/theme/identity:** launch Atrium; confirm Atrium Dark default with no white flash,
   themed native window/title bar, data under identifier `dev.erikibolya.atrium`
   (`%APPDATA%/dev.erikibolya.atrium` or Tauri app config dir), tray icon appears, Hub window is
   titled Atrium.
4. **Version/build info:** confirm About/status surfaces show `version_info` desktop version,
   build commit label (`unknown` honestly if no commit injected) and channel when wired; confirm
   `updater_status` is `updater_not_configured` for an unsigned base build and
   `updater_configured` for a release-overlay build.
5. **Auth/keyring:** add a server profile to a local/test Atrium server; sign in with a scoped PAT
   (or session). Confirm tokens are stored in Windows Credential Manager under target
   `dev.erikibolya.atrium`, not in settings JSON, `localStorage`, UI, logs or notifications; sign
   out/revoke clears credentials and streams; restart remembers non-secret profile/settings.
6. **Hub live board/realtime:** open a project; confirm board tabs/counts match server snapshot,
   SSE updates arrive live/reconnect with `Last-Event-ID`, needs-attention/unread badge/tray state
   matches server, and task detail opens with bounded redacted evidence and review controls.
7. **Atrium Design (Studio):** open the Design window; confirm variant/preview host is sandboxed
   (no script/network execution), brief/comments render as text, human-only approve/reject flow
   works and approve creates an implementation task without any automerge path.
8. **Atrium Capture:** open Capture from rail/tray; confirm hotkey registration/toggle, capture
   draft save/redaction, offline queue/upload status and optional extension pairing flow using a
   scoped non-admin PAT; confirm token is not shown after pairing/logged; upload links to task/round.
9. **Atrium Brief:** edit a node in a test brief and hide the window. Check that the update
   is refused and the edit is still present. Save it, reopen the brief and confirm the revision.
10. **Shell lifecycle:** close-to-tray hide, tray menu open windows/Check for updates/Quit, single
    instance (second launch focuses Hub), `atrium://open?window=...` open/focus, invalid
    schemes/links rejected, external links only http/https in system browser, autostart opt-in
    default off (if tested, revert it).
11. **Signed update flow:** with the test channel manifest pointing at a newer signed build
    (increment version via `version.mjs stamp`, rebuild/sign), check for updates; confirm the UI
    shows offered version/notes and requires explicit user confirmation; confirm signature/hash/
    commit/channel pass, update installs per-user and relaunches into the new version; verify
    build commit/version changed.
12. **Update rejection drills (no install must occur):**
    - tampered artifact (flip bytes) → hash/signature rejection;
    - unsigned manifest (empty/omitted signature) → `update_unsigned`;
    - wrong hash / wrong commit / wrong channel / unknown platform / non-newer version →
      typed rejection via `manifest.mjs verify` or the app verifier;
    - placeholder/`http` endpoint/unconfigured pubkey → fail closed.
    Confirm the running build remains intact and no installer process starts.
13. **Rollback check:** confirm rollback expectations (§7) — dev manifest rollback or stable
    reinstall/higher-version fix — and that a failed update leaves the old version usable.
14. **Uninstall/cleanup:** uninstall via Settings → Apps per-user; confirm app files/shortcuts
    removed; note that user settings/drafts under app data and keyring entries may remain and
    document manual cleanup; confirm no host registry/PATH/WSL/system changes beyond the
    currentUser uninstaller's own app entries.

Record pass/fail/evidence per step; do not mark the P6-07 clean-profile acceptance complete
without this owner-run evidence.

## 7. Rollback and failed-update recovery

- **Linux:** if a new build fails after launch, quit all Atrium processes and
  compare `atrium-desktop.previous` with the independently verified prior release.
  Check both signatures, size, hash and `--version`. Restore only the approved
  bytes under the documented name and permissions. If the recovery copy is
  missing, use the prior signed release. Keep profile and keyring data intact.
- Verification failure happens before any installer runs; the running app and files stay intact.
  Check the typed rejection code and logs (no secrets) and retry after fixing the manifest,
  signature, hash, commit or channel.
- **Dev rollback:** the owner may restore the previous signed `latest.json`, signature and artifacts on the
  dev channel endpoint (keep old artifacts immutable). Builds on the higher version will not
  downgrade automatically because `allowDowngrades: false`; reinstall the older installer manually
  if a lower version is required.
- **Stable rollback:** automatic downgrade is intentionally disabled. Roll forward with a new
  higher version containing the revert, or have the owner provide the previous signed installer
  for a manual clean reinstall; publish release notes. Never disable signature/hash/commit/
  channel checks to force a rollback.
- Stale/failed update cleanup: staged installers live in the updater temp dir; retry after a
  failed download/verification re-verifies bytes. If an installer was interrupted, re-run the
  update or reinstall the same/previous signed build; keep user data under the frozen identifier
  unless an owner-approved identifier migration says otherwise.

## 8. Known limitations and deviations

- Key provisioning, CI secrets, endpoint hosting and publishing require owner approval.
  The default public key is empty and
  endpoints are blank in the app config; base builds fail closed. The test-only fixture key under
  `scripts/desktop-release/tests/fixtures/p6_07_test_only/` is not production material.
- The clean-profile Windows smoke and real update install/relaunch have **not** been executed in
  this headless agent pass; §6 is the exact manual runbook.
- Windows handoff tests use an intentionally non-executable payload. A real Windows installation
  and restart remain part of the clean-profile checklist.
- Windows Authenticode code signing is optional later; not configured (SmartScreen may warn).
  MSI/WiX, distribution packages and macOS packaging remain out of scope.
- First NSIS bundle requires network access to populate `%LOCALAPPDATA%\tauri`; release workflow
  uses the Windows runner.
- `tauri-plugin-store` is not used (non-secret settings use the typed JSON store from P6-01).

## 9. Handoff to P8-05 (rebrand & release)

- Verify the final domain/trademark and decide whether `dev.erikibolya.atrium` stays frozen. If it
  changes, document migration for:
  - NSIS install/upgrade and updater identity (new identifier means a new install/update path;
    old installs cannot auto-update into it);
  - WebView2 user data and app config/data directories;
  - OS keyring credential target (`dev.erikibolya.atrium` / `profile:<id>:credential`) — users
    must re-authenticate or migrate credentials.
- Replace placeholder icons with final brand assets, keeping the validated sizes; update
  publisher/copyright/product metadata and release notes. Re-run `check.mjs` and both test suites.
- Coordinate the owner key ceremony (§4) and CI environment/secrets/variables; keep private key
  material out of the repo and docs. Verify the real public key is configured before any stable
  release.
- Final release version bump/tag/release and clean-profile smoke evidence remain owner-approved
  steps; no `main` push/tag automation is added by P6-07.
