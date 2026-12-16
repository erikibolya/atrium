# VisualProofCompare (P5-06)

Shared visual proof comparison component (`@atrium/ui` subpath `src/visual-proof`) used by Studio
review (P6-04) and Hub task detail (P6-03/P6-05).

## Export snippet (handoff — barrel owned by serialised integration)

`packages/ui/src/index.ts` is owned by the workspace/barrel integrator. Add:

```ts
export * from "./visual-proof";
```

until then consumers/tests import directly from `@atrium/ui/src/visual-proof` (or
`packages/ui/src/visual-proof`) without editing the barrel in this task.

## Props

```ts
import { VisualProofCompare } from "@atrium/ui"; // after barrel export

<VisualProofCompare
  // Option A: pass preloaded compare data from GET /api/v1/tasks/{task_id}/visual-proof
  view={compareView}
  // Option B: let the component load through the desktop shell's authenticated transport
  taskId={taskId}
  projectId={projectId}
  loadCompare={async (taskId, projectId) => loadCompareFromShell(taskId, projectId)}
  locale="en" // "en" | "cs"
  labels={partialCatalogOverrides}
  artifactUrl={(artifactId) => `${apiBase}/api/v1/artifacts/${artifactId}`}
  onConfirm={async (roundId, note) => {
    // POST /api/v1/tasks/{taskId}/confirm { roundId, note } — acknowledgement only:
    // never merges, never changes verify/review. Desktop transport injects CSRF/PAT itself.
  }}
  onOpenTask={(taskId, projectId) => openHubTask(taskId, projectId)}
  // Studio slot compatibility (P6-04 StudioVisualProofContext):
  studyId={studyId}
  variantId={variantId}
  implementationTaskId={implementationTaskId}
/>
```

Notes for P6-04/P6-05/P6-03:

- `VisualProofCompare` renders artifact previews only through authenticated `<img>`/`<video>` URLs
  and download `<a>` links; no raw HTML/iframe/object/embed and no capability URLs. The default
  artifact URL is `/api/v1/artifacts/{artifact_id}` (server re-checks project access).
- The confirmation control is acknowledgement-only and never implies merge approval. It is
  disabled when there is no latest proof, when the latest proof is not the latest round, when it is
  already confirmed or when no `onConfirm`/shell callback is supplied.
- All strings come from the built-in EN/CS catalogs with optional per-key overrides; semantic
  `--atrium-*` tokens only (no raw colors). Annotation shape colors are validated `#RRGGBB` data
  values from the wire contract and fall back to `var(--atrium-annotation-teal)`.
- Round switching uses `rounds[].annotations` and `rounds[].artifact_details`; server supplies
  round-scoped proof annotations separately from original intake annotations.
- API read model: `GET /api/v1/tasks/{task_id}/visual-proof` (`VisualProofCompareView`) and
  `GET /api/v1/projects/{project_id}/visual-proof` (`VisualProofProjectView`). The lighter
  `GET /api/v1/tasks/{task_id}/visual/compare` summary remains available for compact views.

## Tests

`packages/ui/tests/p5_06_visual_proof.test.tsx` covers rendered text/classes/geometry, normalized
annotation overlay positions, round switching, slider/side-by-side modes, video/unavailable/empty/
loading/error states, plain-text XSS-safe notes, keyboard/focus, EN/CS labels, theme token classes
and the acknowledgement-only confirm flow.
