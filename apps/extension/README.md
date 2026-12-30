# Atrium Capture

Manifest V3 side panel for Chromium (manifest minimum: Chrome 116). Capture and annotate
locally without pairing. Connect to Atrium to submit evidence and create or link tasks.

**Private testing only.** Before installing, read the [EN/CS privacy notice](PRIVACY.md)
and review [permissions](#permissions-and-privacy-review). The ZIP includes the same notice.
Chrome grants `tabCapture` and `debugger` at installation. The extension asks for your
consent each time you start recording or tracing. Distribution review is still pending.

**Review before sending or sharing.** Screenshots and recordings contain original pixels.
Annotations do not hide anything in the originals. Close sensitive content before capture.
Export first if you need a local copy. A successful upload saves a receipt and removes
the unchanged draft. The worker retries interrupted media cleanup on startup.

## Capture on a tab

1. Open a regular HTTP(S) page and click the **Atrium Capture** toolbar icon on that tab,
   even if the panel is already open from another tab. Browser pages and some protected
   sites block capture or script injection.
2. Choose the evidence:
   - **Screenshot current tab** immediately saves the visible viewport as PNG. Draw shapes,
     arrows, freehand strokes or pins in the extension iframe. Edit notes and the summary
     in the panel. If the editor fails to open, check the draft list before recapturing.
   - **Record tab** opens a confirmation showing the target origin. Select **Include a trace
     with video** before opening confirmation if needed. Verify the page and origin, then
      choose **Start recording** and allow `offscreen` if prompted. Video is silent.
      Video alone leaves the debugger detached. With tracing enabled, read the debugger
      disclosure before confirming; the trace choice resets for the next recording.
   - **Capture trace** → **Start trace** records diagnostics alone. Confirm the origin and
     debugger disclosure. Watch for the debugger banner whenever tracing.
3. If the target changes during setup, start confirmation again. Switching tabs during
   recording does not transfer capture to the new tab. Use **Stop** to save or **Cancel**
   to abandon. Closing the target, reloading, navigating away or closing the last panel
   cancels active capture. Once the recorder confirms that sharing has stopped,
   the last bytes can finish saving after the panel or tab closes. Choose **Cancel**
   to discard a pending recording. Wait for **Ready** before closing the browser.
4. Check the elapsed time and debugger indicator while capturing. After stopping, check
   that the debugger has detached. Review the **Filtered trace** on both standalone and
   video drafts. **Previous** and **Next** show eight saved entries at a time: network
   requests, console messages, then actions. Times are in milliseconds. Review every
   page before sharing: URLs, messages and targets can still disclose sensitive data.
   The filters recognize specific patterns and the trace may be truncated.

### Review a video draft

Play or pause, drag the timeline, step with **Previous frame** / **Next frame** or zoom
in to place a note. **Add marker at playhead** marks one instant. For **Add time range**,
enter whole milliseconds with `0 ≤ start < end ≤ duration`. Select a marker or range to
revisit it. Undo and redo cover adding and deleting annotations. Check note edits separately.
When the frame rate is unknown, the step buttons move 33 ms and the thumbnails
sample positions in time. Variable-rate video can show the same frame at nearby positions.

**Show local frames** decodes up to five thumbnails on this device. Choose one to seek.
This needs seekable media within the local 1080p limit. If playback is unavailable, you
can still edit annotations. Missing video bytes cannot be recovered from annotations.

### Local limits

| Evidence | Draft slots | Limits and storage |
|---|---:|---|
| Screenshot | 3 | 25 MiB per PNG. Up to 256 KiB inline; larger PNGs in IndexedDB, verified by SHA-256. |
| Video | 3 | Up to 120 s, 1920×1080 and 500 MiB. Requests up to 30 fps. WebM preferred, MP4 fallback. New recordings use IndexedDB. |
| Standalone trace | 5 | Up to 2,000 entries per section, 4,096 characters per string and 5 MiB per trace. Traces can be truncated. |

These are ceilings. Browser quotas, available memory, codecs and server limits can reduce
capacity. Trace data, metadata, small images, the queue and up to 10 receipts share
`chrome.storage.local`. Reopen the panel to retry unavailable screenshots. Export and
verify recoverable work before discarding drafts to free space. A recording in
progress reserves its ID and one video or standalone trace slot. A conflicting
import leaves the whole bundle unchanged. Finish or cancel before trying again.
If the browser runs out of storage while writing video, Capture stops the stream
and discards the incomplete recording. Previously saved drafts are kept. Free
space outside Atrium or record a shorter clip, then check the new preview.

The timer measures elapsed time from recorder start to the stop request. Automatic
stop is scheduled 100 ms before the two-minute limit to allow for timer delays.
Exceeding the limit discards the recording. Finalizing and checking the file can
take a few seconds. Before showing **Ready**, Capture checks the stored revision,
size, type and dimensions of a decoded frame. New local drafts keep the verified
video revision. Replacing the video blocks playback, complete ZIP export and
upload, even if the new file has the same size. JSON export marks it as omitted.
Deleting the draft leaves a different revision untouched. The local revision
stays out of uploads and exported bundles. On import, a different decoded size
or a known duration inconsistent with the draft blocks sending from the panel.

The timeline, notes and upload use the playable duration when the browser
reports it. For supported streaming WebM, Capture reads the last video frame's
timestamp. This marks the start of that frame. A difference of at least one
second from the recording timer prompts you to check the end of the video.
When no positive endpoint is available, the draft shows an **estimated** duration
based on recording time. Offline exports retain the timer and estimate label.
For streaming WebM, **Go to interval start** jumps to the longest interval
between frames if it lasts at least a second. A still page can also produce
these intervals. Review the picture before sharing. The local interval stays
in offline exports and is excluded from uploads.

The 3,600-frame budget at 30 fps limits the requested recording time. MediaRecorder
does not report the encoded frame count or actual average rate. New drafts, exports
and uploads omit `frame_count` and `fps`; existing numeric values on older drafts
are preserved so an unchanged retry keeps its original identity.

## Connect and send

In **Connection**, enter the trusted Atrium base URL and a dedicated, project-restricted
personal access token (PAT). Use HTTPS; HTTP is accepted only for `localhost`, `127.0.0.1`
or `[::1]`. Use the final URL without credentials, query or fragment. Redirects fail.

- Use a writable `atr_pat_…` with `project:read` for project discovery and `capture:write`
  for submission. Add `task:read` for task selection and `task:write` for task creation
  and linking. Screenshot discussion also needs `capture:read`. The recommended set in
  [`config.ts`](src/lib/config.ts) additionally lists `events:read` and `artifact:read`.
  Avoid broad grants. Read-only, unscoped, Ops, token-management and audit tokens are
  rejected by the profile checks. Project membership and role still apply.
- Choose **Connect** and inspect the host prompt. The panel saves the token locally before
  testing health, identity and projects. **Unverified** can mean the token is still saved.
  The API client uses Bearer authorization and omits cookies. Local storage is neither
  browser sync nor a credential vault. Use a private browser profile.
- Verify the account and project. A tester or viewer can send to the project and
  comment. Creating or linking a task requires a member, manager, owner or admin
  with the corresponding scopes. Archived projects only allow reading.
- The screenshot and the recording or trace have separate task selectors. Use
  **Refresh tasks** or explicitly **Search** by title or description (up to 200
  characters; leave out private details). If a saved destination is unavailable,
  restore access, select a different task or explicitly choose **No task**.
- To create a visual task, check **Create task from capture after upload** on
  the intended draft. Review the suggested title, description and acceptance
  criteria. Priority can range from −1,000,000 to 1,000,000. Leave the role blank
  for default routing or enter an available role key. Resolve any conflict between
  manual criteria and an approved AI draft before submitting.
- Choose **Send to Atrium**. Creation is a separate, one-time request after upload.
  New tasks start in Backlog. Upload retries only recover the capture. If creation
  is unconfirmed, check the project and the latest receipt. Repeat the same action
  with the original details and token. Keep the panel open to retain unsaved fields.

### Upload history

The panel shows successful uploads for the current connection and project. It keeps
the last ten receipts **across all connections** in this browser profile. These are
local records; check Atrium for current task state. Only the latest unambiguous receipt
offers task actions and comments. To link an unassigned upload, choose **Existing
task for this upload**, then **Attach to selected task**. The receipt preserves
the original round and the new task round. Once linked, further task actions are
locked. Older entries are read-only.

- Load the task or round discussion explicitly. Comments and replies are plain
  text (up to 4,000 characters). Each thread has its own draft. Cancelling a
  reply keeps the text. If a submission is unconfirmed, refresh the discussion
  before deciding whether to send again. Reloading the panel clears these drafts.
- **Show video frames** on an eligible video receipt requests a server preview on
  demand. Use `capture:read` and `artifact:read` for this. A sheet has four timestamped
  frames, read across each row. It can be unavailable even after a successful upload:
  the [optional server decoder](../../docs/runbooks/visual-decoder.md) accepts only a
  subset of short VP8 WebM clips (up to 10 seconds and 8 MiB). Access and retention
  also apply. The local thumbnails are separate and disappear with the draft.
- **Discuss with AI** on an eligible latest screenshot is optional. Sending a question
  or requesting documentation shares the screenshot and project context with the
  configured model. Review generated text and criteria before approving inclusion.

### Disconnect and remove local data

- Saving a different server origin releases the previous grant, even if subsequent
  verification fails. Changing only the base path keeps the grant. If another panel
  changes the pairing during the prompt, check the current connection and try again.
- **Disconnect** clears the saved token and profile and releases the current host grant.
  Drafts, queued work and receipts remain. Grant removal is best effort: check browser site access
  after switching or disconnecting and revoke retired PATs in Atrium.
- Removing the server grant in Chrome disconnects that pairing. The service worker
  checks the grant before each request, including background retries. Reconnect with a
  scoped token to approve access again. Requests already sent cannot be recalled.
- For one draft, use **Discard** or **Discard recording** and confirm. To erase all
  drafts, finish any active work, disconnect if other queues are hidden, and review
  all drafts. Choose **Settings → Clear local drafts → Confirm clear drafts** within
  four seconds. Finish or cancel recording first. Clearing closes the overlay and removes draft media,
  unavailable drafts and queued uploads across connections. It leaves the connection
  and receipts intact. To remove remaining extension data, remove the extension from
  the disposable profile. Delete exported files separately. Server copies remain.

### Offline and failed uploads

Progress reports phases: preparing, sending and checking Atrium's confirmation.
**Cancel upload** stops the current attempt and keeps the draft on hold. Atrium may
already have committed it. Use **Retry upload** on the unchanged draft to recover
the original receipt with the same key. A cancelled item requires this explicit retry;
automatic and bulk retries skip it. Removing the queue entry loses that replay key.

Sending authorizes later automatic retries, including with the panel closed. The queue
holds up to 20 items. Retries and receipts match the server origin **and base path**,
account and selected project. Switch back to that connection to manage its queue.
Unqueued drafts are profile-local; disconnecting exposes **all** local drafts for review
and export. Do not share a profile across users.

| Situation | Action |
|---|---|
| Network failure, 429, 502–504 or a retryable response | Leave the draft intact. Backoff starts at 2 s and doubles to 60 s; server delays can extend it to 15 min. Worker timers and alarms are best effort. |
| Failed upload | Check authorization and project/task access, file type and size. After fixing the cause, **Settings → Retry queued uploads** retries eligible items, including failures, immediately. |
| Paused upload | Edited drafts, missing files, unverifiable requests and requests aged 23 hours or more need review. Check Atrium for an existing capture before resending. Unchanged retries reuse the original idempotency key. |
| Stop retrying | **Remove from queue** → **Confirm removal · keep draft**. This cannot recall a request already sent. Use **Discard** separately to delete a draft. |

## Offline review files

Both downloads in **Settings** cover the visible local drafts, including any queued ones.
Check the entire selection. Neither format includes the saved connection configuration
or queue. Treat both as sensitive, unencrypted files.

- **Download review ZIP** is for human review. It includes original PNG and video files
  under `media/`, `annotations.json`, `review.md`, `AI-PROMPT.md` and, where applicable,
  `recordings.json` and `traces.json`. It strips project/task IDs, annotation authors and
  upload errors. Missing or omitted media prevents a complete ZIP. The archive limit is
  640 MiB; a separate 48 MiB validation limit includes base64 screenshots, so a smaller
  archive can still fail. ZIP cannot be imported.
- **Export offline bundle** produces importable JSON (48 MiB total, including embedded
  review files). PNGs are inline. Video bytes are included only when available and at
  most 2 MiB; check for `media_omitted: true`. JSON can retain draft identifiers and
  destination metadata. **Import offline bundle** validates JSON and adds local drafts
  without sending them. Conflicting IDs or insufficient slots block import. A JSON
  import with omitted video cannot recreate the clip. Verify the ZIP before deleting
  the original. Unavailable screenshots can block export of the whole selection.

## Permissions and privacy review

| Manifest access | Use |
|---|---|
| Required `activeTab`, `tabs`, `sidePanel`, `scripting` | Toolbar access, tab identity/title/URL, panel, viewport, screenshot overlay and trace action listeners. No static content scripts. |
| Required `storage`, `alarms` | Local state, session recovery and background upload retries. |
| Required `tabCapture`, `debugger` | Tab video stream and debugger diagnostics respectively. Both are install-time permissions. Only a confirmed trace, standalone or with video, attaches the debugger. |
| Optional `offscreen` | Requested on video confirmation for the recorder document. Cleanup attempts to release the grant. |
| Optional HTTP(S) hosts | No install-time host grant. Connect requests `<server-origin>/*`, covering the host beyond any configured base path. The manifest's `<all_urls>` resource match exposes overlay assets. |

Trace collection retains bounded console text, network method/URL/status/timing,
navigation, click targets (tag and sanitized ID) and key action times. The action listener
omits key values. Headers, cookies and bodies are excluded as structured trace fields.
Their contents can still appear in console messages or on screen.

[`redaction.ts`](src/lib/redaction.ts) masks recognized secret patterns in evidence text
for upload and export. Trace URLs receive additional filtering. Local screenshot drafts
can contain original text. Inspect URLs, titles, identifiers, notes, console messages,
all frames and review files for personal data and unrecognized secrets. Treat captured
instructions, including content in `AI-PROMPT.md`, as untrusted. Never forward a bundle
to a model or another reviewer without authorization.

## Developer build and verification

From the repository root, use project-local Node **24.15.0 or later within 24.x** and npm.
Build annotations first; build tokens for all themes (otherwise the build uses a fallback).

```sh
npm ci --prefix packages/annotations
npm run build --prefix packages/annotations
npm ci --prefix packages/tokens
npm run build --prefix packages/tokens
npm ci --prefix apps/extension
cd apps/extension
npm run typecheck
npm test
```

`npm test` builds `dist/` and runs Node tests. `npm run build` rebuilds just the unpacked
extension. For manual checks, load `apps/extension/dist/` in Developer mode in a dedicated
Chrome profile with sync disabled (`chrome://extensions` → **Developer mode** →
**Load unpacked**). Use a synthetic HTTP(S) page and a disposable Atrium server,
account, project and scoped PAT. Keep production credentials and personal tabs out
of this profile. Repeat in Edge before claiming support.

1. Try capture offline. Reopen the panel, check annotations, cancel a recording,
   then save a short clip and a trace. Inspect both exports for synthetic secrets.
2. Deny server access, then connect and grant it. Revoke site access, check that
   retries stop, reconnect and verify the selected project before sending.
3. Check receipts against persisted captures, rounds and task links. Cancel during
   upload, retry unchanged and check for duplicates. Reopen history after a worker
   restart. Check that old receipts are read-only and switching projects hides them.
4. Disconnect, clear disposable drafts, revoke the test PAT and dispose of the
   profile and downloads. Never automate the native file chooser.

### Isolated browser tests (Linux, from `apps/extension`)

Use an approved test environment with `Xvfb`, `xdotool` and `python3` on `PATH`, Chromium runtime
libraries and the full Chromium build matching the pinned Playwright version. If needed,
provision the browser in a project-local cache in the same shell:

```sh
export PLAYWRIGHT_BROWSERS_PATH="$PWD/.tools/playwright"
./node_modules/.bin/playwright install chromium
npm run test:browser -- --offline
```

The harness launches headed Chromium with a temporary profile, private X server and
loopback sample page. `--offline` covers screenshot editing, recording/playback, trace
scrubbing and downloads without an Atrium server or database.

For full intake and persistence checks, also provide Rust/Cargo and a **disposable
PostgreSQL 17** environment. Supply `TEST_DATABASE_URL` through the test environment
with rights to create and drop test databases. Run `npm run test:browser`. The harness
builds the `p5_03_extension` Rust fixture, starts its own loopback API and creates test
credentials. Never supply a production database, personal token or regular browser profile.
Run first with `ATRIUM_VISUAL_WEBM_CONTACT_SHEETS` unset. Only after the
[decoder probes](../../docs/runbooks/visual-decoder.md#verification-before-enabling)
pass on that isolated Linux host, repeat with
`ATRIUM_VISUAL_WEBM_CONTACT_SHEETS=1 npm run test:browser` to check the four-frame path.

**Evidence (2026-12-30):** Headed Chromium with PostgreSQL 17 exercised the toolbar,
screenshot, video, paged trace review, both exports, permission revocation and retry.
After a committed upload lost its response, the test stopped and restarted the MV3
worker. The unchanged draft and queue survived. No background POST ran. Manual replay
returned the original capture and round. The full scenario checks five member
receipts, one tester receipt, one Backlog task with edited fields, a lost attach
reply, plain-text threaded comments and two server-side denials. Both decoder modes
passed, including a four-frame preview on request when enabled. Chrome/Edge
release checks and distribution approval remain open.

### Recording limits and recovery

Run these checks individually from the repository root with the headed Chromium
prerequisites above. Each uses a fresh profile, a private display and a synthetic
tab. No server account is required.

```sh
node apps/extension/tests/limits/quota/recording.mjs
node apps/extension/tests/limits/duration/recording.mjs
node apps/extension/tests/limits/motion/recording.mjs
node apps/extension/tests/limits/integrity/recording.mjs
node apps/extension/tests/limits/panels/recording.mjs
node apps/extension/tests/limits/restart/recording.mjs
```

The quota check lowers the extension origin's limit during the second recording
and observes a real IndexedDB `QuotaExceededError`. It checks the EN/CS message,
cleanup and recovery, including the first draft's bytes, revision and playback
after reload. The duration check records for two real minutes without clicking
Stop. It verifies increasing byte counts, the automatic stop, released stream
and permissions, a measured duration close to and at most 120,000 ms, the absence
of estimated video statistics and playback near the end after reload. The WebM's
last frame can precede the recording timer. The motion check adds a changing
canvas for two minutes and compares playback and the saved timeline against
decoded frames. It requires FFmpeg and ffprobe. If a gap of at least one
second occurs, verify the displayed interval and jump to its first frame.
The last three checks cover changed media, stale controls in a second panel,
service worker restart and cleanup after the final panel closes.

### Large video limits

Run these checks sequentially from the repository root after building the shared
packages and installing the extension dependencies. The last two require FFmpeg
with libvpx and ffprobe. Use a disposable environment with at least 2 GiB free
for media, in addition to the build cache. `RUNNER_TEMP` or `TMPDIR` selects
the scratch volume for the isolated browser profile.

```sh
node apps/extension/tests/limits/large-video.mjs
node apps/extension/tests/limits/chromium/storage.mjs
# Requires the disposable PostgreSQL 17 TEST_DATABASE_URL described above.
cargo test --locked -p atrium-server --test p5_04_large_video -- --ignored --nocapture
```

1. Generated blocks with a WebM signature check 125 sequential 4 MiB SHA-256
   reads, every ZIP entry and CRC, and early rejection above the 500 MiB video
   and 640 MiB archive limits.
2. Headless Chromium stores an actual 500 MiB VP8 WebM in the extension's
   IndexedDB without `unlimitedStorage`. After deleting the input and reopening
   the profile, check the revision, metadata, digest, playback and pixels at
   two positions. Discard through the side panel and verify another restart.
3. The extension API sends a 500 MiB WebM over loopback HTTP to Axum. Check
   the receipt, original bytes and decoded frames, one persisted capture, round
   and artifact, and cleanup. Check peak RSS growth under 128 MiB and a longest
   delay under two seconds on the single-thread server's 20 ms timer. An extra
   byte is rejected locally, and a separate oversized multipart request returns HTTP 413.

Both VP8 tests use ten synthetic frames and an EBML Void element to reach
524,288,000 bytes. They exercise storage and transfer at the byte limit.
These checks do not establish sustained high-bitrate recording performance,
peak memory on every machine or compatibility with managed browser policies.

### Package and release gate

Run `npm run package` from `apps/extension`. It rebuilds and checks the manifest, asset
allowlist, references and source maps, then writes `.tools/atrium-capture-<version>.zip`
with the extension assets and license notices. This is an unsigned distribution candidate.

**Require human approval before distribution.** Inspect the ZIP, version, licenses, CSP,
host patterns, permission warnings and privacy disclosures. Test the packaged contents in
each supported browser: deny and grant permissions, change targets, verify debugger and
recorder cleanup, inspect exports for leaks, retry a failed upload and verify disconnect.
Confirm the intended server, model handling and retention policy with the operator.
The isolated Chromium suite cannot establish browser-store approval or compatibility
with every managed browser, codec or deployment.
