# Atrium Capture — MV3 extension

Atrium Capture is the MV3 Chrome/Edge extension for visual intake and proof, the successor to the
Redline extension (reference only; never modified). It is a vanilla TypeScript/HTML/CSS skeleton
with **no framework runtime**: the background service worker, side panel, overlay iframe and
content overlay host are bundled into static files by esbuild, and annotation schema/geometry is
shared with desktop capture through `packages/annotations` (see `docs/CONTRACTS.md` §8,
`docs/spikes/P0-07-feasibility.md` §8, `docs/ADR.md` ADR-005/011/012).

Status: **P0-07 skeleton** — screenshot capture, freeze overlay with rectangle/ellipse/arrow/
freehand/pin editing, side-panel notes, local drafts, server URL + scoped PAT connect flow and a
provisional upload client. Video/trace recording, offline ZIP export, Playwright e2e and the
final visual API contract are P5 work (see Limitations).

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
npm test --prefix apps/extension            # build + 42 Node unit/manifest tests
npm run test:unit --prefix apps/extension   # tests only (requires dist from a prior build)
npm run icons --prefix apps/extension       # regenerate icons/{16,32,48,128}.png (optional)
```

`apps/extension` has a `file:` dependency on `../../packages/annotations` so it works standalone
until the root npm workspace baseline lands in P5-03 (then the root workspace lockfile supersedes
the per-folder lockfiles). `npm run build` will fail with a clear message if
`packages/annotations/dist` is missing.

## Load unpacked (Chrome or Edge)

1. Run the build (above). The loadable folder is `apps/extension/dist/`.
2. Open `chrome://extensions` (Chrome) or `edge://extensions` (Edge).
3. Enable **Developer mode**.
4. Click **Load unpacked** and select `apps/extension/dist/`.
5. Pin **Atrium Capture** to the toolbar. The extension requests no host permissions at install
   time; host access is requested only for the Atrium server origin when you click **Connect**.
6. Open an `http(s)` page, click the **Atrium Capture** toolbar icon — the side panel opens (no
   popup).
7. Optional: in **Connection**, enter the Atrium server URL and a scoped `atr_pat_…` token, then
   **Connect**. The extension asks for host permission for that server origin only and tests
   `GET /health/live` + `GET /api/v1/projects`.
8. Click **Screenshot current tab**. The visible tab is captured, a local draft is saved, the
   overlay host is injected and a full-viewport extension-origin iframe opens over the frozen
   page. Draw with the left rail (rectangle/ellipse/arrow/freehand/pin, 8 annotation colors from
   the theme tokens, undo/redo/delete, keyboard shortcuts V/R/E/A/P/N, Ctrl+Z, Ctrl+Shift+Z,
   Delete, Esc). Notes are **not** drawn on the page: edit them per annotation, plus the capture
   summary, in the side panel.
9. Close/reopen the side panel or click **Edit on page** to continue a draft. Closing the overlay
   keeps the draft; **Discard** requires a second confirmation click. **Send to Atrium** uploads
   the draft using the provisional endpoint below.

## Architecture

```text
apps/extension/
  manifest.json               source MV3 manifest (static, auditable; build stamps version)
  icons/{16,32,48,128}.png    generated Atrium icons (scripts/generate-icons.mjs)
  src/
    background.ts             service worker: sidePanel behavior + message routing
    theme-init.ts             classic script: applies cached Atrium theme before paint
    content/overlay-host.ts   injected IIFE: mounts one shadow-root iframe, routes open/close
    overlay/
      overlay.html/.css/.ts   extension-origin canvas editor: screenshot + annotations
    sidepanel/
      sidepanel.html/.css/.ts control deck: connection, capture, draft notes, send/discard
    tokens-fallback.css       committed Dark/Light token subset used only if tokens dist absent
    lib/
      messages.ts             typed message names/envelopes
      storage.ts              promise StorageArea abstraction + in-memory test fake
      config.ts               server URL + PAT validation, storage, disconnect, origin permission
      api.ts                  AtriumApi (health/live, projects, provisional capture upload)
      drafts.ts               offline draft store shape + chrome.storage.local adapter
      annotation-bridge.ts    pure draft/annotation operations using @atrium/annotations
      png.ts                  PNG data URL dimension/size parsing + Blob conversion
      redaction.ts            token/URL redaction helpers
      router.ts               testable message router (Chrome APIs injected)
  scripts/
    build.mjs                 esbuild bundles, static copy, tokens, manifest validation
    test.mjs                  Node 24 test runner
    generate-icons.mjs        dependency-free PNG icon writer
  tests/                      Node built-in test runner tests (42)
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
sidepanel listens to chrome.storage.onChanged(atrium.drafts.v1) and re-renders
overlay --atrium.overlay.close--> background -> tabs.sendMessage host.close -> iframe removed
sidepanel --atrium.api.*--> background only (PAT never leaves background/pages config input)
```

