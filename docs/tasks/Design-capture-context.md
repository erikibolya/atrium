# Capture → Design Studio: selected screenshot text

Decision: give Designer the written brief, selected screenshot notes and study
comments. Capture keeps the original media. The server verifies the bytes locally
and sends no image, video or trace content to the model.

## What changed

At `10494eb` the shell put identifiers into the brief. The generation query selected
up to 16 recent captures and 8 image artifacts in the project. Regression tests
reproduced unrelated notes in a text-only job and a screenshot added solely because
someone uploaded it before creating the study. A long brief also exposed the worker's
4,000-character diagnostics limit truncating the prompt before the first note.

- **Create design study** in Capture explains the transfer before the click. For a
  screenshot, the desktop posts title, brief (summary and page title) and one
  `source_capture: { capture_id, round_id }` to `POST /api/v1/projects/{id}/design/studies`.
  The original visual round is distinct from a design iteration. Neither the screenshot
  URL nor a second copy of annotation notes goes into the desktop brief. Video remains
  a text brief. Start directly in Studio to omit the source entirely.
- Migration `0083_design_capture_source.sql` keeps the optional pair on the study and
  enforces the project/capture/original-round relation. No backfill or parsing of
  free-form IDs. A new taskless study without the pair uses only its brief and own
  comments. A human upload can be an intake or a revision.
- A task created from Capture keeps its original selection. The link, link event
  and creation audit must agree on project, author, capture, intake copy and task.
  The audit must also identify this study. If one record is lost, restore it.
  A later screenshot on the task cannot replace it. Older tasks without any
  record of a creation link can use up to 16 directly uploaded screenshots.
  Select those uploads by creation time and ID before checking availability.
- Migration `0097_visual_round_sources.sql` saves the precise source round and
  an ordered worker proof manifest. Historical links without a stored selection
  can establish only the original upload. A chosen proof requires the original
  and all proof files. Only the chosen screenshot proof contributes notes and
  image references. References identify the files on the server. They do not
  grant download access or count as a review decision.
- A task created from a video or trace still requires its original files.
  Its study uses the supplied description or, when omitted, the title. Approved
  documentation can follow the description. Keep the private turn ID, source
  URL and automatic task description out of the generation prompt.
- Creation, new generation and human retry require existing DesignWrite authorization
  and CSRF for cookie mutations. For linked input the server separately checks
  CaptureRead and ArtifactRead (`capture:read` and `artifact:read` for PATs).
  An upload that originally belonged to a task also requires TaskRead and
  access to that team, even when the new study has no task. Check the original
  round under lock. A later attachment cannot change this grant. These checks
  also apply to replay, render, isolated resume and approval. Design routes
  and Designer commands require a project-wide credential.
- Capture can create a `design_study` with a supporting Backlog task. It
  requires both intake and Design permissions. Do not pass `queue: true`.
  The task preserves the source link and any pending approval. Start work in
  Studio. The ordinary task composer, goal intake and MCP cannot create
  this kind of task. New parent and dependency links are forbidden in both
  directions. Removing an old link remains possible.
- The server checks every pin, the media and any trace before deduplicating
  notes in pin order. Study comments follow the notes. When replaying a plan,
  use the event sequence of the first generation request as the cutoff, even
  when a later comment has the same timestamp. The command accepts up to 64
  entries. The brief, selected notes and separators (`- ` and newline per
  note) must fit 21,000 Unicode characters within the 24,000-character prompt.
  A larger selection rejects the whole request. Consider up to 32 comments in
  creation order, skipping duplicates and stopping at the first new comment
  that does not fit. Retain the full discussion in Studio.
- Human retry, dispatch and worker claim recheck the selected files, annotation
  text and references against the saved plan. A changed selection or expired
  asset blocks delivery. Restore the exact input or start a new study. Manual
  rendering and preview recovery also require the original files. Authorized
  clients can still resolve the original through
  `GET /api/v1/captures/{capture_id}` and `GET /api/v1/artifacts/{artifact_id}`.
  The generic worker attachment route remains restricted to intake attachments.

## Verification

- `p9_10_design_studio_e2e`: HTTP/PG with synthetic PNGs, unrelated same-project
  capture, foreign project, mismatched round, CSRF, PAT scopes, selected and legacy
  task generation, authorized retry and expiration between dispatch and claim.
- `p9_09_design_generation::{capture_source,isolated_generation}`: direct HTTP
  and PostgreSQL checks for missing or changed notes, a missing audit or link,
  late comments, reservation rollback, lease expiry and recovery of a cancelled
  task's three notes. Worker suite: scripted OpenCode receives the note after
  a long brief and no inline PNG.
- `p5_06_worker_proof`: submit a revision and a worker proof. Verify the exact
  notes and references saved in the plan. Remove each file in turn, confirm
  that generation is refused and retry after restoring both files.
- `visual_intake_writes`, `design_team_scope` and `team_pat`: remove each
  source grant, retry a committed request, try the queue and dependency
  routes and simulate a pre-upgrade lease. Check the study and its pending
  approval, command status, reservations and the next eligible claim.
- `p5_05_capture_ui`, `p6_05_runtime_wiring`, `p6_04_studio_api`: draw a rectangle,
  add a note, upload, create and open a study; verify accessible disclosure, typed
  source and the independent title/brief-only request.
