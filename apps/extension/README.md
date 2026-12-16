# Atrium Capture — MV3 extension

Atrium Capture is the MV3 Chrome/Edge extension for visual intake and proof (P5-03 port of the
P0-07 skeleton, successor to Redline). It is vanilla TypeScript/HTML/CSS bundled by esbuild with
**no framework runtime**; annotation schema, geometry, validation and render plan are shared with
desktop capture through `@atrium/annotations` (docs/CONTRACTS.md §8), and all styling consumes
semantic `--atrium-*` tokens from `@atrium/tokens`.

Status: **P5-03 extension port + P5-04 recording/video/trace** — scoped PAT connect flow with
origin-only host permission, profile/project-role selection, screenshot capture, isolated iframe
overlay annotation (rectangle/ellipse/arrow/freehand/pin, notes plain text in side panel,
select/move/delete, undo/redo/clear, zoom/pan), local drafts/capture list, offline-first upload
queue with retry/backoff and idempotency keys, deterministic redaction before upload/export,
task intake (select task, create task from capture, attach), offline bundle export/import, EN/CS
catalogs, theme settings and the P5-02 visual API client. **P5-04** adds explicit-click tab
recording (`tabCapture` + offscreen document + MediaRecorder WebM/MP4 with bounded
duration/size/frame/resolution/fps caps), optional scrubbed debugger/action trace capture, a
video marker/time-range timeline in the side panel, local recording/trace draft storage with an
IndexedDB media store, and video/trace upload through the same P5-02 multipart client/queue.

## Commands

Project-local Node 24 is required (`docs/TOOLCHAIN.md`); never use host Node 20.

```bash
export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH"

# 1. Build the shared schema package first (extension bundles its dist/).
npm install --prefix packages/annotations
npm run build --prefix packages/annotations

# 2. Install extension dev dependencies (exact pins, lockfile committed).
npm install --prefix apps/extension

# 3. Typecheck, build and test.
npm run typecheck --prefix apps/extension
npm run build --prefix apps/extension       # writes apps/extension/dist/ (gitignored)
npm test --prefix apps/extension            # build + 125 Node unit/component/manifest tests
npm run test:unit --prefix apps/extension   # tests only (requires dist from a prior build)
npm run icons --prefix apps/extension       # regenerate icons/{16,32,48,128}.png (optional)
```

`apps/extension` has a `file:` dependency on `../../packages/annotations` so the per-folder
`npm ci --prefix apps/extension` CI job keeps working without root workspace changes. No runtime
npm dependencies were added and no new dev dependencies were needed (component tests use a
committed lightweight DOM harness in `tests/fake-dom.ts`; Playwright is not installed in this
environment, see Limitations).

## Load unpacked (Chrome or Edge)

1. Run the build (above). The loadable folder is `apps/extension/dist/`.
2. Open `chrome://extensions` (Chrome) or `edge://extensions` (Edge).
3. Enable **Developer mode**.
4. Click **Load unpacked** and select `apps/extension/dist/`.
5. Pin **Atrium Capture** to the toolbar. The extension requests no host permissions at install
   time; host access is requested only for the Atrium server origin when you click **Connect**.
6. Open an `http(s)` page, click the **Atrium Capture** toolbar icon — the side panel opens (no
   popup).
7. In **Connection**, enter the Atrium server URL and a scoped PAT
   (`atr_pat_…` with `capture:write`, recommended least scopes: `project:read`, `task:read`,
   `task:write`, `events:read`, `artifact:read`, `capture:write`; never admin scopes, never
   read-only), then **Connect**. The extension requests host permission for that origin only and
   tests `GET /health/live`, `GET /api/v1/auth/me` and `GET /api/v1/projects?limit=50`.
8. Choose a project (role shown; bounded allowlist) and optionally a task in **Destination**.
9. Click **Screenshot current tab**. The visible tab is captured, a local draft is saved, the
   overlay host is injected and a full-viewport extension-origin iframe opens over the frozen
   page. Draw with the left rail (rectangle/ellipse/arrow/freehand/pin, 8 annotation colors from
   theme tokens, undo/redo/delete/clear, zoom/pan with buttons, wheel, Space+drag or `+`/`-`/`0`,
   shortcuts V/R/E/A/P/N, Ctrl+Z, Ctrl+Shift+Z, Delete, Shift+Delete clear, Esc). Notes are
   **never** drawn on the page: edit them per annotation, plus the capture summary, in the side
   panel (plain text, never HTML).
10. Close/reopen the side panel or click **Edit on page** to continue a draft. Local drafts are
    listed with status badges; **Discard** and **Clear local drafts** require a second
    confirmation click.
11. **Send to Atrium** uploads using the P5-02 API. If the server is unreachable / 429 / 503 the
    draft stays local and enters the offline queue with exponential backoff; retry from
    **Retry queued uploads**, on reconnect/reopen, or automatically on background boot/visibility.
    Check **Create task from capture after upload** to create a `visual_task` from the uploaded
    capture (or create/attach a task from the **Last upload** receipt card).
12. **Settings** contains language (EN/CS), built-in theme (Dark/Light/Brand/High Contrast),
    offline bundle export/import and queue status/retry.

## Architecture

