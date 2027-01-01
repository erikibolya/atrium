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

## Authorize one preview on a stopped project

1. Keep the queue paused or stopped. Check the original brief, capture notes,
   Designer role and model. Wait for active commands, autonomous sessions and
   checkout synchronization to finish. A deploy drain still prevents dispatch.
2. Queue the current study, then choose **Run this preview only**. The desktop
   allows 15 minutes to start. The manager must confirm the study in a signed-in
   session. Cancelling leaves the loop unchanged. A stale selection needs a reload.
3. Check the resulting variants in Design. One authorization covers one claim,
   even after an infrastructure failure. The supervisor pauses again when this
   attempt ends or the job disappears. A retry requires a fresh decision.
   The start deadline does not cancel a running lease. Human approval of a
   variant creates a separate implementation task. The preview authorization
   cannot start that task.
4. Leave the project on hold unless the owner wants the other work to proceed.
   The Hub notice shows how many Ready tasks are waiting. **Resume project queue…**
   asks for a new duration of 1–60 minutes. This permits all eligible project
   work including publication of reviewed changes. Pausing an unrestricted
   queue can extend its deadline; work in progress can finish afterwards.

The loop resume endpoint accepts `only_generation: { job_id, study_revision }`
with `expected_revision` and an absolute future `deadline_at` within 24 hours.
The selection excludes `only_task_id`, `verify_existing` and `resume_all_tasks`.
Migration 0089 stores the job and its pre-claim attempt counter together. A lost
response calls for a fresh read of the loop and generation. A generic resume,
a PAT or a scheduled session cannot broaden the selection. Working hours may
lift a pause they imposed within the original time limit. Scheduling, claims,
checkout publication and Capture chat all respect the restriction. Use a new
interactive `resume_all_tasks: true` request with the current revision and a
future deadline within an hour to remove it. Every explicit whole-queue resume
uses the same rules, including after a single-task run. The server checks that
the start window and the original sign-in are still valid after writing the
selection and its audit. A failed check leaves the previous loop revision,
deadline and selection intact.

### Older studies linked through a task

For a screenshot that created a task, the copied intake round proves the
artifact link. The notes still belong to the capture's original round.
Only that creation link can select the original screenshot. The server
rechecks the selected source on replay, authorization, dispatch, claim,
completion and expired lease recovery. Manual rendering and preview recovery
check the same permissions and availability without copying capture content
into the render command.
An expired source can prevent generation or cancel an unclaimed command;
it must never cause a silent switch to a different screenshot. A cancelled
task stays cancelled. The model receives the brief and selected notes as
text. The worker removes generated capture metadata, source URLs and
duplicate note lines; it does not fetch or send the private image.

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

## Designer time limit

The server saves the Designer time limit in `limits.wall_timeout_ms` when it
creates a generation plan. The project setting `agent_timeout_ms` accepts
integers from 1 to 3,600,000. Missing or invalid settings use the server's
`ATRIUM_AGENT_TIMEOUT_MS` (30 minutes by default). This applies to Studio,
Brief, Capture and supervisor recovery. A separate `design.render` request
still has a three-minute ceiling and requires a compatible sandbox.

On a timeout, check the saved limit and the failure details. A connection or
stream can time out sooner. **Retry generation** uses the saved plan, including
the three-minute limit of older plans. **Generate again** creates a new plan
using the current settings. The worker bounds preflight, prompt, event stream,
transcript and statistics together, aborts on expiry and collects available
usage during cleanup. The loop's own deadline and worker lease still apply.

## Diagnose before retrying

- Check `render_availability` on the study detail. `adapters` lists the protocols
  supported by eligible renderers. `gate` explains a hold due to a paused queue,
  schedule, restricted run or inactive project. A busy renderer retains its
  capabilities; claims still require a free slot under the current capacity
  override. A worker that supports both command kinds can render while a
  generation waits for another model.
- `generation_plan_unreadable`, `generation_plan_invalid` and
  `generation_payload_too_large` require a new generation after correcting
  the input or settings. The server checks the original saved JSON and its
  hash, then the command with its model selection. Each must fit the 64 KiB
  PostgreSQL JSONB text limit. Invalid input stops the affected job, preserves
  the brief and releases its reservation without an automatic retry. An
  unreadable job is omitted from lists; its direct GET returns 409. Do not
  retry a historical job in its place.
- The server settles observed model usage even if the source expires or a
  newer study revision supersedes the result. A repeated result with the same
  lease and content cannot apply the charge twice. A successful worker reply
  still requires the referenced artifacts. Missing evidence fails the command
  and preserves the original reply for reconciliation.
