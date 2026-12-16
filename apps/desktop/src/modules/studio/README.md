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
- `pollIntervalMs` optionally polls active render jobs (default `0`; shell/P6-02 can drive
  authoritative refreshes instead). `onStudyUpdated`/`onHandoffCreated` notify the shell when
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

- `variantPreviewUrl(ctx)` defaults to the P4-07 sanitized variant preview endpoint
  `/api/v1/design/variants/{variant_id}/preview`. `variantScreenshotUrl(ctx)` returns
  `/api/v1/artifacts/{screenshot_artifact_id}/preview` when the variant carries a screenshot
  artifact id (and `null` otherwise; the UI passes it from `variant.screenshot_artifact_id`).
  Both are configurable via `createStudioApi(transport, { preview: { baseUrl, previewPath,
  screenshotPath, rebuildPath, enableRebuild, requestRebuild } })`; a dedicated `http`/`https`
  preview origin (P4-07 `ATRIUM_PREVIEW_ORIGIN` / descriptor delivery mode) is supported, and
  invalid origins fail closed (`null`).
- `requestRebuild(projectId, studyId, variantId, expectedRevision?)` posts to the P4-07 manual
  rebuild endpoint `/api/v1/projects/{project_id}/design/variants/{variant_id}/rebuild` with
  `If-Match`/`Idempotency-Key` and returns the rebuild job's `status`/`job_id`/`replayed`
  (`PreviewRebuildResponse`). P4-07 requires project manager (or global admin) role plus
  `design:write`, so the UI only exposes the rebuild action with that permission (member+ decide
  and write remain available for other actions). Custom `requestRebuild` hooks (e.g. Rust proxy
  command) and `preview.enableRebuild = false` are supported.
- `getPreviewDescriptor(projectId, studyId, variantId)` probes the P4-07 descriptor endpoint
  `/api/v1/design/variants/{variant_id}/preview/descriptor` (404 -> `null`) so missing/corrupt/
  expired artifacts surface a typed state and rebuild/recovery action even when the variant still
  carries an artifact id; active `latest_rebuild` jobs disable duplicate rebuild clicks. When a
  shell/custom fake omits the descriptor method, the UI falls back to artifact-id presence and
  iframe/render error states.
- Previews render **only** through `PreviewFrame`: iframe `sandbox=""` (no `allow-scripts`, no
  `allow-same-origin`, no forms/popups/navigation), `referrerPolicy="no-referrer"`, defensive
  `csp` attribute matching the SECURITY §4.5 baseline, and URL sanitization rejecting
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

- Decisions and handoff are **human-only**: agent/worker tokens are blocked from the whole
  workspace without design API calls; human PATs need `design:decide` (and `design:read`/`write`
  for reads/mutations), must not be read-only, and need member/manager (or global admin) project
  role. Viewer/tester sessions can read and comment only; archived projects are read-only. UI
  controls are gated/disabled with localized reasons; the server remains authoritative. No merge
  action or automerge path is exposed.
- Variant approval confirmation optionally chains the P4-06 `decision-handoff` request in the same
  human action (checkbox default on) and shows the created Implementation task link; disabling the
  checkbox leaves an explicit `Create implementation task` action. Handoff failure after a
  recorded approval is surfaced with a retry action.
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