```text
apps/extension/
  manifest.json               source MV3 manifest (static, auditable; build stamps version)
  icons/{16,32,48,128}.png    generated Atrium placeholder icons
  src/
    background.ts             service worker: sidePanel behavior, message routing, queue timer,
                              recording/trace chrome bridges, tab/panel cleanup listeners
    background/recording.ts   RecordingManager: explicit consent gate, optional permission request,
                              tabCapture/offscreen/debugger lifecycle, session recovery, draft finalize
    background/recording-trace.ts TraceDocument v1 types, scrubber/caps and debugger/action collector
    offscreen/recorder-core.ts bounded MediaRecorder pipeline (caps/warnings/chunking)
    offscreen/offscreen.ts/html offscreen document bridge (tab stream + chunked base64 messages)
    content/overlay-host.ts   injected IIFE: mounts one shadow-root iframe, routes open/close
    content/action-trace.ts   minimal isolated IIFE: click/key timestamps only, never keystroke text
    overlay/
      overlay.html/.css/.ts   extension-origin canvas editor: screenshot + normalized annotations
      timeline.ts             pure video timecode/zoom/pan/marker/range layout helpers
    sidepanel/
      sidepanel.html/.css/.ts control deck: connection, destination/tasks, capture, recording/trace,
                              timeline/drafts, notes, receipts/task intake, settings, export/import
      record-model.ts         pure recording state/badge/meta/timeline view-model helpers
    theme-init.ts             classic script: applies cached Atrium theme before paint
    tokens-fallback.css       committed Dark/Light token subset used only if tokens dist absent
    lib/
      messages.ts             typed message names/envelopes
      storage.ts              promise StorageAreaLike abstraction + in-memory test fake
      config.ts               server URL + PAT profile validation, local config cache, permissions
      api.ts                  Atrium HTTP client (P5-02 endpoints, typed errors, Bearer only)
      drafts.ts               offline draft store shape + chrome.storage.local adapter
      recording-drafts.ts     video/trace drafts, validation/redaction, injectable storage + media store
      annotation-bridge.ts    pure draft/annotation operations + redacted upload metadata
      redaction.ts            deterministic secret redaction (mirrors core P1-08 rules)
      offline.ts              upload queue/backoff, receipts, offline bundle export/import
      overlay-transform.ts    pure zoom/pan layout math for the overlay
      sidepanel-model.ts      pure side panel view-model/badge/error helpers (tested)
      i18n.ts                 EN/CS catalogs, error-code localization, language cache
      png.ts                  PNG data URL dimension/size parsing + Blob conversion
      router.ts               testable message router (Chrome APIs injected)
  scripts/
    build.mjs                 esbuild bundles, static copy, tokens, manifest/CSP validation
    test.mjs                  Node 24 test runner
    generate-icons.mjs        dependency-free PNG icon writer
  tests/                      Node built-in test runner tests (84)
  dist/                       build output (gitignored): load this folder unpacked
```

Message flow (D-04 iframe isolation):

```text
toolbar click -> sidePanel opens (chrome.sidePanel.setPanelBehavior openPanelOnActionClick)
sidepanel --atrium.capture.screenshot--> background
  captureVisibleTab -> parse PNG dims -> readViewport via scripting -> draft saved
  -> executeScript overlay-host.js -> tabs.sendMessage atrium.overlay.host.open
overlay iframe (#draft=<uuid>) --atrium.draft.get--> background (reads chrome.storage.local)
overlay --atrium.draft.setAnnotations--> background validates via @atrium/annotations, saves
sidepanel --atrium.draft.updateNote / draft.setSummary--> background validates, saves
sidepanel/overlay listen to chrome.storage.onChanged(atrium.drafts.v1) and re-render
overlay --atrium.overlay.close--> background -> tabs.sendMessage host.close -> iframe removed
sidepanel --atrium.api.* / atrium.draft.*--> background only (PAT never in messages from UI;
  after save it stays in chrome.storage.local and is read by the background client)
```

### Manifest permissions and privacy

Exact permissions allowlist (asserted by `scripts/build.mjs` and `tests/manifest.test.ts`):

Required `permissions`: `activeTab`, `tabs`, `storage`, `sidePanel`, `scripting`, `debugger`.
`optional_permissions`: `tabCapture`, `offscreen`.

- `activeTab` — grants temporary access to the tab after the explicit toolbar click.
- `tabs` — needed to read bounded active-tab URL/title/window id for capture context and
  `captureVisibleTab(windowId)`. No history/tab-content sweep is done.
- `storage` — `chrome.storage.local` only (no `sync`): config/PAT, draft/recording status,
  queue, receipts. Recording media bytes live in IndexedDB (`atrium-capture-media`), not storage.
- `sidePanel` — toolbar action opens the side panel (no popup).
- `scripting` — `executeScript` after explicit capture/reopen click to read viewport and mount the
  overlay-host content script; after explicit trace start it injects the tiny action-trace IIFE.
  Page world never receives the canvas/token.
- `debugger` — declared required because **Chromium forbids `debugger` in
  `optional_permissions`** (verified against the Chrome permissions docs). It is never attached on
  install or browsing: the user must click **Capture trace** or tick the explicit trace consent
  checkbox and click **Record tab**; the side panel shows a visible debugger banner, trace contents
  are scrubbed before persistence/export/upload, and the debugger is detached on stop/cancel/tab
  close/navigation/panel close.
