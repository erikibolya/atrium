# `playwright-web` renderer adapter (P4-04)

First-party renderer protocol v1 adapter that builds/serves a web project profile from source,
drives a real headless Chrome/Chromium/Edge over the DevTools Protocol (CDP) and returns
sanitized preview HTML/CSS/assets, PNG screenshots, optional PDFs and a normalized manifest.

No npm install, Playwright package download or network access is required: the Node 24 driver is
dependency-free and uses only Node built-ins (`node:http`, `node:fs`, global `fetch`/`WebSocket`).
The embedded driver is `driver/render.mjs`; the Rust wrapper embeds it into the isolated render
workspace at runtime, so the adapter remains a single self-contained executable inside
bubblewrap/Docker mounts.

## Layout and packaging

- binary target: `atrium-renderer-playwright-web`
- Rust adapter/protocol wrapper: `crates/atrium-renderer/adapters/playwright-web/src/main.rs`
- embedded Node 24 driver: `crates/atrium-renderer/adapters/playwright-web/driver/render.mjs`
- package metadata (dependency-free; no `node_modules`/`package-lock.json` install needed):
  `crates/atrium-renderer/adapters/playwright-web/package.json`
- checked-in fixtures: `fixtures/static-site`, `fixtures/tailwind-source`, `fixtures/broken-build`,
  `fixtures/hanging-build`
- integration tests: `crates/atrium-renderer/tests/p4_04_playwright_web.rs`

Build with `cargo build -p atrium-renderer --bin atrium-renderer-playwright-web`. The worker finds
the executable via its adapter registry / project-local toolchain directories (never a host-global
install or host `PATH`).

## Registration, version reporting and invocation

- adapter name: `playwright-web`
- protocol version: `1`; supported actions: `validate`, `render`
- package/version: `env!("CARGO_PKG_VERSION")` of `atrium-renderer` (reported honestly by
  `--version`, manifest `adapter` block, `playwright_web_package()` and registry descriptors)
- registry helpers: `RendererRegistry::with_playwright_web(program)` /
  `find_adapter_executable(&dirs, "playwright-web")`
- workspace convention (shared with P4-02): source snapshot is `<cwd>/source/<project.source_dir>`
  (read-only), output is `<cwd>/<output_dir>` (`out`), scratch is `<cwd>/tmp`, `home`, `cache`.

