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

- `taskId` (or `implementationTaskId`), `projectId` and optional `revision` must match the
  supplied or loaded view when provided. `revision` means an exact task revision. Keep the
  `loadCompare` and `fetcher` references stable; replacing either starts a fresh request.
- `selectedRoundId?: string` controls the history selection. Omit it for internal selection.
  An unknown or empty ID falls back to `latest_proof_round` (or a proof marked `is_latest_proof`).
  Without either, the proof pane stays empty and the history control is hidden.
- `onRoundChange?: (id: string) => void` reports user selections only. In controlled mode the
  preview waits for a new ID from the parent; without the callback the controlled select is disabled.
  Only the latest proof shows the server's note diff and allows acknowledgement.
- `readOnly?: boolean` defaults to false. When true, acknowledgement inputs and artifact links
  are hidden. Existing confirmation, review restrictions and history remain visible. The host
  owns verification, blob creation and revocation: mark unverified artifacts `available: false`
  and return local `blob:` URLs from `artifactUrl` for verified images or verified `video/webm`
  and `video/mp4` files (1 byte through 8 MiB). Supply `view` or `loadCompare`; read-only mode
  has no default server transport. Blob URLs are never navigation targets, including in editable mode.
- Video notes retain plain time labels until the corresponding player reports a finite positive
  duration covering the marker or entire range. Buttons pause and seek to the marker or range start.
  Markers use the shared annotation convention of ±150 ms, ranges include both endpoints,
  and untimed shapes remain visible.
  Slider mode requires two images and omits timed shapes.
- V1 proof annotations have no artifact ID. For `kind: "proof"`, timed overlays and seek buttons
  require exactly one visual ref in the complete `round.artifacts` array. Count every `video`,
  `screenshot`, `annotated_png` and `contact_sheet`, including unavailable files; ignore `trace`
  and `manifest`. The sole visual ref must be a video matching the displayed video's `artifact_id`
  and `sha256`. Never rebuild refs from filtered `artifact_details`. Missing or ambiguous refs
  leave the note and time as text. The host verifies file identity and metadata; the player must
  also report a duration covering the entire timecode. Capture rounds keep their own timeline
  even when they include derived images.
- `mediaLoading?: boolean` defaults to false. While true, pending previews show a loading status
  in place of unavailable media. Available images remain visible. This flag does not fetch files
  or put the entire comparison into its `loading` state.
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
