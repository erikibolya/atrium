# `static-html` renderer adapter (P4-03)

First-party renderer protocol v1 adapter executable for static HTML/CSS/SVG sites.

## Layout and packaging

The workspace root `Cargo.toml` is orchestrator-owned, so the adapter is packaged as a binary
target of the `atrium-renderer` crate instead of a new workspace member:

- binary target: `atrium-renderer-static-html`
- source: `crates/atrium-renderer/adapters/static-html/src/main.rs`
- checked-in fixture site: `crates/atrium-renderer/adapters/static-html/fixtures/site/`
- integration tests: `crates/atrium-renderer/tests/p4_03_static_html.rs`

Build with `cargo build -p atrium-renderer --bin atrium-renderer-static-html`; the worker finds
it via `ATRIUM_RENDERER_STATIC_HTML_BIN` or next to the `atrium-worker` executable / project-local
toolchain directories. It never relies on a host-global install or host `PATH`.

## Registration / version reporting

- adapter name: `static-html`
- protocol version: `1`
- package version: `env!("CARGO_PKG_VERSION")` of `atrium-renderer` (reported honestly via
  `--version`, the manifest `adapter` block and worker registration)
- supported actions: `validate`, `render`
- `RendererAdapterPackage` descriptor: `atrium_renderer::registry::static_html_package()`
- worker registration helper: `RendererDispatchHandler::registrations()` (fed to
  `WorkerRuntime::with_renderers`)

## Protocol

Reads exactly one `RenderRequest` JSON line on stdin and writes NDJSON `progress`/`log` messages
plus exactly one terminal `result` manifest or `error` message on stdout, then exits 0. Unknown
config fields are rejected strictly; protocol version mismatch returns a `protocol_error` with
`details.reason = "protocol_unsupported"` (the P1-07 `RendererErrorCode` enum has no separate
variant; the orchestrator surfaces the same machine reason).

The source snapshot is read from `<cwd>/source/<project.source_dir>` (the orchestrator's
deterministic workspace layout shared with bubblewrap/Docker mounts at `/work/source`). Output is
written under `<cwd>/<output_dir>/variants/<variant_id>/...` (orchestrator uses `out`).

## `adapter_config`

Strict object:

- `entry` (default `index.html`): safe relative POSIX path to the entry HTML inside the source tree.
- `styles` (default `built`): `built` or `none`. Static assets are treated as prebuilt input; the
  manifest records `metadata.build.tailwind_from_source = false`.
- `base_path` (optional): safe relative POSIX base path recorded in manifest metadata.
- `tailwind_from_source` (optional bool): must be `false`; `true` is rejected.

Source-built Tailwind/style configurations (`styles: "tailwind"|"source"` or
`tailwind_from_source: true`) fail with a typed task `config_invalid` error
(`details.reason = "source_build_required"`, `suggested_adapters = ["playwright-web",
"blazor-static"]`). The adapter never silently copies stale committed CSS as a source-built result.
A project profile that needs Tailwind rebuilt from source must select a source-building adapter.

## Validation and rendering

- `validate`: validates config, entry, referenced local assets and scans HTML/CSS/SVG in memory for
  sanitizer warnings; writes no output files (the orchestrator also rejects non-empty output).
- `render`: copies/sanitizes the static tree into each requested `variants/<id>/` directory,
  strips scripts/JS files and secret files, sanitizes HTML/CSS/SVG with the shared P4-02 sanitizer,
  preserves relative asset links, computes honest canonical `sha256:` hashes and byte sizes, omits
  `screenshot_path` (no fake screenshots without a browser adapter), and emits deterministic
  request-ordered variants and path-sorted artifacts.
- Workspace escape/symlink/path traversal, missing entries/assets, oversized outputs and limit
  violations fail with typed `validation_failed`/`config_invalid` (task) or
  `artifact_io_failed`/`hash_mismatch` (infrastructure) errors; messages contain no host paths or
  secrets.

## Errors

| Situation | Code | Classification |
|---|---|---|
| invalid/unknown config, bad paths, source-build request | `config_invalid` | task |
| missing entry/asset, symlink/unsafe source tree | `validation_failed` | task |
| missing request/NDJSON/adapter mismatch/unsupported version | `protocol_error` | infrastructure |
| read/write/limit failures | `artifact_io_failed` | infrastructure |

The orchestrator re-sanitizes and independently verifies all output artifacts/hashes after the
adapter exits; the adapter's own sanitization is not the only boundary. Previews must still be
served under `RENDER_PREVIEW_CSP` in a sandboxed iframe without `allow-scripts`/`allow-same-origin`.
