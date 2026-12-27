# Atrium Design (Studio) module (`apps/desktop/src/modules/studio`)

Self-contained P6-04 module for the **Atrium Design** window (code/window label stays `studio`):
design studies list/brief editor, human-only brief/variant decisions with typed confirmation,
implementation-task handoff, render-job status/retry, compact variant strip with viewport
controls/resizer/zoom/fullscreen compare, sandboxed P4-07 preview/screenshot rendering, comments
and history timeline, and a clean P5-06 visual-proof comparison slot.

The module owns its EN/CS catalogs, injectable API/transport adapter, permissions projection,
preview component, route descriptor and tests. It depends only on React, Lucide and existing
`@atrium/ui` / `@atrium/tokens`; it does not edit shell/shared files or handle credentials.

## Mounting from the P6-01 shell

```tsx
import {
  StudioModule,
  createStudioApi,
  createFetchTransport,
  studioRouteDescriptor,
  studioMountSnippet,
} from "./modules/studio";

const studioApi = createStudioApi(
  createFetchTransport({
    baseUrl: serverUrl,
    fetchImpl: fetch,
    headers: async () => ({
      ...(await shellAuth.csrfHeaders()), // X-CSRF-Token for cookie sessions
      ...(await shellAuth.bearerHeaders()), // Authorization: Bearer ... for PAT profiles; never logged
    }),
  }),
);

<StudioModule
  api={studioApi}
  locale="en" // "en" | "cs"
  initialProjectId={routeParams.projectId}
  initialStudyId={routeParams.studyId}
  runtime={{
    session: auth.session, // optional preloaded context; omitted -> GET /api/v1/auth/session
    projects: projects, // optional preloaded context; omitted -> GET /api/v1/projects
    openTask: (taskId, projectId) => openTaskInHub(taskId, projectId),
    openModule: (module, ctx) => openWindow(module, ctx),
    connectionSlot: <StatusBarConnectionSlot />,
  }}
  visualProofCompare={VisualProofCompare} // optional P5-06 @atrium/ui component
  onHandoffCreated={(response) => {
    /* optional: invalidate Hub task caches */
  }}
  onStudyUpdated={(study) => {
    /* optional: P6-02 realtime cache bridge */
  }}
/>;
```

- `studioMountSnippet`, `studioVisualProofSnippet` and `studioPreviewConfigSnippet` in
  `handoff.ts` hold copy-paste versions of the above.
- Route descriptor: `studioRouteDescriptor` (`id: "studio"`, `windowLabel: "studio"`,
  `productName: "Atrium Design"`, `labelKey: "studio.title"`, `matches("studio") === true`,
  `component: StudioModule`, `parseParams(search)` reads `project_id`/`study_id`).
- `theme?: { preference?: string; customThemes?: ...; provider?: ComponentType }` injects a
  controlled theme wrapper for the subtree; when omitted the shell `ThemeProvider` owns theme.
  All surfaces use semantic `--atrium-*` token classes (no raw colors).
- `pollIntervalMs` refreshes active generation and render jobs if events are missed (default
  `15000`; set `0` to disable). `onStudyUpdated`/`onHandoffCreated` notify the shell when
  server snapshots change.

## API adapter (`createStudioApi(transport, options?)`)

Covers the P4-06 Design routes under `/api/v1/projects/{project_id}/design/studies...`:

- `GET/POST .../studies` (list/create), `GET/PATCH .../studies/{study_id}` (get/update brief),
  `GET .../rounds`, `GET .../variants`, `GET .../decisions`,
  `POST .../decisions`, `POST .../variants/{variant_id}/decisions`,
  `GET/POST .../renders`, `GET .../renders/{job_id}`, `POST .../renders/{job_id}/retry`,
  `GET/POST .../comments`, `GET/POST .../decision-handoff`.
- Plus `GET /api/v1/auth/session` and `GET /api/v1/projects` when the shell does not inject
  preloaded session/project context.
- Preserves `ETag`/`If-Match: W/"<revision>"`, `expected_revision`, `Idempotency-Key` (injectable
  generator), `X-Atrium-Idempotent-Replay` (`replayed`), typed `StudioApiError` envelopes,
  `details.revision`, `details.issues` and `retry_after_ms`. Auth/CSRF headers come only from the
  shell transport's `headers()` callback and are never logged, cached or placed in URLs.

