# `blazor-static` renderer adapter (P4-05)

First-party renderer protocol v1 adapter that resolves a project-local/sandbox `.NET` SDK,
builds a Razor/Blazor project from a sanitized read-only source snapshot offline, static-renders
declared components with the .NET `HtmlRenderer`, optionally rebuilds Tailwind CSS from source,
and returns sanitized preview HTML/CSS/assets plus a normalized manifest.

It never fakes screenshots (preview-only variants omit `screenshot_path`), never copies
committed stale CSS as built output, never writes host configuration/registry/PATH/global
NuGet/cache state, and fails with typed infrastructure/task errors instead of producing partial
output.

## Layout and packaging

- binary target: `atrium-renderer-blazor-static`
- adapter source: `crates/atrium-renderer/adapters/blazor-static/src/main.rs`
  (embedding the tiny C# static-render helper source and helper `.csproj` template; generated
  into a fresh isolated workspace at render time, so the adapter is a single self-contained
  executable inside bubblewrap/Docker mounts)
- checked-in fixtures:
  - `fixtures/razor-app/` — framework-only `Microsoft.NET.Sdk.Razor` `net10.0` fixture with
    `Pages/Home.razor` (deterministic markup + multithreaded `Parallel.For`/GC workload),
    `Pages/About.razor`, `Styles/app.css` Tailwind input, committed stale
    `wwwroot/styles/app.css`, malicious-ish `wwwroot/styles/site.css`/`assets/logo.svg`,
    `wwwroot/app.js`, and offline fixture Tailwind script `tools/tailwind-build.mjs`
  - `fixtures/broken-app/` — compile-error fixture for `build_failed` coverage
- integration tests: `crates/atrium-renderer/tests/p4_05_blazor_static.rs`

Build with `cargo build -p atrium-renderer --bin atrium-renderer-blazor-static`. The worker
locates it via its adapter registry / project-local toolchain directories (never host-global
installs or host `PATH`).

## Registration, version reporting and invocation

- adapter name: `blazor-static`
- protocol version: `1`; supported actions: `validate`, `render`
- package/version: `env!("CARGO_PKG_VERSION")` of `atrium-renderer`, reported honestly via
  `--version`, manifest `adapter`, `blazor_static_package()` and registry descriptors
- registry helpers: `RendererRegistry::with_blazor_static(program)` /
  `find_adapter_executable(&dirs, "blazor-static")`
- workspace convention: read-only source snapshot `<cwd>/source/<project.source_dir>`, fresh
  writable output `<cwd>/<output_dir>` (`out`), isolated scratch under `<cwd>/home`, `<cwd>/tmp`,
  `<cwd>/cache`.