- `tabCapture` + `offscreen` (optional) — requested only from the explicit **Record tab** click
  via `chrome.permissions.request`; removed after stop/cancel/finalize. The offscreen document only
  exists while a recording session is active and has no config/token/storage access.

`optional_host_permissions` are `http://*/*` and `https://*/*` in the manifest, but only the
configured server origin pattern (`<origin>/*`) is requested at **Connect** time and removed on
**Disconnect**. No install-time `host_permissions`, no `<all_urls>` host permission, no
`content_scripts` declared, no remote code, no inline scripts/handlers, no `eval`/`new Function`.
CSP: `script-src 'self'; object-src 'self'; base-uri 'none'; frame-src 'self'` (also applies to
`offscreen.html`). `web_accessible_resources` exposes only the overlay page/bundle/theme/tokens to
the page so the extension-origin overlay iframe can mount after the explicit click; offscreen.html
is not web-accessible.

**Privacy review decision + store-listing copy (P5-04):** tab recording and trace capture are
opt-in, per-click features with visible indicators; there is no passive/background capture, no
microphone/webcam/audio capture (`audio: false`), no page DOM/text scraping, no keystroke capture
(key actions carry no key/target/text), and no network transmission except explicit Send to Atrium
over the configured server origin. Trace data drops headers/cookies/bodies and sensitive query
parameters before leaving the page context. Local drafts are redacted and can be discarded/cleared.
Store listing summary: *"Atrium Capture screenshots, annotates, records and sends visual evidence
(screenshots, short tab recordings and redacted debugger traces) to your own Atrium server only
when you click Capture, Record or Capture trace. Recording uses the active tab only while you are
recording; trace capture attaches the Chrome debugger with a visible banner and detaches
immediately when stopped. No data is collected in the background."*

### Security properties

- **Iframe isolation** (spike D-04): only the overlay-host content script runs in the page; the
  canvas, screenshot data URL and all extension DOM live in extension-origin documents. The host
  uses a shadow root and locks page scroll while mounted; the overlay bundle has no storage or
  config access (asserted by `tests/security.test.ts`).
- **Scoped non-admin PAT**: only `atr_pat_…` is accepted (pattern). After `/api/v1/auth/me` the
  background enforces `principal.kind == "pat"`, not read-only, no admin scopes (`ops:admin`,
  `ops:read`, `token:manage`, `audit:read`, `ops:*`, `token:*`, `audit:*`) and `capture:write`.
  Non-compliant saved tokens are cleared and never marked connected. Stored only in
  `chrome.storage.local["atrium.config.v1"]` (never `sync`), never re-rendered into the password
  input, never in logs/console/URLs/query/errors/exports/bundles, sent only as
  `Authorization: Bearer` with `credentials: "omit"` from the background service worker.
- **Redaction before upload/export/import**: deterministic redactor (`lib/redaction.ts`) mirrors
  P1-08 core patterns and marker `[REDACTED]` (PEM keys, `atr_pat_`/`atr_agt_` + provider prefixes,
  JWTs, Bearer/Basic, Authorization/Cookie/Set-Cookie/X-Api-Key headers, URL userinfo, sensitive
  query params, `password=`/`token:`/`secret=` assignments, JSON-like fields, known secrets).
  Applied to draft text/URL/title/summary/annotation notes before building upload metadata, to
  task descriptions, to errors stored/returned, and to offline exports/imports.
- **Notes/XSS**: all user/captured content is rendered with `textContent`/textarea `value`; no
  `innerHTML`/`outerHTML`/`insertAdjacentHTML` exists in `src/`; notes live only in the side
  panel, never on the overlay canvas. Component test feeds `<img onerror=…>` + a token as a note
  and asserts it is persisted as plain text and no IMG element is created.
- **CSP/no framework**: static HTML pages, bundled esbuild output, no remote code, no React/Vue
  runtime in injected pages; manifest/build validator enforces CSP and file references.
- **Explicit recording/trace consent**: side panel `Record tab` / `Capture trace` buttons are the
  only start paths; `RecordingManager.startRecording/startTrace` additionally require
  `userInitiated: true` (rejecting programmatic starts with `consent_required`). Recording state
  is persisted in `atrium.recording.state.v1` and the active session in
  `atrium.recording.session.v1` so MV3 service-worker restarts reconcile (restore recording while
  the offscreen document exists, otherwise abort as `recording_interrupted`).
- **Bounded recording**: client defaults 120 s, 1920×1080, 30 fps, 3,600 frames, 500 MiB (server
  caps mirrored: 1 h, 16,384 px, 240 fps, 3.6M frames, 500 MiB); automatic stop + warnings on
  cap approach and overflow chunks dropped to stay under the byte cap. WebM (VP8/VP9) preferred,
  MP4 fallback; audio disabled.
- **Trace scrubbing**: only allowlisted `TraceDocument` v1 fields (console/network/actions) are
  copied; URLs drop userinfo/fragments/sensitive query params; console/targets are redacted with
  `lib/redaction.ts` (Atrium/provider tokens, JWT, Bearer/Basic, cookies, assignments) and bounded;
  keystroke actions never store key/target/text; entry/string/byte caps truncate deterministically
  before local persistence, offline export and upload.