### P4-07 preview/recovery seam

- The standard fetch and Tauri transports provide `loadPreview` for authenticated, available
  P4-07 representations. It resolves linked stylesheets and PNG/JPEG/WebP images from the
  variant manifest, and returns a Blob for a temporary, sandboxed preview. Explicit custom
  preview paths/origins use the direct URL integration below and receive no proxy credentials.

- `variantPreviewUrl(ctx)` defaults to the P4-07 sanitized variant preview endpoint
  `/api/v1/design/variants/{variant_id}/preview`. `variantScreenshotUrl(ctx)` returns
  `/api/v1/artifacts/{screenshot_artifact_id}/preview` when the variant carries a screenshot
  artifact id (and `null` otherwise; the UI passes it from `variant.screenshot_artifact_id`).
  Both are configurable via `createStudioApi(transport, { preview: { baseUrl, previewPath,
  screenshotPath, rebuildPath, enableRebuild, requestRebuild } })`; a dedicated `http`/`https`
  preview origin (P4-07 `ATRIUM_PREVIEW_ORIGIN` / descriptor delivery mode) is supported, and
  invalid origins fail closed (`null`).
- `requestRebuild(projectId, studyId, variantId, expectedRevision?, idempotencyKey?)` posts to the P4-07 manual
  rebuild endpoint `/api/v1/projects/{project_id}/design/variants/{variant_id}/rebuild` with
  `If-Match`/`Idempotency-Key` and returns the rebuild job's `status`/`job_id`/`replayed`
  (`PreviewRebuildResponse`). P4-07 requires project manager (or global admin) role plus
  `design:write`, so the UI only exposes the rebuild action with that permission (member+ decide
  and write remain available for other actions). Custom `requestRebuild` hooks (e.g. Rust proxy
  command) and `preview.enableRebuild = false` are supported. Each variant keeps the key
  for its pending action across a lost response. An acknowledged request releases the key,
  even at the same study revision. A replay reports that no new attempt started.
- `getPreviewDescriptor(projectId, studyId, variantId)` probes the P4-07 descriptor endpoint
  `/api/v1/design/variants/{variant_id}/preview/descriptor` (404 -> `null`) so missing/corrupt/
  expired artifacts surface a typed state and rebuild/recovery action even when the variant still
  carries an artifact id. A dispatched `latest_rebuild` disables duplicate clicks. A historical
  queued job with an attempt count and no command or render job can be submitted again after
  the study slot clears. The current round, attempt limit, project gate and adapter availability
  determine whether the action is available. `preview.rebuild.*` events refresh the study,
  variants and descriptors even when the study revision is unchanged. When a
  shell/custom fake omits the descriptor method, the UI falls back to artifact-id presence and
  iframe/render error states.
- Previews render **only** through `PreviewFrame`: iframe `sandbox=""` (no `allow-scripts`, no
  `allow-same-origin`, no forms/popups/navigation), `referrerPolicy="no-referrer"`, defensive
  `csp` attribute matching SECURITY §4.5 for direct URLs. Local Blobs allow sanitized inline
  styles and embedded raster data, with scripts and external resources disabled. URL sanitization rejects
  `javascript:`/`data:`/`blob:`/`file:`/protocol-relative/credential-bearing URLs. Stored HTML is
  never injected into the app WebView (no `srcDoc`, no `dangerouslySetInnerHTML`). Missing
  artifacts or absent preview IDs show a typed recovery panel with the rebuild action; pending
  variants show a pending state — never a blank or fabricated variant.
- Screenshot mode loads the authenticated screenshot URL as an `<img>` in the same frame.

### P5-06 visual proof seam

P5-06 owns `VisualProofCompare` in `@atrium/ui`. Pass it as `visualProofCompare` (or a custom
`visualProofSlot` node/render function) to mount it in the Proof tab with the study/handoff task
context `{ projectId, studyId, taskId, variantId, implementationTaskId, locale, onOpenTask }`.
When no compare component is supplied, the Proof tab shows an honest handoff seam with the linked
task link and integration hint; no duplicate compare implementation is embedded here.