Security properties:

- **Iframe isolation** (spike D-04): only the tiny overlay-host content script runs in the page;
  the canvas, screenshot data URL and all extension DOM live in extension-origin documents. The
  host element uses a shadow root and locks page scroll while mounted.
- **Least-privilege manifest**: `activeTab`, `tabs`, `storage`, `sidePanel`, `scripting`;
  `optional_host_permissions` `http://*/*`, `https://*/*` requested only for the configured
  server origin (`originPattern()` → `<origin>/*`) from the Connect click gesture. No
  `tabCapture`, `offscreen`, `debugger`, or install-time host permissions (deferred to P5-04
  after explicit privacy review).
- **Token handling**: only a scoped `atr_pat_` token is accepted (`validatePat`); stored in
  `chrome.storage.local` (never `sync`), never re-rendered into the password field, never in
  logs/errors/URLs/drafts; `AtriumApi` sends it only as `Authorization: Bearer` with
  `credentials: "omit"`. **Disconnect** clears the token and connection state and removes the
  origin permission. Errors are passed through `redactSecrets`.
- **CSP**: extension pages declare `script-src 'self'; object-src 'self'`; no inline scripts,
  remote code or `eval`. Notes are rendered with `textContent` only (never HTML).
- **Captured content is untrusted**: titles/URLs/notes are bounded by schema caps; page overlay
  never executes page scripts.

## Connection and storage shapes

`chrome.storage.local["atrium.config.v1"]`:

```json
{
  "schema_version": 1,
  "server_url": "http://127.0.0.1:8080",
  "token": "atr_pat_<43 chars> (cleared on disconnect)",
  "connected": true,
  "connected_at": "2026-12-15T12:34:56.789Z",
  "project_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00"
}
```

`chrome.storage.local["atrium.drafts.v1"]` (max 3 local drafts; screenshot PNG data URLs live in
the draft for the P0 skeleton):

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

The draft/annotation JSON shape is the shared `CaptureDraft` / schema v1 from
`packages/annotations`; `draftToCapture()` materializes the wire `VisualCapture` once media has
server `artifact_id`/`sha256`. `chrome.storage.session["atrium.active.v1"]` holds the currently
mounted overlay `{ draft_id, tab_id }` so close messages can be routed.

Connection states in the side panel: **Offline** (no token), **Unverified** (token saved but the
last connection test failed), **Connected** (health + projects succeeded; token stored). Connect
stores the config as unverified before testing and promotes it to connected only on success, so
a failed test never pretends to be connected.

## Provisional API endpoints (finalized in P5-02)

`src/lib/api.ts` targets these endpoints; there is **no Atrium server implementation of the
visual route yet** in this P0 skeleton:

- `GET /health/live` — unauthenticated liveness probe.
- `GET /api/v1/projects?limit=50` — Bearer PAT; connection test and first project id (used as the
  default upload destination until the P5-03 project picker exists).
- `POST /api/v1/projects/{project_id}/captures` — multipart: field `capture` is JSON
  `CaptureSubmission { draft_id, kind, source, url, page_title, viewport, media, annotations,
  summary }` (never `image_data_url` or `upload_state`), field `image` is the PNG blob. Headers:
  `Authorization: Bearer`, UUIDv7 `Idempotency-Key` and `X-Request-Id`; no cookies
  (`credentials: "omit"`). On success the local draft is removed (server becomes authority); on
  failure the draft is kept with `upload_state: "failed"` + redacted `last_error`.

Errors follow the standard Atrium envelope (`{ error: { code, message, request_id, retryable,
details } }`) and are surfaced as typed `ApiError` values.

## Extension points (P5 direction)

- **P5-03 port**: root npm workspace + single lockfile, Playwright Chromium e2e (persistent
  context loading `dist/`), final project picker/destination UI, offline export (folder/ZIP with
  `annotations.json`, `review.md`, `AI-PROMPT.md`), IndexedDB/OPFS media storage, EN/CS string
  catalogs, theme sync when P0-09 server sync exists, submit wiring against the final P5-02 API,
  overlay polish and accessibility test pass.