- **Sidepanel isolation**: recording/trace messages are routed through the background service
  worker; offscreen events are accepted only from the extension's `offscreen.html` sender, and
  `traceAction` messages get the sender tab id attached in background (content script cannot
  spoof another tab). Timeline markers/notes are rendered with `textContent`/textarea values.

## Connection and storage shapes

`chrome.storage.local["atrium.config.v1"]`:

```json
{
  "schema_version": 1,
  "server_url": "http://127.0.0.1:8080",
  "token": "atr_pat_<43 chars> (cleared on disconnect; never rendered/logged/exported)",
  "connected": true,
  "connected_at": "2026-12-15T12:34:56.789Z",
  "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
  "profile": {
    "account_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
    "display_name": "Erik Example",
    "email": "erik@atrium.test",
    "scopes": ["project:read", "task:read", "task:write", "events:read", "artifact:read", "capture:write"],
    "read_only": false
  },
  "projects": [
    { "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00", "name": "Atrium", "slug": "atrium", "role": "member", "status": "active" }
  ]
}
```

`chrome.storage.local["atrium.drafts.v1"]` (max 3 local drafts, validated by `@atrium/annotations`
`validateDraft`):

```json
{
  "schema_version": 1,
  "active_draft_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50",
  "drafts": [
    {
      "schema_version": 1,
      "draft_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50",
      "created_at": "2026-12-15T12:34:56.789Z",
      "updated_at": "2026-12-15T12:35:10.000Z",
      "kind": "screenshot",
      "source": "extension",
      "project_id": null,
      "task_id": null,
      "url": "https://example.test/checkout",
      "page_title": "Checkout",
      "viewport": { "width": 1440, "height": 900, "device_scale_factor": 1, "scroll_x": 0, "scroll_y": 0 },
      "media": { "mime": "image/png", "size_bytes": 48213, "width": 1440, "height": 900 },
      "annotations": [],
      "summary": "",
      "image_data_url": "data:image/png;base64,...",
      "upload_state": "local"
    }
  ]
}
```

`chrome.storage.local["atrium.queue.v1"]` (offline queue, max 20; scoped to server origin +
account id so items can never be uploaded into another server/account connection):

```json
{
  "schema_version": 1,
  "items": [
    {
      "draft_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e50",
      "idempotency_key": "UUIDv7 generated once per draft and preserved across retries",
      "status": "queued | retry_wait | failed",
      "attempts": 1,
      "next_retry_at": 1765802112789,
      "last_error": "redacted message",
      "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
      "server_origin": "https://atrium.test",
      "account_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02",
      "created_at": "2026-12-15T12:34:56.789Z",
      "updated_at": "2026-12-15T12:34:56.789Z"
    }
  ]
}
```

Backoff: `min(60s, 2s * 2^(attempts-1))`, extended by server `Retry-After`/`details.retry_after_ms`
(capped 15 min). Network errors, 429, 502/503/504 and `retryable` envelopes stay queued; 401/403/
404/409/413/422 are parked as `failed` with a redacted, localized user message. Manual retry keeps
the original `Idempotency-Key` (safe server replay).

`chrome.storage.local["atrium.receipts.v1"]` (max 10): last upload `capture_id`/`round_id`/project/
server origin/redacted title+url/created_at and optional task link. `chrome.storage.session["atrium.active.v1"]`
holds the currently mounted overlay `{ draft_id, tab_id }` so close messages can be routed.

`chrome.storage.local["atrium.recordings.v1"]` (max 3 video + 5 trace drafts, extension-owned
schema): `{ schema_version: 1, active_id, recordings: RecordingDraft[], traces: TraceDraft[] }`.
Video drafts hold `media: { mime: "video/webm"|"video/mp4", size_bytes, width, height, duration_ms,
fps, frame_count }`, video annotations with integer `timecodes_ms`, redacted metadata/notes and an
optional scrubbed `trace` document; trace drafts hold `media: {width,height}`, viewport, redacted
metadata and the scrubbed `trace` `TraceDocument` v1. `media_data_url` is only used for small
inline fixture/export cases (`<= 2 MiB` inline in offline export; otherwise `media_omitted: true`).
Video bytes live in IndexedDB `atrium-capture-media` (`MemoryRecordingMediaStore` in tests).
`atrium.recording.state.v1` is the side-panel status snapshot (`idle|recording|processing|ready|error`,
warnings, redacted error, live trace counts, `debugger_active`); `atrium.recording.session.v1`
(in session storage) stores the active session for SW recovery/cleanup.

Connection states in the side panel: **Offline** (no token), **Unverified** (token saved but the
last connection test failed), **Connected** (health + `/auth/me` + projects succeeded and PAT
profile validated). Connect stores the config as unverified before testing and promotes it to
connected only on success; a failed test never pretends to be connected. Disconnect clears token/
profile/projects and removes the origin permission.

## API client — P5-02/P5-07 aligned endpoints