Toolchain resolution (from the adapter's sandbox environment only; no host fallback):

- `.NET` SDK: explicit dev override `ATRIUM_RENDERER_DOTNET_BIN`, otherwise `dotnet`/`dotnet.exe`
  in the sandbox `PATH` (worker `toolchain_paths` are prepended to `PATH`, e.g. a read-only mount
  of the SDK root at `/opt/toolchains/N`). Missing -> `toolchain_missing`
  (`details.reason = "dotnet_missing"`). The canonical executable parent is used for
  `DOTNET_ROOT` when it contains an `sdk/` directory (correct project-local resolution/mount in
  bubblewrap). SDK/TFM checks (`--list-sdks`, `netX.Y`) report `toolchain_mismatch` for missing
  major/TFM support.
- Tailwind source build:
  - `generator = "script"`: Node 24 (24.24.0) resolved from `ATRIUM_RENDERER_NODE_BIN` or sandbox
    `PATH`; missing -> `toolchain_missing` `node_missing`, wrong major -> `toolchain_mismatch`.
    Invokes `node <work>/src/<tailwind.script> <work>/src <inputAbs> <outputCssAbs>` from the
    copied source root.
  - `generator = "cli"`: `ATRIUM_RENDERER_TAILWIND_BIN` or `tailwindcss`/`tailwindcss.exe` in
    sandbox `PATH`; invokes `tailwindcss -i <inputAbs> -o <outputCssAbs> --minify`. Missing ->
    `toolchain_missing` `tailwind_cli_missing`.
- Child environment allowlist: only `PATH`, `SystemRoot`/`WINDIR`, Windows system-directory
  variables (Program Files/ProgramData derived from `SystemRoot` when the sandbox allowlist
  omits them, required by NuGet/MSBuild on Windows dev hosts), locale, plus isolated overrides:
  `HOME`/`USERPROFILE`/`APPDATA`/`LOCALAPPDATA` under `<workspace>/home`,
  `DOTNET_CLI_HOME=<workspace>/home/dotnet`, `TMPDIR`/`TMP`/`TEMP=<workspace>/tmp`,
  `NUGET_PACKAGES=<workspace>/cache/nuget`, `NUGET_HTTP_CACHE_PATH`,
  `NUGET_PLUGINS_CACHE_PATH`, `NUGET_SCRATCH` under workspace cache,
  `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`, telemetry/first-run disabled,
  `DOTNET_MULTILEVEL_LOOKUP=0`, `MSBUILDDISABLENODEREUSE=1`,
  `DOTNET_CLI_USE_MSBUILD_SERVER=0`, `DOTNET_ROOT`.

Worker/CI provisioning required:

1. A `.NET` SDK capable of building `net10.0` with the `Microsoft.NETCore.App.Ref` /
   `Microsoft.AspNetCore.App.Ref` targeting packs installed in the SDK (local Windows has SDK
   11.0.101 with 10.0.16 packs; WSL has SDK 10.0.405). No NuGet package references are needed
   for the framework-only fixture; offline restore clears all package sources.
2. Node 24.24.0 on the sandbox toolchain/PATH when Tailwind is built from source via a project
   script; a project-local `tailwindcss` CLI binary on the toolchain/PATH when using
   `generator = "cli"`.
3. A native Linux checkout/worker root for WSL bubblewrap runs; Windows process mode is a
   dev-only fallback and not a security boundary. Linux CI must provision the SDK and Node 24
   and run under bubblewrap/Docker for real containment/limit evidence.
4. **NuGet cache note:** this adapter uses the documented sandbox writable cache scratch
   `<workspace>/cache/nuget` with cleared package sources (`NuGet.config` at the workspace root,
   `--configfile` + `--packages`), so host global `~/.nuget` caches are never read or written.
   Projects requiring external packages need a project-local/read-only cache mount seeded into
   the workspace cache or a future P4-02 cache-mount extension; missing packages fail with
   `toolchain_missing` (`details.reason = "offline_restore_failed"`), never network fallback.

## Protocol and `adapter_config`

One `RenderRequest` JSON line on stdin; NDJSON `progress`/`log` messages and one terminal
`result` or `error`; exit 0 after either. Protocol version mismatch -> `protocol_error`
(`details.reason = "protocol_unsupported"`); wrong adapter/malformed input -> `protocol_error`.
Unknown config fields are rejected strictly.

Strict `adapter_config` object:

| Field | Values / contract |
|---|---|
| `project` | required safe relative POSIX path to a `.csproj` using `Microsoft.NET.Sdk.Razor` or `Microsoft.NET.Sdk.Web` |
| `target_framework` | default `net10.0`; must be present in the project's `<TargetFramework>`/`<TargetFrameworks>` |
| `sdk_major` | optional required SDK major (`6..=99`); selected matching SDK is pinned with a generated `global.json`; missing major -> `toolchain_mismatch` |
| `configuration` | `Release` (default) or `Debug` |
| `components` | route -> component full type name map (e.g. `"/": "FixtureApp.Pages.Home"`); every requested variant route must resolve |
| `component` | optional fallback component for routes not in `components` |
| `assets` | optional safe relative assets directory (default `wwwroot`; `null` disables). Scripts are not emitted; stale Tailwind output path is skipped |
| `tailwind` | optional `{ "input", "output", "script"?, "generator": "script"\|"cli", "timeout_ms"? }`; `input`/`script` must exist in source |
| `assembly` | optional safe assembly identifier (default project file stem) |

`validate` checks config/source paths, project SDK/TFM match, assets/tailwind inputs, route
mappings and .NET/Node/Tailwind toolchain availability; it writes nothing. Interactive Blazor
runtime scripts are not relied on: the adapter static-renders component markup and strips
scripts/warns during sanitization; components requiring JS interop/runtime are a documented
static limitation.

## Build / render behavior

1. Copies the read-only source snapshot into a fresh isolated build work directory
   (`<workspace>/tmp/atrium-blazor-build-*`) rejecting symlinks/non-regular files/excluded secret
   paths and skipping committed `bin`, `obj`, `node_modules`, `dist` stale outputs. Source
   snapshot stays read-only/untouched; work dir is removed on exit.
2. Writes a cleared-source `NuGet.config`, optional SDK-pinning `global.json`, and a generated
   framework-only helper project (`Microsoft.NET.Sdk` + `Microsoft.AspNetCore.App` framework
   reference + `ProjectReference` to the copied project) and C# helper that loads the compiled
   project assembly and calls `Microsoft.AspNetCore.Components.Web.HtmlRenderer` for each
   unique requested route/component.
3. Runs `dotnet restore helper/Helper.csproj --configfile NuGet.config --packages
   <workspace>/cache/nuget`, `dotnet build ... --no-restore -p:UseSharedCompilation=false
   -nr:false`, then `dotnet helper/bin/<Configuration>/<tfm>/AtriumBlazorRender.dll
   helper-job.json helper-result.json`. The helper observes and reports the actual
   `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH` value; the adapter verifies it equals `false`.
4. Optionally rebuilds Tailwind CSS from source (see config) into a fresh file in the work
   directory. Stale committed CSS matching `tailwind.output` is never copied; a bounded warning
   is recorded. Fixture `tools/tailwind-build.mjs` is a dependency-free deterministic offline
   stand-in for the Tailwind CLI (available in the checked-in fixture only; production profiles
   declare a project-local Tailwind CLI or project script).
5. For each requested variant in request order: emits sanitized static assets from the assets
   directory (skipping scripts and stale Tailwind CSS), emits the freshly built CSS at
   `variants/<id>/<tailwind.output>`, wraps the rendered component markup in a minimal HTML
   document (`data-theme` attribute when requested, stylesheet link) at
   `variants/<id>/index.html`, and omits `screenshot_path`.
6. Every emitted HTML/CSS/SVG file is sanitized with the shared P4-02 sanitizer; binaries are
   copied byte-for-byte; hashes/sizes are computed from actual bytes; caps
   (`max_artifacts`/`max_artifact_bytes`/`max_total_artifact_bytes`) and output containment are
   enforced; manifest variants/artifacts are deterministic and sorted.

Manifest metadata includes:

- `build`: `source_build: true`, `tailwind_from_source`, `tailwind_generator`, `tailwind_tool`,
  `target_framework`, `configuration`, `project`, `assets`, `static_render:
  "blazor-html-renderer"`
- `toolchain`: `dotnet` (selected SDK version), `sdk`, `dotnet_default`,
  `dotnet_add_global_tools_to_path: false`, `nuget_offline_restore: true`,
  `isolated_cli_home: true`, `node` when Tailwind used a script, and
  `sandbox: { address_space_bytes_minimum, rlimit_nproc_per_uid: null, target_framework }`
- `adapter`: name `blazor-static`, version, protocol version 1, `static_render: true`

No screenshots/PDF are generated by `blazor-static`; compose with `playwright-web` later for
visual captures instead of faking images.

## Errors (CONTRACTS §7.2)

| Situation | Code | Classification |
|---|---|---|
| invalid/unknown config, bad component/paths/generator, low address-space limit | `config_invalid` | task |
| missing project/TFM mismatch/SDK kind/missing assets/Tailwind input, missing component type | `validation_failed` | task |
| project compile error, Tailwind script/CLI failure, render failure | `build_failed` | task |
| dotnet/SDK/Node/Tailwind CLI missing, offline restore missing package | `toolchain_missing` | infrastructure |
| SDK major/TFM unsupported, version mismatch, `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH` not false | `toolchain_mismatch` | infrastructure |
| restore/build/render/tailwind/wall timeout | `timeout` | infrastructure |
| helper missing result/crash | `renderer_crash` | infrastructure |
| artifact caps/sanitizer cap/IO | `artifact_io_failed` / `hash_mismatch` | infrastructure |
| malformed request/NDJSON/protocol/version/adapter mismatch | `protocol_error` | infrastructure |

The P4-02 orchestrator independently verifies classification and output hashes/sanitization.

## Renderer lesson regression notes (AgentAtrium/Redline audit)

- **Stale CSS / Tailwind-from-source:** fixtures contain committed stale
  `wwwroot/styles/app.css` with `.stale-only-marker`/stale `#ff0000`; the render test asserts the
  emitted CSS contains freshly compiled source classes/colors, never the stale marker/color, and
  metadata records `build.tailwind_from_source = true`. Missing Tailwind toolchain returns typed
  `toolchain_missing`/`config_invalid`; committed CSS is never copied as built output.
- **Correct `dotnet` resolution/mount:** `dotnet` is resolved only from the sandbox
  `PATH`/toolchain dirs or explicit `ATRIUM_RENDERER_DOTNET_BIN`; canonical root is passed as
  `DOTNET_ROOT`; helper child processes get the isolated environment. Tests assert manifest
  metadata carries the resolved SDK version and no host/workspace paths leak. WSL bubblewrap
  must mount the SDK root read-only as a toolchain path (provisioning gap on Linux CI until
  configured).
- **Tailwind resolution:** Node 24/CLI resolved from sandbox `PATH`/toolchain; wrong/missing
  versions fail typed; fixture uses checked-in project script, production uses project-local
  CLI/script. No host global npm installs.
- **NuGet offline/no host writes:** cleared `NuGet.config`, isolated `NUGET_PACKAGES`/HTTP/plugin/
  scratch/CLI_HOME/HOME/APPDATA/temp under the workspace; `DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`
  is set and observed from the helper process (`metadata.toolchain.dotnet_add_global_tools_to_path
  = false`); test asserts `<workspace>/home/dotnet` is created and framework-only restore/build
  succeeds offline. Host `~/.nuget` is never used.
- **Address-space/GC cap:** adapter rejects `limits.address_space_bytes` below
  `MIN_RENDER_ADDRESS_SPACE_BYTES` (1 GiB) or below `memory_bytes` with typed `config_invalid`
  (`details.reason = "address_space_too_low"`) and records the minimum in metadata. P4-02's
  sandbox plan enforces the same minimum (default 6 GiB); the fixture's Razor component executes
  a multithreaded `Parallel.For` allocation/GC workload and asserts `gc-work-ok-` appears in
  rendered HTML. The fixture test passes on Windows process mode; real RLIMIT/address-space
  enforcement needs the Linux bubblewrap/Docker CI run.
- **No low per-UID `RLIMIT_NPROC`:** P4-02 sandbox plan leaves `rlimit_nproc: None` (contract
  `MIN_RENDER_RLIMIT_NPROC = 4096`); adapter metadata records `rlimit_nproc_per_uid: null` and
  the multithreaded fixture exercises threads/process spawn. Real bubblewrap regression belongs
  to the Linux sandbox suite (P4-02) plus a provisioned Linux CI run.
- **Timeouts/process kill/infrastructure classification:** every dotnet/node command runs in
  its own process group (Unix) and is killed via the shared process-tree killer on timeout;
  build compile errors are task `build_failed`; missing SDK/packages/Node/Tailwind are
  infrastructure `toolchain_missing`/`toolchain_mismatch`; test asserts classification.
- **Secrets/source snapshot:** tracked `.env`/private key sentinels are excluded by the P4-02
  snapshot; render test asserts absence from manifest and artifacts. Output containment rejects
  symlinks/escapes; scripts are never emitted into static previews.

## Fixtures and tests

`tests/p4_05_blazor_static.rs` covers descriptor/CLI honesty, direct protocol errors, strict
config/source/TFM/route validation, low address-space rejection, missing dotnet/Node/Tailwind
CLI typed toolchain errors, SDK major mismatch, offline build/render of the checked-in Razor
fixture through the P4-02 orchestrator (validate writes nothing; render emits sanitized HTML/CSS/
SVG/assets with hashes/sizes, no scripts, Tailwind-from-source fresh CSS, metadata/toolchain
lesson assertions, no secrets/paths), and broken-project compile failure -> task `build_failed`.

Local evidence (Windows host, 2026-12-16): .NET SDK 11.0.101 (with 10.0 ref packs) + Node 24.24.0,
all 5 tests passed including real offline restore/build/static render (~8s). If .NET or Node 24
is unavailable in CI/WSL, tests print explicit `eprintln!("SKIP: ...")`; renders are never faked.
CI/WSL provisioning gaps: provision .NET SDK 10.0.x+ with `net10.0` targeting packs and Node 24,
plus a native Linux checkout and real bubblewrap/Docker sandbox run for containment/RLIMIT/GC
lesson evidence; Windows process mode is dev-only and not a security boundary.
