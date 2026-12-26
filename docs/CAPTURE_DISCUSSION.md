# Discussion before creating a Capture task

## User guide

1. Select the destination project. Capture a screenshot, remove private information from the
   **pixels**, annotate the relevant regions and write a summary. Text redaction cannot remove
   secrets from an image.
2. Desktop: choose **Upload and discuss with AI**. Extension: upload without selecting an existing
   task or immediate task creation, then choose **Discuss with AI** under **Last upload**. Opening
   the discussion fetches history; only sending a question or requesting a draft queues inference.
3. Ask a question in your preferred language. The configured model receives the screenshot,
   annotations, summary, recent conversation and permitted active project knowledge. Ask follow-up
   questions or select **Draft documentation**. Check sources independently, especially legal
   claims. The assistant has no browsing or research tools.
4. Review both fields, edit the documentation and acceptance criteria, then explicitly tick
   **Include the reviewed text and criteria in the task**. Editing or retrying clears approval. Choose
   **Create task**. The task gets the original evidence, reviewed fields and a source reference.
   Normal role, queue and human approval rules still apply. The private thread stays separate.
5. You can skip the discussion, close it or continue creating a task while AI is unavailable.
   Retry after an error, or reopen the same uploaded desktop draft / latest extension receipt
   to retrieve the server history. Unsubmitted edits and approval are local to the open panel.
   Editing a submitted capture creates a separate draft. The original conversation stays with the
   original capture. The extension shows the last upload for discussion only if its project is
   selected and it has no linked task.

## Access and operation

- The uploader alone may access their discussion while authorized in the project. Session writes
  require CSRF. PATs need `capture:read` for history, plus `capture:write` and `task:write` to send;
  use a new pairing token if the old token lacks read access. `knowledge:read` is optional and
  permits inclusion of active project knowledge; the extension pairing token omits it by default.
  Once a question uses this permission, reading or continuing that thread also requires it.
  The server checks the same read permissions when the user submits a reviewed draft, including
  retries that would otherwise return an earlier task creation response.
- Opt in on a trusted OpenCode worker by setting `ATRIUM_CAPTURE_CHAT_MODEL` to an explicitly
  selected `provider/model` vision model. Use a project-allowlisted worker without a team
  restriction and with `worker:claim`, `worker:execute`, `worker:result` plus ordinary registration
  and heartbeat scopes. The worker starts an isolated runtime in an empty temporary directory
  per turn. It requires OpenCode v2 to echo a deny-all session permissions rule. Before sending
  the prompt, the worker selects the model via `POST /api/session/{id}/model` and checks the
  session ID, deny-all permissions, provider, model ID and variant via `GET /api/session/{id}`.
  OpenCode 2.5.1 reports `#default` when the selected model has no variant. Any other
  unrequested variant stops the turn, as do missing permissions or a mismatched identity.
  The worker disables project configuration for these sessions. Use a dedicated approved
  runtime configuration without plugins that can disclose content. No checkout, tool access,
  automatic task creation or automatic repeat inference.
- HTTP: GET/POST `/api/v1/projects/{project}/captures/{capture}/conversation`. POST accepts
  `{request_id, question, draft}` with a fresh UUID per action (reuse on transport retry). One
  pending request at a time; at most 64 questions of 4,000 characters per capture. Context includes
  the current question, up to five earlier completed exchanges, four project excerpts,
  sixteen annotations and a verified PNG/JPEG/WebP up to
  2 MiB. Queued work times out after three minutes. The worker uses
  `/api/v1/worker/capture-chat/{claim,result}`. Project pause, deploy drain, closed working
  hours and a selection limited to one task or one Design preview prevent dispatch.
  The server checks the loop again after locking a command, before reading the image
  or reserving any budget. It rechecks the active uploader, project membership, required
  permissions and worker grant. The media must belong to this capture and project.
  Size and digest are checked on the actual bytes prepared for the worker. A stale
  worker build cannot receive the image.
- `POST /api/v1/captures/{capture}/task` accepts optional `approved_draft` with `turn_id`,
  `documentation` (10,000 characters) and `acceptance_criteria` (4,000). Combined task description
  limit: 16,000 characters. Shorten rejected content or remove secrets; the server does not silently
  shorten approved fields. Each intake round preserves the reviewed snapshot independently.