`src/lib/api.ts` (background only, `Authorization: Bearer`, `credentials: "omit"`, no cookies,
token never in URLs/query/bodies):

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/health/live` | unauthenticated liveness probe |
| `GET` | `/api/v1/auth/me` | PAT profile (`principal.kind/scopes/read_only`), account, `available_projects` with role |
| `GET` | `/api/v1/projects?limit=50` | bounded project list; merged with `/auth/me` roles |
| `GET` | `/api/v1/projects/{project_id}/tasks?limit=50` | bounded task list for intake |
| `POST` | `/api/v1/projects/{project_id}/captures` | multipart: field `metadata` (strict `CaptureUploadMetadata` JSON: `schema_version:1`, `kind`, `source`, optional `url`/`page_title`/`summary`/`task_id`/`run_id`/`round_kind`, `viewport`, `media: {width,height}`, `annotations`, `source_client:"extension"`), then `media` PNG file. Headers `Idempotency-Key` (stable per draft), `X-Request-Id` UUIDv7. Response parsed as `{capture:{id,…}, round:{id,…}, uploaded_parts}` (also tolerates `capture_id`/`round_id`). |
| `POST` | `/api/v1/projects/{project_id}/captures/uploads` | optional upload caps/limits init (`initUpload`) for P5-04 video |
| `POST` | `/api/v1/captures/{capture_id}/task` | JSON `CreateTaskFromCaptureRequest {title, description?}` → `{task, round, link}`; idempotency header; redacted description |
| `POST` | `/api/v1/captures/{capture_id}/attach` | JSON `{task_id, kind?, summary?}` attach capture to existing task |
| `POST` | `/api/v1/tasks/{task_id}/rounds` | JSON `{capture_id, kind?, summary?}` round metadata helper (`createRoundForTask`) |

`submitCapture` also accepts optional `mediaBlob`/`mediaFilename` and `traceBlob`/`traceFilename`
(P5-04 additive reuse; media part is `media`, trace part is `trace`, metadata first as required by
the server's streaming reader).

### P5-04 recording/video/trace upload handoff

`MSG.apiSubmitRecording` (background router) uploads either a video or trace draft through the
same `AtriumApi.submitCapture` client and shared offline queue (same draft UUIDv7 queue key,
stable `Idempotency-Key`, server caps init via `POST /api/v1/projects/{project_id}/captures/uploads`):

- **Video** (`kind: "video"`, `source: "extension"`, `source_client: "extension"`): multipart
  `metadata` JSON `{schema_version:1, kind:"video", source, url?, page_title?, viewport, media:
  {width,height,duration_ms,fps,frame_count}, annotations (each with `time: {at_ms}` or
  `{start_ms,end_ms}` within `duration_ms`), summary?, task_id?, round_kind?, source_client}`,
  `media` part WebM/MP4 (`capture.webm`/`capture.mp4`, sniffed server-side) and optional `trace`
  part (`trace.json`) when trace consent was enabled while recording. Server `initUpload` caps
  (max media bytes, duration, fps, frame count, dimension, allowed MIME) are enforced before the
  capture POST (`413 payload_too_large` / `422 validation_failed` / `415 unsupported_media_type`).
- **Trace only** (`kind: "trace"`): `metadata` JSON with `viewport`, `media: {width,height}`
  (viewport dimensions, no video timing fields) and `annotations: []`; required `trace` part is
  the canonical scrubbed `TraceDocument` v1 JSON (`{version:1, console:[{level:"info|warn|error",
  timestamp_ms,message}], network:[{method,url,status?,duration_ms?}], actions:[{kind:"click|key|
  navigation", timestamp_ms, target?}]}`), filename `trace.json`. No `media` part is sent.
- Errors: 401/403/413/415/422/404 are non-retryable failed drafts (typed redacted messages);
  429 honors `Retry-After`/`details.retry_after_ms` and stays queued (`retry_wait`); network/5xx
  queue with exponential backoff and retry via `MSG.apiProcessQueue`/Retry queued uploads.
  Task intake/attach after upload reuses P5-02/P5-07 `createTaskFromCapture`/task rounds.

**P5-06/P6-05 handoff**: this extension is the reference for `CaptureUploadMetadata` media caps
(`duration_ms > 0`, integer timecodes bounded by duration, `source_client: "extension"`), trace
part scrubbing (`TraceDocument` v1 only; no headers/cookies/keystrokes), and offline bundle
`recordings.json`/`traces.json` shapes (redacted drafts; desktop P6-05 can reuse these wire
shapes, but must use its own keyring/DPAPI token transport and injectable storage). Derived
contact sheets/frames remain server P5-02 derived artifacts; the side panel shows the contact
sheet hint and stores the uploaded capture/round receipt (`GET /api/v1/captures/{id}` /
`/derivations` provide server-side derivation state).

Typed errors: `ApiError { status, code, requestId, retryable, details, retryAfterMs }` parses the
standard envelope, redacts token echoes/known secrets, converts `Retry-After` to
`details.retry_after_ms`, and maps HTTP 401/403/404/409/413/429 through `describeError` to
localized non-secret messages (never the raw token). Network failures are `status: 0,
code: "network_error", retryable: true`. Unknown response shapes yield `invalid_response` (502).
Response/request field names stay `snake_case` per CONTRACTS §1.3.

### Handoff notes

- **P5-02 (and orchestrator)**: the extension consumes the routes currently implemented in
  `crates/atrium-server/src/visual/api.rs` (`POST /projects/{id}/captures`,
  `POST /captures/{id}/task`, `POST /captures/{id}/attach`, `GET /projects/{id}/tasks`,
  `POST /tasks/{id}/rounds`); there is no `/api/v1/captures/{id}/rounds` route in P5-02, rounds
  are created via upload metadata (`task_id`) or `/tasks/{task_id}/rounds` / `/captures/{id}/attach`.
  Server CORS/origin handoff: **the server currently has no CORS layer** (`crates/atrium-server`
  has no `CorsLayer`/`Access-Control-*` middleware). MV3 extension service-worker fetches with
  the origin host permission normally bypass page CORS in Chromium, but for browser/other
  surfaces and the P5-02 requirement the server owner should add a minimal bearer-only CORS
  allowlist for configured `chrome-extension://<id>` origins: allow `GET, POST` (and `OPTIONS`
  preflight), headers `Authorization, Content-Type, Idempotency-Key, X-Request-Id`,
  `credentials: false`, no wildcard with credentials, no cookie/CSRF relaxation; never
  `Access-Control-Allow-Origin: *` with credentials.
- **P5-04 (recording/video/trace) delivered**: `background/recording*`, `offscreen/**`,
  `content/action-trace.ts`, `overlay/timeline.ts`, `sidepanel/record-model.ts`, manifest
  additions (`debugger` required; `tabCapture`/`offscreen` optional) and build validator/tests
  updated; see the P5-04 upload handoff and privacy decision above. No `packages/annotations`
  changes were made (ownership kept): video/trace drafts use extension-local schema-valid shapes
  that map to strict `CaptureUploadMetadata`; timecode helpers are consumed from
  `@atrium/annotations`. P5-06/P6-05 can reuse the endpoints/metadata/offline shapes described
  above.
- **P5-07 (intake UX)**: base side panel has bounded task select, create-task-from-capture and
  attach actions over `MSG.apiListTasks` / `apiCreateTaskFromCapture` / `apiAttachCapture`;
  full comments/STOP/needs-attention UI can be added under the reserved `src/sidepanel/intake/**`
  (and pairing under `pairing/**`) without rewriting the base shell.
- **P6-05 (desktop connection/pairing)**: same connect contract — server origin only, PAT profile
  validation (pat/not read-only/no admin scopes/capture:write), `/health/live` + `/auth/me` +
  projects; desktop must keep tokens in OS keyring/DPAPI and may reuse the wire shapes (not the
  extension's `chrome.storage.local`). No extension origin permission or chrome API is needed.

## Offline export format

`Export offline bundle` (Settings) triggers a browser download (anchor+Blob, no native file
picker) named `atrium-capture-offline-<UTC stamp>.json`:

```json
{
  "bundle_schema_version": 1,
  "kind": "atrium.capture.offline_bundle",
  "exported_at": "2026-12-15T12:34:56.789Z",
  "generator": { "app": "Atrium Capture", "version": "0.1.0" },
  "drafts": [
    "CaptureDraft schema v1 objects (packages/annotations), redacted text fields + annotation notes, image_data_url evidence kept, upload_state normalized on import"
  ],
  "recordings": ["optional RecordingDraft[] video drafts, redacted; media_data_url included only when <= 2 MiB or media_omitted: true"],
  "traces": ["optional TraceDraft[] trace drafts with scrubbed TraceDocument v1, redacted"],
  "files": {
    "annotations.json": "{ \"schema_version\": 1, \"export_kind\": \"atrium.capture.annotations\", \"captures\": [redacted CaptureDraft...] } (pretty, sorted keys)",
    "review.md": "Deterministic human review markdown (# Atrium Capture review, per-draft summary + numbered annotations/notes + optional video/trace section)",
    "AI-PROMPT.md": "Deterministic offline prompt with captured content wrapped in <<<ATRIUM_VISUAL_EVIDENCE trust=\"untrusted\" source=\"extension\">>> ... <<<END_ATRIUM_VISUAL_EVIDENCE>>> delimiters (optional kind=\"video\"/kind=\"trace\" blocks)",
    "recordings.json": "optional (only when video drafts exist) { schema_version: 1, export_kind: \"atrium.capture.recordings\", recordings: [...] }",
    "traces.json": "optional (only when trace drafts exist) { schema_version: 1, export_kind: \"atrium.capture.traces\", traces: [...] }"
  }
}
```

Screenshot-only bundles keep exactly the three P5-03 file keys (`annotations.json`, `review.md`,
`AI-PROMPT.md`); `recordings`/`traces` keys and files appear only when recording/trace drafts are
present. Only captured evidence + annotation data are included: **never** server token, connection
config, server URL, queue items, headers or cookies. Export applies `redactDraftForUpload` /
`redactRecordingItemForUpload` (trace docs re-scrubbed); import strictly rejects unknown
top-level/file/draft fields (e.g. any `token`/`server_url` key), duplicate draft ids, malformed
drafts or unsupported schema versions, redacts imported text defensively, and merges drafts and
recordings/traces into local storage without touching config/token. Roundtrip/redaction tests are
in `tests/offline.test.ts`, `tests/recording-drafts.test.ts` and `tests/recording-router.test.ts`.

## Theme/localization

- `theme-init.ts` applies cached `atrium:theme` before paint; Settings switches
  `atrium-dark`/`atrium-light`/`atrium-brand`/`atrium-high-contrast` using the compiled
  `@atrium/tokens` CSS (all four built-in themes; fallback subset if tokens dist is absent).
- Side panel and overlay consume only semantic `--atrium-*` variables (plus annotation palette
  tokens/`--annotation-color` from validated annotation style); raw color literal test in
  `tests/security.test.ts`.
- `lib/i18n.ts` holds complete EN/CS catalogs; static markup uses `data-i18n*` attributes and
  dynamic strings use `t(key, params)`. Language is cached in `localStorage["atrium:lang"]` and
  survives panel/overlay reload. Error messages localize by typed code, not raw server text.

## Tests

`npm test` builds `dist/` then runs **125 tests** with Node 24's built-in test runner (no new deps):

- `config.test.ts` — URL/PAT validation, least-privilege PAT profile matrix (admin/read-only/
  unscoped/missing capture scope), local-only storage/config repair/bounded projects, project
  selection allowlist, permissions helpers, redaction helpers.
- `api.test.ts` — `/health/live` + `/auth/me` + projects connect flow, Bearer headers, typed
  401/403/404/409/413/429 errors + Retry-After, P5-02 multipart `metadata`/`media` upload shape,
  task/attach/round endpoints, no token in URLs/bodies, P5-04 additive media/trace parts.
- `bridge.test.ts` — PNG header parsing, draft creation, all annotation shapes/pin numbering,
  validation limits, redacted P5-02 upload metadata (no local-only fields/tokens), clear/destination
  helpers.
- `drafts.test.ts` — draft store sanitization/cap/ordering/active pointer, clear all, storage
  adapter roundtrips.
- `offline.test.ts` — queue sanitization/idempotency/backoff/due items/scope separation,
  deterministic offline bundle export/import/redaction/rejection, receipts store.
- `router.test.ts` — real background router with injected fakes: capture/reopen/close/notes,
  saved-config connection + PAT profile rejection clears token, upload success/failure/redaction,
  offline queue + retry + stable idempotency + Retry-After + scope isolation, draft list/active/
  destination/clear all, offline export/import messages, task intake endpoints + typed
  `tasks_unavailable`.
- `overlay-transform.test.ts` — zoom/pan fit math, anchor stability, bounds clamping, pointer
  normalized coordinate mapping.
- `i18n.test.ts` — EN/CS catalog parity/non-empty/Czech translations, interpolation, language
  cache, typed localized non-secret error messages.
- `redaction.test.ts` — token/provider/JWT/header/URL/query/DATABASE_URL/PEM/assignment patterns,
  idempotency, draft redaction preserving geometry, JSON redaction, display helpers.
- `sidepanel-model.test.ts` — connect validation, status pill models, bounded project/task
  options, draft/upload badges/tones/classes, annotation labels, queue summary/receipt/task title
  helpers, backoff preview.
- `sidepanel-component.test.ts` — real sidepanel script + real router + mocked chrome.*/storage
  events/fetch over a minimal DOM shim: connect → projects/roles/tasks → capture → annotation/XSS
  note persistence → destination/task select → offline queue badge/messages → retry upload →
  receipt task creation → EN/CS switch → theme switch → clear drafts confirmation → disconnect
  clears token; asserts rendered text/classes/persisted state and that the token never appears
  in the DOM/storage after disconnect.
- `manifest.test.ts` — MV3 Atrium Capture, exact permission allowlist (required includes
  `debugger`; optional `tabCapture`/`offscreen`; debugger never optional), forbidden permissions,
  optional host permissions only, strict CSP assertions, referenced dist files including
  `offscreen.*`/`action-trace.js`, offscreen/action-trace bundle isolation, version stamp,
  tokens/icons, no source maps, no framework runtime, no hardcoded token literals.
- `security.test.ts` — no raw colors outside token fallback, no HTML sinks/eval/sync storage/
  console logging, overlay/host/offscreen/action-trace bundles carry no config/storage, static
  markup has no inline scripts/handlers/remote code, accessible labels/roles/aria-live/labelledby,
  all `data-i18n` keys exist in catalogs, focus-visible/reduced-motion CSS, overlay controls present.
- `trace.test.ts` — `scrubTraceUrl` userinfo/fragment/sensitive query pairs, `scrubTraceDocument`
  allowlist/header/cookie/JWT/token/keystroke scrubbing, entry/byte cap truncation, strict
  validation, `TraceCollector` debugger event ingestion (network/console/navigation), action
  message sanitizer (key actions never keep target/text).
- `offscreen-recorder.test.ts` — fake MediaRecorder/stream/timers: bounded duration/size/frame/
  resolution/fps config, early-stop warnings, overflow truncation, stop/cancel track cleanup,
  MIME selection, offscreen message bridge (start/chunk/stop/cancel).
- `recording-manager.test.ts` — explicit `userInitiated` consent, optional permission request/
  denial, offscreen/tabCapture/stream flow, chunk size cap abort, debugger attach/enable/detach,
  trace-only and video-attached trace scrubbing, unexpected detach behavior, tab close/navigation/
  panel close cancellation, MV3 session recovery/interruption, redacted error status.
- `recording-drafts.test.ts` — video/trace draft validation, metadata/note/trace redaction before
  persistence, annotation/summary/destination mutations, corrupt store normalization/caps,
  strict P5-02 upload metadata handoff, media store/data URL helpers, offline bundle
  recordings.json/traces.json export/import/redaction/rejection.
- `recording-router.test.ts` — router recording/trace control, annotation/note/summary/destination
  messages, video/trace multipart uploads (`metadata`+`media`+optional `trace` / `metadata`+
  `trace`), server cap preflight, 401/403/413/429 typed failures and queue states, offline video
  and trace queue retry with stable idempotency keys, offline bundle export/import/clear.
- `timeline.test.ts` — timeline zoom/pan/window math, frame stepping/keyboard stepping, marker
  and range timecode validation/bounds, marker/range layout percentages and visibility.
- `record-model.test.ts` — recording state/badge/indicator/debugger banner/control gating models,
  localized labels, meta/time labels, trace preview lines, timeline render model.
- `record-sidepanel.test.ts` — real sidepanel script + router + RecordingManager + fake fetch:
  no auto-start, permission denial status, explicit Record click with trace consent, rendered
  indicator/banner/state transitions, timeline step/scrub/zoom/play, marker/range add + invalid
  range error, undo/redo, redacted notes/summary, video multipart upload with attached trace,
  trace-only capture preview/upload, EN/CS strings, receipt.
- `action-trace.test.ts` — minimal content script: click target selector only, keydown messages
  omit key/code/value/target/text, repeat ignored, stop message removes listeners.

## Limitations / deviations (honest status)

- **No real-browser Playwright e2e** in this environment: Playwright/Chromium is not installed in
  `apps/extension` (only esbuild/TypeScript/@types) and adding the heavy dependency was not
  justified without network/tooling confirmation. Coverage uses Node unit tests, a committed
  minimal DOM-shim component harness against the real sidepanel script/router/chrome mocks, and
  the build-time manifest/HTML validator. Manual Chrome/Edge load-unpacked smoke steps above
  remain the browser-level evidence; server submission was verified against the P5-02 contract in
  unit/fake-fetch tests, not against a live Postgres server from this subagent.
- **Server CORS is not yet implemented** in `crates/atrium-server` (outside this task's ownership);
  see the P5-02 handoff above. If Chromium requires CORS for a configured server deployment, that
  coordinated server change is the remaining integration step.
- **No folder/ZIP download**: offline export is one deterministic JSON bundle (containing
  `review.md`, `AI-PROMPT.md`, `annotations.json` strings) per the requested offline draft bundle
  JSON; no ZIP library/dependency was added.
- **Drafts/media still in `chrome.storage.local`** (max 3 drafts; PNG data URLs) behind the
  injectable `StorageAreaLike` adapter rather than IndexedDB/OPFS; large screenshots can hit
  `storage_full` and are surfaced with a typed message. No quota-meter UI yet.
- **Network offline queue scheduling** is best-effort: side panel triggers flush on connect/
  visibility/manual retry; service worker attempts on install/startup and uses `setTimeout` for
  the next backoff, which Chromium may suspend while idle (opening the side panel resumes it).
- **P5-04 real Chrome recording/trace smoke not run by this subagent**: no Playwright/Chromium
  browser e2e was added/run (Playwright is not installed; the user explicitly waived requiring
  it). Unit/component tests use mocked `chrome.*`, `MediaRecorder`, offscreen window and timers,
  plus the build validator; real `tabCapture.getMediaStreamId` + offscreen `getUserMedia` +
  `MediaRecorder`/debugger attach still need a manual Chrome/Edge load-unpacked smoke (click
  Record tab on an http(s) page, allow tabCapture permission, verify `.webm` plays/upload passes
  server magic-byte sniffing, stop detaches debugger; trace cookie/header/keystroke absence).
- **Debugger cannot be optional in Chromium**: `debugger` remains a required manifest permission
  (install warning) but is only attached after explicit trace consent; `tabCapture`/`offscreen`
  are optional permissions requested on Record click and removed after stop/cancel/finalize.
- **Recording video preview in side panel** is wired for inline `media_data_url` fixtures; local
  recordings stored in IndexedDB are represented by the timeline/timecode/markers UI (play/pause
  drives the timeline clock; no object-URL streaming to a `<video>` element yet). Contact
  sheets/frames are produced by the P5-02 server derivation job after upload (the panel shows the
  contact-sheet hint and receipt); no contact-sheet image is fabricated locally.
- **Offline video export** inlines the binary only when `<= 2 MiB`; larger recordings export
  metadata/annotations/small attached trace with `media_omitted: true` (the single-file JSON
  offline bundle is not a ZIP container). Local recording media itself stays in IndexedDB.
- **Trace scope**: debugger collection records allowlisted network metadata (method/URL/status/
  duration), console message text (redacted/truncated) and top-level navigation plus isolated
  content-script click/key timestamps; it never records headers/cookies/bodies, DOM text,
  keystroke text or audio/video. Chrome's debugger infobar plus the side-panel banner indicate
  attachment; cleanup cancels active captures on tab close/navigation/side-panel port disconnect.
- **No live server integration from this subagent**: uploads are verified against the P5-02
  contract with fake fetch/FormData assertions; a live Postgres/Atrium server run remains the
  orchestrator's clean-DB integration smoke.
- **Task list/create** depends on P5-02/P5-07 endpoints; when tasks are unavailable the panel
  shows a typed localized `tasks_unavailable` notice while upload still works.
- **Icons** are simple generated placeholder marks using the Atrium Teal seed; final brand assets
  are a separate branding task. No native file dialogs are opened by the extension UI; import uses
  a normal file input (not automated in tests) and export uses anchor+Blob download.
