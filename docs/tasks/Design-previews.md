# Design Studio previews

Creating a study persists a generation job. The supervisor dispatches `design.generate`
for active projects with active loops. An eligible worker claims it, prepares the project
repository in an isolated worktree, calls OpenCode, verifies static output and uploads
artifacts under the lease. A successful result binds the variants to those artifacts.
The worker generates HTML; a raster screenshot is optional. Selection remains human-only.

## Generate previews for an existing draft

For a draft with a non-empty brief, `POST /api/v1/projects/{project_id}/design/studies/{study_id}/generations`
with `{"expected_revision":N,"variant_count":3}` using the current study revision and a fresh
`Idempotency-Key`. Reuse the key and body if the response is lost. A task-linked draft requires
`task:read`, `capture:read` and `artifact:read` in addition to `design:write`.

The request retains the study and task link, reuses the latest round or creates round 1 if
missing, and queues one generation job in the same transaction. Opening a draft does not start
generation. A paused or single-task loop holds the job without a worker command or budget
reservation. Resuming all tasks also permits unrelated work in that project.

## Designer model selection

The supervisor resolves the Designer model from the linked task's team role, then the
project role. Without an override, the worker uses its configured default. A prescribed
model travels on the worker command. The worker must advertise `design-model-v1` and,
when it reports a model catalog, an exact match or the corresponding unqualified model.
`designer_model_unavailable` means that no eligible generation worker can use this
selection. Check the worker registration before starting another study.

Managed sign-in workers without a default advertise `explicit-model-required-v1`.
If all eligible workers require an explicit choice and the role has none, the server
reports `designer_model_required` before reserving budget. A worker joining later
also checks the command before claim. A compatible worker with a default can still
claim an unpinned job. Missing configuration consumes neither a generation attempt
nor an infrastructure retry. The study keeps the original brief.

In the desktop, a project manager can open **Configure Designer** from the failure,
save the appropriate role's provider/model and return to **Generate again** in the
same study. Older `opencode_config_invalid` messages for missing managed models
offer the same recovery. A member can ask a manager to make the change.

The server checks the selection again before issuing the lease. A changed selection
requires a new generation. A rejected preflight creates no usage record when the worker
confirms that no session started and reports no conflicting evidence. Usage already
observed during a failed session is retained.

## Diagnose before retrying

- Inspect the current job via `GET …/design/studies/{study_id}/generations`.
  `metadata.availability` is a read-time snapshot for queued and failed jobs. It uses
  recent workers with valid project claim grants and exposes no worker names or sessions.
  Studies have no team. A team-restricted PAT cannot access Studio, and a team-restricted
  agent token cannot contribute to availability, claim either design kind or continue
  an existing design lease (including events, uploads and results).
  Check project/loop state and supervisor dispatch if `command_id` is absent.
  Active jobs refresh every 15 seconds if an event is lost. Timer ticks skip an ongoing
  read; events during a read trigger one follow-up. A transient failure leaves the last
  snapshot with a warning. A 401, 403 or masked 404 removes the study and releases
  preview URLs. Retry the artifact check or preview load before requesting a rebuild.
- `no_generation_worker`: check worker heartbeat, claim grant and `design.generate`.
  `opencode_offline`: all eligible workers reported unsuccessful live probes. These probe
  health and active sessions without launching OpenCode; a worker may start it on demand.
  A missing probe or unknown version alone does not establish an outage.
- `static_html_renderer: false` means no eligible `design.render` worker advertises
  `static-html` for the supported protocol. Check the adapter installation and registration
  before requesting a separate render. Workers without compatible adapters omit
  `design.render`. The server checks adapter, protocol and stale build under the worker
  lock before claiming or charging an attempt. Generation has a built-in static verifier.
- Queued work should remain queued. For failures, inspect the redacted code, class and
  message. After repair, retry the current job with its study revision if permitted.
  When attempts are exhausted, a writer can request a fresh generation for the failed study.
  Never edit leases, retry counters or study state directly.

## Preview boundary

The desktop fetches authenticated `/preview` representations through the selected profile.
The server checks project access, artifact health and content and re-sanitizes HTML.
The proxy preserves raster bytes as base64 within its existing 16 MiB response limit.
The WebView accepts available HTML or PNG/JPEG/WebP as appropriate, creates a temporary
object URL and revokes it on replacement or unmount. HTML stays in an empty sandbox
with a restrictive local CSP. No raw artifact download, credential in a URL, or live
preview session is required.

The local HTML preview resolves stylesheet links, raster `img` sources and CSS raster
references through IDs in the variant's own artifact metadata. The sanitizer encodes
local raster URLs as inert CSS variables; the desktop resolves paths relative to the
referencing file, preserves stylesheet media and removes cache versions and fragments
before lookup. Only `?v=…` and plain fragments are accepted. Linked fonts and SVG
files are outside this path. The server's response CSP is unchanged.

Live frames require a matching study, selected variant and current revision. The session
wire format has no revision: Studio remembers the first observed revision per session
and checks its start against study and variant update times on reopen. Changing the
selection invalidates pending reads, starts and stops.

## Local verification

The P9-09 server scenario runs the supervisor, claims the job without an external
renderer, posts lease-bound preview uploads and verifies the saved variant IDs. It
then starts an Axum listener on loopback, fetches the descriptor, compares the
sanitized HTML and PNG bytes, and verifies both routes return 404 to another project.
The worker suite runs independently with a scripted OpenCode runtime and a local test
adapter. No paid generation or live worker configuration is part of these tests.

```sh
cargo test -j 2 -p atrium-server --test design_team_scope -- --test-threads=2
cargo test -j 2 -p atrium-renderer --test p4_02_sanitizer
cargo test -j 2 -p atrium-server -p atrium-worker --test p9_08_design_study_lifecycle --test p9_09_design_generation --test p9_10_design_studio_e2e --test p4_02_worker_fake_adapter --test p4_02_worker_render -- --test-threads=2
cargo test -j 2 --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
npm test --prefix apps/desktop -- p6_04_studio --maxWorkers=2
```