- The server reserves the configured project `ai_budget` agent input/output estimate and pricing
  at claim time. Capture, Design and task runs compete for the same project and UTC-day limits.
  Capture has no task cap. An exhausted limit prevents dispatch even with unknown pricing. A
  positive estimate may use the last available capacity exactly. This does not cap provider output.
- Each claim has one non-renewable queue lease (120 seconds by default). The worker counts
  `lease_ttl_ms` from the start of the claim request and reserves the final 15 seconds for
  cancellation, accounting and delivery. A short or delayed claim can expire before startup.
  History, capacity checks and recovery use the same effective deadline. Only the original
  worker with project access and that lease may settle. A discussion lease cannot upload
  project artifacts, extend its deadline, publish events or use the task result endpoint.
  Exact retries are safe. Changed results
  conflict. The shared `spend_ledger` records one `capture_chat_usage` entry per delivered turn,
  linked to `budget_reservations`. Known subtotals survive missing counters. Missing usage is
  marked incomplete; explicit zero stays known. The estimate never becomes a charge.
- To cancel via HTTP, POST to the conversation URL followed by `/{turn_id}/cancel`. This releases
  the hold and prevents publication. A running discussion occupies a worker slot and appears
  in heartbeats by command and lease ID. The server requests cancellation on the next heartbeat
  after a user cancellation or loss of the required project or worker permissions.
  The history marks the question as cancelled. Future prompts exclude it. Closing the panel
  leaves the turn running. Cancellation does
  not guarantee the provider stops billing. Recovery releases expired holds without retrying the
  prompt. If the author loses access or the worker loses execution permission, a worker
  that still has the original lease proof, current project grant and `worker:result` may
  report usage only. The same rule applies if the lease expires while the answer is being
  saved. Receipt replay remains possible after removal of the private transcript. A
  revoked or rotated credential cannot settle a pending request. If no result arrives,
  the server has no measured usage to record. A worker retries transient delivery once.

## Combined worker check

From the workspace root, supply an absolute path to the OpenCode 2.5.1 binary as `OPENCODE_BIN`.
On Windows, use `target/debug/atrium-worker.exe` for the worker path.

```sh
cargo build --locked -p atrium-worker --bin atrium-worker
node crates/atrium-worker/tests/capture-chat.mjs target/debug/atrium-worker "$OPENCODE_BIN"
node crates/atrium-worker/tests/capture-chat.mjs target/debug/atrium-worker "$OPENCODE_BIN" --cancel
```

Both checks passed with the Windows worker, a real OpenCode 2.5.1 process and local HTTP
fixtures. They check the PNG bytes sent to a synthetic provider, Czech text, absence of tools,
one inference request, and cleanup. The successful turn reports 26 input and 12 output tokens.
The second check holds the response open, requests cancellation through a heartbeat, and
requires usage reporting and no published answer. These checks use no customer images.

## Local verification before combining the worker changes

The regression tests first reproduced refusal of a priced turn after capacity was released,
loss of partial usage, and dispatch at an exhausted monetary limit with unknown pricing.
The final selected suites passed on Windows using isolated PostgreSQL 17.12, generated test
images and loopback fake OpenCode. No live model or production deployment was tested.

- 478 Rust tests: core budget (4), contracts (56), worker (217), server (200), Tauri (1).
  The server suites include 42 AT-S02 budget cases, 39 worker/server cases, 17 ready-wait
  incident cases and 6 Capture intake cases. PostgreSQL logs showed no database skip markers;
  the selected suites reported zero ignored tests. Counts exclude repeated runs.
- 115 desktop and 134 extension tests passed, including Capture → Design and chat approval.
  Desktop build/typecheck, extension build/typecheck, targeted Clippy with warnings denied
  (server, worker and contracts libraries plus `p5_07_intake`) and `git diff --check` passed.
- The lease tests assert the server's sliding renewal deadline. Concurrent queue fixtures
  provision matching agent slots; the lifecycle fixture finishes its merge before reclaiming
  the slot and uses the platform Git executable suffix. No production lease policy changed.
- Workspace `cargo fmt --all -- --check --config newline_style=Auto` reported existing
  formatting differences in nine untouched files. The changed workspace Rust files passed
  rustfmt separately. These checks cover selected suites, not a release qualification.
