# Atrium Brief module (`apps/desktop/src/modules/brief`)

Atrium Brief authoring workspace (P8-01/P8-02) on top of the P6-06 window shell. The window/code
label stays `brief`; route descriptor and i18n contracts are unchanged.

## What it does

- Project brief list/create/open with optimistic revisions (`ETag`/`If-Match` + `expected_revision`),
  explicit Save, `409 revision_conflict` banner preserving the local draft, soft archive and
  revision history/restore.
- Accessible dependency-free SVG/DOM graph canvas (no `@xyflow/react` dependency added; the
  package is not installed and a bounded SVG canvas keeps WebView/bundle size small): nodes
  drag/keyboard-move/add/delete/connect, multi-select, zoom/pan/fit, undo/redo, inspector for
  title/kind/text/acceptance criteria/structured dependency list with add select/remove/parent,
  and a bounded normalized-coordinate sketch editor (rectangle/ellipse/line/arrow/text shapes
  with plain labels and clamped 0..1 coordinate/geometry inputs).
- Markdown/description rendered as plain React text (no `dangerouslySetInnerHTML`, no raw HTML).
- Convert dialog: preview selected nodes (no writes), edit task/goal drafts, commit to Backlog
  tasks/goals idempotently, show linked tasks and open Hub via `onOpenTask`.
- Links/review panel: knowledge links visibly distinguish Proposed vs Active (linking/approving
  never activates knowledge), captures/rounds, broken-link degradation, add/remove; human review
  flow submit -> approve / request changes (feedback required) with immutable history.

## Mounting from the P6-01/P6-05 shell

`BriefModule` keeps P6-06 compatibility: when `api` is omitted the authenticated window renders
the original fail-closed placeholder (so existing shell tests stay green). To enable the live
workspace, the shell passes a `BriefApi` and an optional task-open callback:

```tsx
import {
  BriefModule,
  createBriefApi,
  createProxyBriefTransport,
} from "./modules/brief";

const briefApi = React.useMemo(
  () => createBriefApi(createProxyBriefTransport(apiClient)),
  [apiClient],
);

<BriefModule
  api={briefApi}
  authStatus={auth.phase}
  connection={briefConnectionState(connection)}
  project={selectedProject ? { id: selectedProject.id, name: selectedProject.name } : null}
  locale={locale}
  version="0.1.0"
  connectionSlot={moduleConnectionSlot}
  onBackToHub={() => openWindow("hub")}
  onOpenTask={(taskId) => openHubTask(taskId)}
/>
```

For non-Tauri/browser development `createFetchBriefTransport()` sends cookies + double-submit
`X-CSRF-Token` for mutations; tokens never enter URLs or localStorage. `onOpenTask` lets the shell
open the Hub task detail window after conversion.

## Tests

`apps/desktop/tests/p8_01_brief.test.tsx` covers list/create/open, graph editing/undo/zoom,
conversion preview/commit + Hub callback, markdown/sketch XSS escaping, Proposed/Active link
styles, broken links, review flow with required feedback, conflict banner, revision restore,
EN/CS catalogs, theme token classes and Esc dialog dismissal (fake API).