- Each generation or manual render retry uses a new command. A rebuild gets
  its own render job; the rebuild count and that job's render attempt are
  separate. The server checks the job, command, attempt number and key at
  claim, renewal, event delivery and upload. A mismatch on a running job
  returns `lease_lost`. Refresh the job before deciding how to proceed.
- A lost reply can be recovered with the original request key. For active
  and retryable jobs, the server verifies the saved plan against the study
  and its selected notes. A later revision can supersede an earlier plan.
  Inconsistent content at the same revision requires investigation. If the
  original Capture is unavailable, restore it first. When a cancellation
  says it succeeded but the plan could not be verified, reload the study
  and check its state before taking further action.
- If a generation stays queued, check the last dispatch, claim and reservation
  together. A missing command link alone cannot authorize another paid call.
  Before a retry, the server checks the previous lease and its closed
  reservation. For expiry or repricing before claim, it checks the cancelled
  command and released funds. A busy historical row defers the affected
  admission so another study can proceed. Under a one-preview authorization,
  failure of the selected job leaves the project on hold.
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

## Approve a variant

1. Open a variant in the latest ready round and check the approved brief,
   preview and any screenshot or supporting files. The dialog keeps the
   study, round and variant revisions you opened. If any of them change or
   a rebuild starts, close the dialog and review the current selection.
   You can still copy unsaved feedback.
2. Approval records an immutable decision and creates one linked implementation
   task. For projects requiring owner approval of member submissions, the task
   stays in Backlog until the designated approver queues it. A missing reference
   also keeps a new task in Backlog. Resolving one condition leaves the other
   in force. A paused queue stays paused.
3. Use **Hub** to inspect the linked task. Reading it requires access to both
   the study and the task. Approval on its own authorizes neither a merge nor
   final acceptance. The implementation follows the project's usual verification
   and review policy and needs an independent acceptance report.

## Recover a missing preview

The worker checks the logical upload path, project and file metadata before
declaring an artifact. Both result lists use the paths in the manifest, including
for a custom output prefix. A mismatched upload receipt is an infrastructure
failure (`artifact_io_failed`). The static adapter labels `.md` and `.markdown`
assets as `text/plain` regardless of case. Unknown binary extensions keep
`application/octet-stream` and remain subject to the upload policy.

1. Recheck the artifact. For a current ready or approved variant, a manager
   can choose **Request rebuild**. Recovery requires the successful original
   render plan, matching manifest, current round and a compatible renderer.
   A generated preview without a reproducible render plan can resume from
   an exact restore of the original files. Creating a replacement study and
   choosing a different variant requires a separate human decision.
2. Only one render or rebuild can occupy a study. A competing variant receives
   409. Wait for the active render, then request the next variant. A recovery
   scan reports missing variants separately from the jobs it could admit.
3. If the renderer is unavailable, restore the compatible worker first and
   submit a new request. An earlier submission only returns its receipt. A
   failed rebuild retains its attempt count and history. The cap is three
   dispatches. Recovery preserves the existing study and decisions.
4. If the response is lost, retry with the same account, key, revision fields
   and body. A completed rebuild changes the variant; a failed rebuild may
   leave both revisions unchanged. Studio refreshes the artifact descriptors
   on either event.
5. A new request can reuse an earlier successful rebuild only while every
   published file and its current link still match the worker receipt.
   Missing links can be recovered from the complete publication. If a file
   expires during acknowledgement the server returns 409 and discards the
   new receipt. Refresh and retry after checking the source.
6. A rebuild can start without saved command references only before its
   first dispatch. Each later attempt checks the preceding render and
   command. If the renderer is unavailable, their identifiers stay intact.
   A broken link hides the unverifiable rebuild and blocks replay and retry.
   A failure preserves the variant, approval and other studies' previews.

### What happens to an existing implementation

- **Separate task inputs.** A design preview and the implementation's own
  Capture submissions can go missing independently. Rebuilding the preview
  preserves the renderer's receipt. If a required screenshot or trace is
  still absent, restore it before expecting the task to run. The server
  rechecks both sources after any new reservation, including after a failed
  rebuild or an expired render lease. An unclaimed command can wait without
  a reservation until all its inputs return.
- **Missing files.** Restore the original objects and metadata, including the
  source Capture where required. The server checks the files against the
  original publication, current links and recorded hashes. A Ready task can
  keep its queued command and verification pin while it waits. It releases
  its unused estimate. A finished builder releases its assignment for other
  work while the original run retains its agent and team history. The review
  still counts as active. Check `agent_released_at` and the system
  `run.agent_released` event when comparing the run with the team roster.