Toolchain resolution (from the adapter's sandbox environment only; no host fallback):

- Node 24: explicit dev override `ATRIUM_RENDERER_NODE_BIN`, otherwise `node`/`node.exe` in the
  sandbox `PATH` (sandbox `toolchain_paths` are prepended to `PATH`). Missing -> typed
  `toolchain_missing` (`details.reason = "node_missing"`); wrong major -> `toolchain_mismatch`.
- Browser: `ATRIUM_RENDERER_BROWSER_BIN`, `CHROME_PATH` or `EDGE_PATH` if set, otherwise executable
  names in sandbox `PATH` (`chrome.exe`/`chromium.exe`/`msedge.exe`/`headless_shell.exe` on
  Windows; `google-chrome`, `google-chrome-stable`, `chromium`, `chromium-browser`, `chrome`,
  `msedge`, `headless_shell` on Linux/macOS). Missing -> `toolchain_missing`
  (`details.reason = "browser_missing"`).
- Tailwind CLI (only when `tailwind.generator = "cli"`): `ATRIUM_RENDERER_TAILWIND_BIN`, otherwise
  `tailwindcss`/`tailwindcss.exe` in sandbox `PATH`; missing -> `toolchain_missing`
  (`details.reason = "tailwind_cli_missing"`).

Worker/CI provisioning required:

1. Mount a Node 24.24.0 toolchain directory (read-only) as a sandbox toolchain path / PATH entry.
2. Mount a Playwright/Chromium cache or system Chromium/Chrome directory as a toolchain path /
   PATH entry (or expose an allowlisted browser env var). On Linux/WSL also provision the browser
   runtime libraries (`libnss3`, `libatk`, `libgbm`, fonts, etc.). Playwright's Chromium
   `headless_shell` is detected by name if provisioned under the toolchain path.
3. The current P4-02 sandbox default env allowlist passes `PATH` (toolchain dirs) but not custom
   `ATRIUM_RENDERER_*` env variables; provision tools on `toolchain_paths`/`PATH` (or extend the
   worker/sandbox env allowlist additively).
4. `playwright-web` needs isolated loopback for the local static server and CDP endpoint. The
   orchestrator/test must configure `SandboxConfig.network = RenderNetworkPolicy::IsolatedLoopback`
   (or `ATRIUM_RENDERER_NETWORK_POLICY=isolated_loopback`); default `Disabled` has no loopback.
   The P4-02 bubblewrap launcher already brings `lo` up inside the isolated netns when loopback
   policy is selected. Process mode is a dev/Windows fallback and explicitly **not** a security
   boundary.

## Protocol and `adapter_config`

One `RenderRequest` JSON line on stdin; NDJSON `progress`/`log` messages plus one terminal
`result` or `error`; exit 0 after either. Protocol version mismatch returns `protocol_error`
with `details.reason = "protocol_unsupported"`. Wrong adapter / malformed input is
`protocol_error`. Unknown config fields are rejected strictly.

Strict `adapter_config` object:

| Field | Values / contract |
|---|---|
| `profile` | required: `static`, `tailwind_source`, or `node_build` |
| `entry` | safe relative POSIX path (default `index.html`); entry page in source/built site |
| `base_path` | optional absolute path prefix ending with `/` (default `/`), only `A-Za-z0-9._/-` |
| `build` | only `node_build`: `{ "script": "tools/build.mjs", "args": [], "timeout_ms": 1000..wall }`; script path must be relative, contained, regular, non-symlink |
| `tailwind` | required for `tailwind_source`, optional post-step for `node_build`: `{ "input", "output", "script"?, "generator": "script"\|"cli", "timeout_ms"? }` |
| `pdf` | optional bool (default `false`): emit `artifacts/<id>.pdf` per variant |
| `screenshot_mode` | `viewport` (default; exact `width*dsf x height*dsf` screenshot) or `full_page` |
| `port` | optional loopback port `1024..=65535` (default ephemeral `0`) |

Profile semantics:

- `static`: serves the read-only source snapshot directly; CSS/assets are treated as prebuilt
  input; `metadata.build.tailwind_from_source = false`. A source-build request must use another
  profile/adapter (static-html rejects Tailwind-from-source configs with `source_build_required`).
- `tailwind_source`: copies the source tree to a fresh work directory **excluding the declared
  `tailwind.output` path**, then rebuilds CSS from source into the fresh build directory:
  - `generator = "script"`: invokes `node <source>/<tailwind.script> <sourceRoot> <inputAbs> <outputCssAbs>`
    with cwd = source root and the sandbox environment; the script must scan source markup and
    write fresh CSS to the output path.
  - `generator = "cli"`: invokes resolved `tailwindcss -i <input> -o <output> --minify` with cwd =
    source root.
  - If neither tool is available the adapter fails with `toolchain_missing`/`config_invalid`;
    committed stale CSS is never copied or served. `metadata.build.tailwind_from_source = true`
    and `tailwind_generator` are recorded.
- `node_build`: creates a fresh empty build directory and invokes
  `node <source>/<build.script> <fresh_build_dir> [args...]` with cwd = source root; the script
  must produce the complete built site in the given directory. Committed `dist/`, stale CSS or
  other committed build outputs are never served. Optional `tailwind` runs a fresh CSS build
  into the built site after the build step. Build script failure -> task `build_failed`; timeout
  -> infrastructure `timeout`.

The Rust wrapper validates config/source paths (containment, symlinks, missing entries/scripts)
before resolving toolchains; `validate` writes nothing and checks profile, source, toolchain
presence and version compatibility. `node_build` entry presence is verified during `render`.

## Render / capture behavior

- Serves the effective site on `127.0.0.1` (ephemeral loopback port), resolves routes (`/`,
  `/about` -> `about.html`/`about/index.html`), rejects traversal/symlinks, and never serves
  script files into the stored preview.
- Launches headless Chrome/Chromium/Edge (`--headless=new`, isolated `--user-data-dir` under the
  workspace tmp dir, `--remote-debugging-port=0`, background networking disabled,
  `--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`). `--no-sandbox` is passed because
  the adapter itself must run inside the outer P4-02 sandbox; process mode is dev-only.
- CDP `Fetch` interception allows only the local preview origin (plus `data:`/`blob:`/`about:`)
  and fails every external request (`BlockedByClient`), recording a bounded warning. Tests prove a
  host loopback listener is never reached while the local preview still renders.
- Per variant: sets viewport/device scale factor, theme (`data-theme` init script +
  `prefers-color-scheme` emulation), navigates the requested route with bounded load/ready waits
  (`document.fonts.ready` + two animation frames, no unbounded sleeps), captures a PNG screenshot
  with valid PNG signature/IHDR dimensions checked against the requested viewport (`viewport`
  mode) or content size (`full_page`), optional PDF checked for `%PDF-`, and serializes
  `document.documentElement.outerHTML` as the preview HTML snapshot.
- Copies built CSS/assets per variant (skipping scripts with a warning), writes the snapshot at
  `variants/<id>/<entry>`, and emits `artifacts/<id>.png` (+ `.pdf`). All files are relative POSIX
  paths under `out/`.
- The Rust wrapper owns final output safety: scans `out/` rejecting symlinks/hardlinks/undeclared
  files/scripts, sanitizes HTML/CSS/SVG with the shared P4-02 sanitizer, recomputes honest
  `sha256:`/size fields, enforces `max_artifacts`/`max_artifact_bytes`/`max_total_artifact_bytes`,
  sorts artifacts deterministically and builds the normalized manifest (variant order matches the
  request; `preview_path`/`screenshot_path` declared in `artifact_paths`; `screenshot_path` omitted
  only if no screenshot).
- Environment/capture output is bounded; logs/warnings/errors are fixed or redacted; build tool
  stdout/stderr is not echoed raw (only bounded redacted warnings on failures). PDFs are untrusted
  artifacts and must only be served through the artifact store with access control, never inline
  preview execution.

Manifest metadata includes `build.profile`, `build.source_build`, `build.tailwind_from_source`,
`build.tailwind_generator`, `build.entry`, `build.base_path`, `build.screenshot_mode`, `build.pdf`,
`toolchain.node`, `toolchain.browser`, `toolchain.browser_version` (from CDP `/json/version`) and
`adapter` name/version/protocol.

## Errors (CONTRACTS §7.2)

| Situation | Code | Classification |
|---|---|---|
| invalid/unknown config, bad paths, unsupported profile, bad port/args | `config_invalid` | task |
| missing source entry/script/input, unsafe source tree/symlink | `validation_failed` | task |
| missing route in built site / component build issue | `validation_failed` / `build_failed` | task |
| project build step or Tailwind source build exits non-zero | `build_failed` | task |
| Node/browser/Tailwind CLI not resolved, node spawn failure | `toolchain_missing` | infrastructure |
| Node major != 24, version unreadable | `toolchain_mismatch` / `toolchain_missing` | infrastructure |
| build/navigation/browser startup timeout, orchestrator wall timeout | `timeout` | infrastructure |
| browser launch/CDP/screenshot/PDF/DOM capture failure | `renderer_crash` | infrastructure |
| artifact caps, sanitizer output cap, helper stdout cap | `artifact_io_failed` / `output_limit` | infrastructure |
| manifest/path/scripts/undeclared files | `manifest_invalid` / `artifact_io_failed` | infrastructure |
| malformed request/NDJSON, protocol/version/adapter mismatch | `protocol_error` | infrastructure |

All errors are emitted with the exact contract classification; the P4-02 orchestrator
independently validates classification and output hashes.

## Fixtures and tests

`tests/p4_04_playwright_web.rs` covers:

- descriptor/package/version/CLI `--version` honesty, registry selection, protocol mismatch,
  wrong adapter, strict config/source validation and typed error mapping (no browser/Node needed);
- missing Node (`node_missing`) and missing browser (`browser_missing`) typed toolchain errors;
- real headless Chrome render of the checked-in static fixture at desktop (1200x800), phone
  (390x844 @2x) and `/about` variants with PDF enabled: validates manifest, hashes/sizes, PNG
  pixel colors (including `data-theme` dark variant), PDF magic, DOM snapshot hydration +
  sanitization (scripts/handlers/external URLs stripped), no secret sentinel/host path leaks,
  `validate` writes nothing, and a host `127.0.0.1` listener is never reached;
- Tailwind source build fixture with committed stale CSS: asserts fresh CSS contains source
  classes/color, stale marker/stale color never appears, screenshot pixel is the fresh color,
  `build.tailwind_from_source = true`, and missing Tailwind CLI is typed `toolchain_missing`;
- broken build -> task `build_failed`, hanging build with `timeout_ms` -> infrastructure `timeout`
  (process tree killed, bounded time).

Local evidence (Windows host, 2026-12-16): Node 24.24.0 + Chrome 159.0.8154.59, all 6 tests
passed including real headless render (`3.6s`). A browser/Node absence in CI produces an explicit
`eprintln!("SKIP: ...")` in the test output; renders are never faked. CI/WSL provisioning gaps:
Linux CI needs project-local Node 24 (`actions/setup-node` 24.24.0), a provisioned Chromium
binary/cache and its shared libraries, and bubblewrap/Docker sandbox coverage to exercise real
containment (loopback isolation, read-only toolchain/source, resource limits). WSL currently has
no Node 24/Chromium/checkout; provision a native Linux checkout with `.tools/linux-x64/node` and a
Chromium binary under a worker toolchain path.
