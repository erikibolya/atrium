# Capture → Design Studio: selected screenshot text

Decision: use the description and annotation notes only. The original PNG stays in
Capture. No image download, provider change, new worker endpoint or model activation.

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
  comments. A legacy task study can use up to 16 screenshots explicitly associated
  with that task, including matching visual task links.
- Creation, new generation and human retry require existing DesignWrite authorization
  and CSRF for cookie mutations. For linked input the server separately checks
  CaptureRead and ArtifactRead (`capture:read` and `artifact:read` for PATs).
  Legacy task sources also require TaskRead and a matching team. Team-restricted
  tokens cannot use a standalone source. Team-restricted workers can only claim
  design generation for tasks in their team allowlist. Standalone studies require
  a project worker without team restrictions. Recovery cannot initiate new source reads.
- The server checks screenshot type, project, round, media link and retention. It
  sanitizes and deduplicates selected text in annotation order. A reference to the
  media artifact remains in job metadata. No other project images are enumerated.
  The existing payload caps apply. Brief plus capture text has a 21,000-character
  budget within the 24,000-character prompt. Diagnostics keep their original cap.
- Human retry and worker claim compare the job's source metadata with current links
  without loading notes again. A stale selection, expired asset or legacy implicit
  context fails closed. Start a fresh generation for a changed task or a new text
  study for an unavailable screenshot. Already delivered commands and historical
  briefs are unchanged. Authorized clients can still resolve the original through
  `GET /api/v1/captures/{capture_id}` and `GET /api/v1/artifacts/{artifact_id}`.
  The generic worker attachment route remains restricted to intake attachments.

## Verification

- `p9_10_design_studio_e2e`: HTTP/PG with synthetic PNGs, unrelated same-project
  capture, foreign project, mismatched round, CSRF, PAT scopes, selected and legacy
  task generation, authorized retry and expiration between dispatch and claim.
- `p9_09_design_generation` (server): unlinked project artifact excluded from persisted
  job, dispatched command and lease; migration rerun. Worker suite: fake OpenCode
  receives the note after a long brief and no inline PNG.
- `p5_05_capture_ui`, `p6_05_runtime_wiring`, `p6_04_studio_api`: draw a rectangle,
  add a note, upload, create and open a study; verify accessible disclosure, typed
  source and the independent title/brief-only request.

Generated schema files are intentionally outside this change.