- **Identical recovery.** An active supervisor pass rechecks the original
  files. A complete rebuild can also replace storage IDs. A review remains
  valid only when the server can prove that its run saw the same selection,
  preview, screenshot and every asset. A file missing at approval has no
  verified link to resume; use a complete rebuild or a new human selection.
- **Changed content.** The server keeps past decisions and repairs the task's
  current references. It cancels an unclaimed merge and requires fresh
  verification and review. A superseded attempt is refunded as an artifact
  infrastructure failure. Check the existing infrastructure and attempt
  limits; restoration cannot grant extra attempts.
- **Merge already started.** Resolve the Git result before changing the
  preview, including after a lost lease. Once Git has merged the change,
  the recorded commit is retained. Recover the evidence and obtain a fresh
  observation for the current acceptance request before marking the task Done.
  A queued retry with an unknown or mismatched review fingerprint keeps the
  approval, releases the builder for other work and records
  `merge.evidence_unverified`. Check the original run and branch history.
  Never replace its recorded inputs with the contents of a newer preview.
- **Budget changes.** A completed render keeps its receipt. A failed rebuild
  can resume the previous implementation only if the original files still
  pass verification. A concurrent cancellation or budget update defers
  admission to a later supervisor pass. A project or daily limit can leave
  the task Ready with a budget wait. A task limit can leave it Blocked.
  Neither result spends an attempt. A merge conflict retains its failed
  run, affected paths and retry guidance even when the next attempt cannot
  be funded. The next admitted builder receives that guidance.

## Concurrent changes

The worker locks the command and job before the study. A writer that already
holds the study returns 409 when a conflicting command, job or project budget
lock is busy. This rolls back the edit, including any new receipt or reservation.
Refresh the study before trying again. A supervisor pass skips occupied studies
and can dispatch other jobs. After waiting for a study, the server reads its
current round again and rechecks the writer's project access, including manager
access for rebuilds. A newer round invalidates the old claim even if the study
revision stayed the same.

Each human write carries the original session or PAT through its last database
write. Loss of access, logout, expiration or rotation can invalidate the request
while it waits. A required source or selected file that expires during the write
also rolls back the operation. Recheck the study before retrying. A file already
missing when an approved variant is handed off leaves the implementation waiting
for rebuild. A recovery scan commits each admitted job separately and verifies
the caller's manager access again before returning the report.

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

`static_html_publishes_and_rebuilds_both_prefixes_across_restart` builds the
checkout's adapter offline. It runs that subprocess through a test worker in
process mode, sends real HTTP uploads and completions, rebuilds only the desktop
variant and reopens the artifacts from a new server instance. It requires Git
and a migrated PostgreSQL test database. Live renderer availability and browser
frame behavior require separate checks.

The P9-09 server scenario runs the supervisor, claims the job without an external
renderer, posts lease-bound preview uploads and verifies the saved variant IDs. It
then starts an Axum listener on loopback, fetches the descriptor, compares the
sanitized HTML and PNG bytes, and verifies both routes return 404 to another project.
The worker suite runs independently with a scripted OpenCode runtime and a local test
adapter. No paid generation or live worker configuration is part of these tests.

`npm run test:studio --prefix apps/desktop` needs Chrome, Rust and an isolated
`TEST_DATABASE_URL` with database creation rights. It starts the real HTTP
server and worker with a scripted model, recovers a lost creation response,
checks both saved preview rounds, opens Hub at 680 px and discards the reply
after a successful queue resume. The database assertions require an intervening
pause, exactly one resumption, no automatic task run and no selected variant.
The second scenario submits an annotated PNG through the Capture editor as a
member whose tasks require approval. It loses both creation responses after commit,
restores the draft and replays each action. It checks that the worker received one
copy of the note without image bytes or private IDs, and that the browser opens
the three saved variants. The browser fixture uses in-memory drafts and a fetch
transport; native IPC and file persistence have separate tests.
This does not certify the historical live study or a production renderer.

```sh
cargo test -j 2 -p atrium-server --test design_team_scope -- --test-threads=2
cargo test -j 2 -p atrium-renderer --test p4_02_sanitizer
cargo test -j 2 -p atrium-renderer --test p4_03_static_html
cargo test -j 2 -p atrium-server --test at_s02_worker_server_e2e -- static_html_publishes_and_rebuilds
cargo test -j 2 -p atrium-server -p atrium-worker --test p9_08_design_study_lifecycle --test p9_09_design_generation --test p9_10_design_studio_e2e --test p4_02_worker_fake_adapter --test p4_02_worker_render -- --test-threads=2
cargo test -j 2 --manifest-path apps/desktop/src-tauri/Cargo.toml --lib
npm test --prefix apps/desktop -- p6_04_studio --maxWorkers=2
```