## Behaviour notes / deviations

- **Automatic generation**: creating a study sends `POST .../design/studies` with the required
  brief; the server auto-approves the brief, creates zero tasks and queues deterministic
  generation (2–3 candidate variants). The create dialog requires title + brief and opens the
  study directly in `generating` state — no manual Approve brief click is needed. Legacy/draft
  studies (for example after a brief edit) keep the explicit human brief approval path.
- **Generation API + live updates**: the adapter covers `listGenerationJobs`, `getGenerationJob`,
  `requestGeneration` (2/3 variants) and `retryGeneration` under
  `/projects/{project_id}/design/studies/{study_id}/generations...` with ETag/If-Match,
  `expected_revision` and idempotency headers. `GenerationPanel` renders authoritative queued/
  running/succeeded/failed/cancelled progress (`role="progressbar"`, `aria-valuetext`, live
  status region), source/isolated refs, typed failure messaging and retry/re-generate controls.
  `runtime.subscribeEvents` (wired to the shell project/account SSE bridge) refreshes matching
  `design.*` events live; the TanStack reconciliation bridge invalidates design caches for
  generation/handoff events.
- Decisions and handoff are **human-only**: agent/worker tokens are blocked from the whole
  workspace without design API calls; human PATs need `design:decide` (and `design:read`/`write`
  for reads/mutations), must not be read-only, and need member/manager (or global admin) project
  role. Viewer/tester sessions can read and comment only; archived projects are read-only. UI
  controls are gated/disabled with localized reasons; the server remains authoritative. No merge
  action or automerge path is exposed.
- Variant approval is an explicit human confirmation naming the selected variant. Approval is the
  only path that creates and queues one linked Implementation handoff task (server creates it in
  the same transaction; the UI loads the authoritative handoff and falls back to the idempotent
  handoff endpoint); the result shows task status, the task open action and the `atrium://` task
  deep link. Handoff load/create failures after approval are surfaced with a retry action, and no
  branch is merged automatically.
- Variant previews render all generated variants in the strip/grid with per-variant source refs
  plus selected-variant source commit/isolated provenance from `variant.metadata`.
- The brief API has one `brief` text field; the brief editor exposes constraints as a plain-text
  trailing `Constraints:` section (`composeBrief`/`splitBriefConstraints` round-trip losslessly).
  Viewport checkboxes drive render request variants (and are shared with the viewport switcher),
  not study persistence (P4-06 has no study-level viewport field).
- Render progress reflects the authoritative job state (`queued`/`running`/`succeeded`/`failed`/
  `cancelled`) with `aria-valuetext`; no fake per-percent progress is invented. Typed failure
  classification/message and retry eligibility come from the job snapshot.
- P4-06 exposes comment list/create only (no edit/delete/resolve endpoint). The UI renders
  `resolved`, adds plain-text comments attached to the selected round/variant with optimistic
  pending + rollback, and shows a combined decision/comment history timeline; it does not invent
  a resolve API.
- P4-06 has no render-progress stream; active jobs can be refreshed via the header refresh or
  optional `pollIntervalMs`.

## Tests

- `apps/desktop/tests/p6_04_studio_api.test.ts` — adapter routes/headers/ETag/If-Match/idempotency/
  errors/preview URL seams/sanitizer.
- `apps/desktop/tests/p6_04_studio_preview.test.tsx` — sandbox/iframe attributes, unsafe URL
  refusal, missing-artifact rebuild, screenshot mode, no unsafe DOM APIs, theme token snapshots
  across built-in themes.
- `apps/desktop/tests/p6_04_studio_views.test.tsx` — studies/brief/render recovery, variant
  strip/viewports/resizer/zoom/grid/fullscreen focus/Esc, comments XSS/optimistic rollback,
  visual proof seam, EN/CS catalogs and bootstrap/empty/error/offline states.
- `apps/desktop/tests/p6_04_studio_decisions.test.tsx` — human-only gating across session/PAT/
  agent/viewer/read-only/archived, typed confirmations, reject/revision feedback validation,
  approval+handoff task link, handoff failure/retry, brief approval/revision.