- **P5-04 recording/video**: add `tabCapture`/`offscreen`/`debugger` only behind an explicit
  Record click after privacy review. Create video drafts with `duration_ms`, integer `timecodes_ms`
  via `packages/annotations` (`makeMarkerTime`/`makeRangeTime`, `formatTimecode`,
  `annotationVisibleAt`), timeline UI, contact sheets/annotated frames as derived artifacts, and
  trace collection with redaction/caps (`content/action-trace.ts`). Overlay rendering already
  consumes `buildRenderPlan` + normalized geometry and can filter by playback time.
- **Desktop capture** shares `packages/annotations` (schema/validation/geometry/render plan) so
  annotations created in the extension or desktop are interchangeable.

## Tests

`npm test` builds `dist/` and runs 42 tests under Node 24's built-in test runner (type stripping
runs the `.ts` tests directly):

- `config.test.ts` — URL normalization, PAT format, storage save/load/disconnect/repair, origin
  permission helpers, config display redaction, redaction helpers.
- `api.test.ts` — connection flow (health + projects), Bearer header, error envelope parsing,
  network errors, multipart capture upload (headers, FormData fields, no image data leakage),
  token redaction.
- `bridge.test.ts` — PNG header parsing/Blob conversion, draft creation/truncation, shape
  creation for every schema shape, pin numbering, zero-size/style/note validation, note/summary
  mutations, submission payload excludes local-only data.
- `drafts.test.ts` — draft store sanitization, cap/ordering/active pointer, remove fallback,
  chrome.storage.local adapter round-trips.
- `router.test.ts` — full background router with injected fakes: capture → draft → overlay host
  injection/session, viewport fallback, restricted pages/capture failures, overlay injection
  failure, annotation/note/summary persistence + validation errors, overlay close/reopen/delete,
  connection test, submit success/failure with redacted error state.
- `manifest.test.ts` — MV3 fields, exact permission allowlist/forbidden permissions, optional host
  permissions only, CSP, referenced files present in `dist/`, version stamped, token CSS and icon
  validity, no source maps in production, no token literals in source.

## Known P0 limitations / follow-ups

- **No video, trace or recording**: `tabCapture`, `offscreen` and `debugger` are deliberately
  absent until P5-04. Only screenshot drafts exist.
- **Provisional server API**: `/api/v1/projects` and
  `/api/v1/projects/{project_id}/captures` are P5-02 targets; against today's server the
  connection test and Send will fail until those endpoints exist. There is no project picker yet
  (first project returned is stored as default).
- **Offline export not implemented**: drafts and notes are local-only; folder/ZIP export with
  `annotations.json`/`review.md`/`AI-PROMPT.md` is a P5-03 deliverable.
- **Storage**: PNG data URLs live in `chrome.storage.local` (default ~10 MB quota) and the store
  is capped at 3 drafts; large screenshots can hit `storage_full` — move binaries to
  IndexedDB/OPFS in P5-03.
- **activeTab scope**: `captureVisibleTab`/`scripting` rely on the `activeTab` grant from the
  toolbar click. If you switch tabs after opening the side panel, click the Atrium Capture icon
  on the new tab first; otherwise capture returns `capture_unavailable`. Closed-devtools or
  restricted pages (`chrome://`, Web Store, PDF viewer) cannot be captured.
- **Screenshot timing**: scrollbars are not hidden during capture and the captured image is the
  visible viewport only (no full-page stitch). Device-pixel-ratio screenshots record natural PNG
  pixels as `media` dimensions and CSS pixels in `viewport`.
- **Submit removes the local draft** on success; no server URL/review deep link is shown yet.
- **No Playwright e2e / CI job in this folder yet** (P0-04/P5-03 own CI and browser e2e); unit
  tests use injected Chrome fakes. Manual Chrome/Edge load-unpacked smoke is described above.
- **English-only UI** and no localization catalogs yet (design system requires EN/CS from P5-03).
- **Icons** are simple generated placeholder marks using the Atrium Teal seed; final brand assets
  are a separate branding task.
- **Theme support**: Atrium Dark (default) and Atrium Light via `data-atrium-theme`; the build
  copies `packages/tokens/dist/atrium-themes.css` when present (all four themes) and otherwise
  falls back to the committed Dark/Light subset. Theme sync with the account API is later.
- **No native file dialogs** are opened anywhere in the extension.
