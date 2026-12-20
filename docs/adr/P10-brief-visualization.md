# ADR P10 — Brief visualization and mockup linkage

- **Status:** Accepted for P10 implementation (revisit triggers below)
- **Date:** 2026-12-20
- **Scope:** Atrium Brief functional "spider" map, curated diagrams, ER diagram, wireframe-to-node linkage.
- **Baseline checked:** `@xyflow/react` 13.1.0, `@dagrejs/dagre` 3.1.5, `@tanstack/react-virtual` 3.15.4 installed in `apps/desktop`; React 19.3.1; Tauri v2. External versions/links verified 2026-12-20 unless marked uncertain.

## Context

- Brief v1 uses a hand-rolled SVG canvas (`BriefEnvironmentDiagrams.tsx`) and a fixed two-column ER grid (`BriefEnvironmentDataModel.tsx`). Both are adequate for small fixtures and weak for exploration, larger diagrams, or inspection.
- P10 (`docs/tasks/P10.md`) adds v2 `spec_nodes`/`spec_edges`, 1,000+ function/action/screen items, linked static wireframes and a richer ER model. `docs/ADR.md` ADR-011 already names `@xyflow/react` for Brief graphs.
- Constraints: offline/local-first; React 19 + TypeScript + Tailwind 4 + Atrium tokens; no CDN or network assets; mockup HTML must stay in the existing `atriumproto:` iframe pipeline (`apps/desktop/src-tauri/src/prototype.rs`): 45 KiB decoded cap, strict `default-src 'none'`/`connect-src 'none'` CSP, `sandbox="allow-scripts"` without `allow-same-origin`.
- The target is an interactive briefing tool with traceability, not a general-purpose diagram editor: maps and ER are mostly inspected, filtered and selected; edits are deliberate and revision-guarded.

## Decision

1. **Graph/UI:** `@xyflow/react` 13.1.0 is the single canvas runtime for the functional spider map, curated diagrams and the ER diagram, using Atrium-styled custom React nodes/edges behind one shared `GraphCanvas` wrapper.
2. **Layout:** `@dagrejs/dagre` 3.1.5 is the only auto-layout engine for now, applied to bounded focus subgraphs and ER entities. Layout is pure, deterministic and cached outside render.
3. **Large hierarchies:** `@tanstack/react-virtual` 3.15.4 virtualizes the full functional catalog/tree and prototype gallery. The graph never renders all 1,000+ items at once; it renders a focused, budgeted slice driven by drill-down or search selection.
4. **ER and mockups:** implement ER cards, cardinality edges, inspectors and wireframe linkage against the typed v2 workspace model. A node's mockup is resolved deterministically from its linked screen + element anchor, not stored as a duplicated per-node HTML blob.
5. **Deferred:** ELKjs, libavoid-js, react-arborist, Cytoscape.js and AntV X6 are not adopted in this phase. Mermaid is an optional export format only.

## Options compared

### Graph / flow libraries

| Option (license) | Strengths and evidence | Why not primary |
|---|---|---|
| **React Flow** `@xyflow/react` (MIT) [RF-docs][RF-examples][RF-v13] | React-native DOM/SVG nodes; built-in pan/zoom/controls/minimap; keyboard and ARIA support; hooks; `onlyRenderVisibleElements` viewport culling (default off; docs note overhead). Free examples: Dagre Tree, Elkjs Tree/Multiple Handles, Custom Nodes, Edge Markers, Sub Flows, Stress Test; Workflow Editor template (ELKjs); Database Schema Node UI. Production users include ChartDB (React Flow ER canvas) and Langflow (`@xyflow/react` + elkjs). React 19 supported; v13 is React Compiler-compiled. | DOM-based: rich custom cards are excellent at tens of nodes, not at rendering thousands simultaneously. Must impose focus budgets. Some attractive examples (Expand and Collapse, Auto Layout, Edge Routing/libavoid) are xyflow **Pro**-licensed, not OSS. |
| **Cytoscape.js** (MIT) [Cyto] | Purpose-built graph theory/network library; canvas-first rendering; selectors/graph algorithms; many layouts via extensions including Dagre and ELK. Strong for large network/force exploration. | Rich React cards, Tailwind styling, per-column handles and accessible DOM nodes would be bespoke; graph model is separate from React. No Atrium benchmark; poor fit for inspector/mockup-centric UX (assessment, not measured). |
| **AntV X6** (MIT) [X6] | Mature HTML/SVG graph editor; React nodes via `@antv/x6-react-shape`; virtual-rendering showcase renders 1,000 nodes; built-in editing plugins; lists ER diagrams among supported scenarios and ships tree examples. | Capable fallback, but duplicates React Flow's role with a second graph API/runtime and less direct alignment with our React/Tailwind UI. Not benchmarked in Atrium (uncertain). |
| **Mermaid** (MIT) [Mermaid] | Text-to-SVG diagrams; ER crow's-foot syntax with attributes; dagre or ELK layout; convenient for export/documentation. | Static SVG output with no app-grade drill-down, node inspector, editing, per-field handles or mockup linkage. Keep only as optional export. |
| **D3** (ISC) [D3] | Low-level hierarchy/force/zoom primitives; maximum control; `d3-hierarchy`/`d3-force` are good specialist tools. | We would rebuild pan/zoom, edges, cards, selection, keyboard access and React integration. `d3-hierarchy` requires a single root and uniform node sizing (per React Flow layout guide). |

### Layout and edge routing

| Option (license) | Assessment | Decision |
|---|---|---|
| **dagre** `@dagrejs/dagre` (MIT) [Dagre] | Synchronous, compact and installed; good layered tree/DAG layouts with `rankdir`, `nodesep`, `ranksep`. React Flow's guide notes dagre favours speed over optimal layouts, has no edge routing, and has an open sub-flow/external-edge limitation (#238). React Flow's comparison table lists ≈40 KB vs ≈1.46 MB for ELK (docs figure, not our build). | **Chosen.** Sufficient for bounded focus graphs and initial ER placement. Implement stable ordering and deterministic tests. |
| **ELKjs** (EPL-2.0 OR GPL-3.0-or-later) [ELK] | Layered/mrtree/stress/etc.; ports, orthogonal routing, compound graphs; async API and Web Workers; much larger bundle and option surface. | **Deferred.** Trigger: real ER/focus diagrams show unacceptable dagre crossings or rank quality, and the team accepts the bundle/licence/API cost. |
| **libavoid-js** (LGPL-2.1-or-later) [libavoid] | libavoid C++ router compiled to WASM; obstacle-avoiding orthogonal/polyline connectors with incremental rerouting; it positions edges, not nodes. React Flow's Pro Edge Routing example uses it. Adds WASM asset, licence review, manual `.delete()` lifecycle and app-CSP `'wasm-unsafe-eval'`. | **Deferred.** Trigger: edge/node overlap blocks ER readability after column-handle ordering and smooth-step edges; revisit licence and CSP first. |

### ER diagram patterns and libraries

- **Chosen pattern:** custom entity/table nodes with header + column rows, per-column source/target handles, collapsed variant (header + counts), and custom relationship edges using `getSmoothStepPath` with crow's-foot markers and labels. This is the ChartDB pattern (`@xyflow/react`, per-field handles, custom relationship edge, cardinality markers) and the React Flow UI Database Schema Node pattern [ChartDB][RF-examples].
- **DrawDB** (AGPL-3.0) is a local-first React/Dexie ERD editor with a custom canvas; its package currently has no `@xyflow/react` and `layout.js` offers Dagre and lazy-loaded ELK layouts [DrawDB]. Use it as a UX/layout-engine reference only, not as a React Flow example.
- **dbdiagram.io / DBML** (commercial service; public DBML spec) uses schema-as-text + auto layout [DBML]. Keep optional DBML/SQL/Mermaid export/import in mind; do not make a text DSL the editing source of truth.
- Small standalone React ERD components (e.g. `react-erd`, `sqlite-erd`) exist, but were not audited or benchmarked and own the schema/rendering model; not selected (uncertain/low-confidence comparison).
- No official ER or family-tree example appears in the React Flow examples index checked 2026-12-20; ER reference is Database Schema Node + ChartDB. A family-tree-like view maps to the same expand/collapse + layered-layout pattern.
- **Licence guard:** ChartDB and DrawDB are AGPL-3.0. Do not copy their source into this MIT repository; reimplement patterns using public APIs and our own components.

### Tree virtualization

| Option (license) | Strengths | Trade-off / decision |
|---|---|---|
| **`@tanstack/react-virtual`** (MIT, 3.15.4) [Virtual] | Headless, small, React 19 peer-compatible, already installed; dynamic measurement; works for catalog rows and prototype gallery. | No tree component: we flatten visible rows and implement `role="tree"`/`treeitem`, `aria-expanded`, roving focus, search and keyboard handling ourselves. **Chosen.** |
| **react-arborist** (MIT, 5.3.0) [Arborist] | Complete virtualized tree: built-in keyboard navigation, ARIA, filtering, selection, drag/drop via `@dnd-kit/core`, backed by `react-window`. | Adds `react-window`/`redux`/DnD runtime model and a less flexible virtualization layer than our own rows. Revisit only if drag-reparenting becomes a core Brief workflow. |

## Rationale

- React Flow fits the actual product: React 19 components, Tailwind/tokens, rich clickable cards, inspector linkage and DOM-testable text; it avoids building a second rendering framework and matches ADR-011.
- Dagre + bounded focus sets keep layout synchronous, local, deterministic and cheap; ELK/libavoid costs are not justified by current ER sizes or unknown quality gains (no Atrium benchmark yet).
- Virtualizing the complete catalog gives every one of the 1,000+ nodes a fast, keyboard-reachable path without asking a DOM graph canvas to stay performant at full size.
- Reusing the typed workspace plus one deterministic wireframe generator keeps board/map/tree/gallery/mockup mutually consistent and offline-safe.

## Performance approach for 1,000+ items

- **One source of truth, derived indexes:** build `specIndex` (byId, childrenByParent, incoming/outgoing edges, search/filter indexes, link resolution) once per workspace revision with pure helpers and `useMemo`. Views never mutate or invent graph state.
- **Aggregate → focus → inspect:** overview shows application/module/book-level aggregate nodes with counts; selecting/drilling replaces the focus set (typically selected node + bounded descendants/neighbours, aggregated boundary edges with counts). Target budget: **≤ ~80 visible nodes and ≤ ~120 edges per canvas**; this is an engineering starting budget, not a measured React Flow limit — tune with P10-26 measurements. Never silently drop items: show "+N more" / drill-down affordances.
- **Search/select reveals focus:** global search and filters operate on the full virtualized catalog; choosing a result sets the focus root and selects the node. Back/up breadcrumbs restore cached parent focus sets.
- **Virtualized catalog and gallery:** flatten only expanded+visible nodes; fixed 28–32 px rows, overscan ~8, stable `getItemKey`, `useDeferredValue`/memoized filtering for search. The synthetic 1,500-node test must assert bounded rendered row count and responsive selection.
- **React Flow hygiene:** module-level `nodeTypes`/`edgeTypes`, memoized node components, stable callbacks, no inspector subscriptions to the whole node array, explicit `width`/`height` on each node, lightweight cards (no heavy shadows/animations), read-only mode with `nodesDraggable={false}`/`nodesConnectable={false}`. Do not use `onlyRenderVisibleElements` as the primary scaling mechanism; the API docs warn it adds overhead. Profile it only after focus budgets are in place.
- **Layout caching:** key by (section content revision/hash, focus key, expanded ids, direction, layout version, node-size signature); store positions in a bounded LRU (e.g. 32 entries) cleared on workspace replace/restore. Use a fresh dagre graph per run and sort node/edge insertion deterministically. Compute layout only when these inputs change, never on pan/zoom/selection; do not persist automatic positions (persist only explicit user drag overrides in edit mode, if supported).
- **ER scaling:** same budget; when entities exceed the budget, show relation-neighbourhood/filtered entities or grouped schemas and keep the complete table view as the exhaustive representation.
- **One preview at a time:** mount at most one mockup iframe (the selected inspector/gallery item), lazy on visibility, unmount when closed, key reloads by HTML hash; never render 1,000 iframes.

## Accessibility

- Enable React Flow's built-in focusability and keep its keyboard model: Tab across nodes/edges, Enter/Space select, Escape clear, arrow-key movement when editable, automatic pan-to-focused-node. Localize `ariaLabelConfig` (EN/CS) and give every node a meaningful `aria-label`/`aria-roledescription` (kind, title, status, child count). Do not put `ariaRole: 'button'` on a wrapper containing nested buttons.
- Provide the virtualized catalog/tree as the primary complete keyboard path: `role="tree"`, `role="treeitem"`, `aria-level`, `aria-expanded`, `aria-selected`, roving tabindex, type-ahead or search, arrow/Home/End/Enter handling. Map and catalog share one `selectedNodeId`.
- Inspector, source links, ER table view and mockup fallback are real DOM controls with visible focus rings and accessible names. Preserve focus when switching map ↔ catalog ↔ inspector; announce selection/focus changes; respect reduced motion and token contrast (no raw colors).
- Mockup iframe gets a descriptive `title`; provide a text summary beside it (route, trigger, fields, actions, source refs) because the opaque-origin iframe prevents the parent from reading or controlling its DOM.

## Testing (Vitest + jsdom)

- **Pure/unit tests:** `specIndex`/flattening/filters, focus-subgraph builder and aggregation counts, dagre layout determinism + finite in-bounds coordinates + collapse/expand size changes, ER cardinality marker mapping, mockup resolution and missing-link warnings, wireframe generator determinism/highlight injection/byte cap (including 45 KiB boundary), cache-key invalidation.
- **React Flow in jsdom:** port React Flow's documented test shim into test setup (`ResizeObserver`, `DOMMatrixReadOnly`, `SVGElement.getBBox`, `offsetWidth/Height`), render inside a fixed-size container, disable `d3-drag` (`nodesDraggable={false}`, `panOnDrag={false}`), `waitFor` edges, and assert custom node/edge text, `aria-label`s and `data-*` hooks. Test drill-down clicks, inspector sync, virtualized row counts with 1,500 synthetic nodes, and iframe `sandbox="allow-scripts"` + `src` protocol + >45 KiB warning.
- **Browser-level checks:** React Flow's testing guide recommends Cypress/Playwright because nodes/edges rely on real DOM measurement. Atrium currently has no Playwright suite (only jsdom/Vitest in `apps/desktop/package.json`); jsdom cannot prove pan/zoom geometry or pixels. Add/execute a real WebView2/CDP smoke (or browser e2e) for measurement, pan/zoom, fit view, drill-down and prototype rendering before release; track as a P10-26/P10-30 gate.

## Tauri / WebView2 constraints

- Tauri uses Chromium-based Edge WebView2 on Windows (Evergreen, auto-updating; the installer currently uses `downloadBootstrapper`), WKWebView on macOS and WebKitGTK on Linux [Tauri]. Modern DOM/SVG APIs needed here are available; avoid Blink-only APIs for portability. npm metadata confirms React 19 peer compatibility for `@xyflow/react` 13.1.0 and `@tanstack/react-virtual` 3.15.4.
- App CSP in `apps/desktop/src-tauri/tauri.conf.json` already allows inline styles (`style-src 'self' 'unsafe-inline'`, needed for React Flow transforms), `script-src 'self'`, and frames from `atriumproto:` / `http://atriumproto.localhost`. Do not loosen app script CSP for this phase; libavoid-js would require `'wasm-unsafe-eval'` and a bundled WASM asset [Tauri].
- Mockup iframe stays `sandbox="allow-scripts"` with prototype.rs's own strict CSP and 45 KiB decoded limit; it has an opaque origin, so the parent cannot inspect or restyle its DOM. Bake the active element/action highlight and state into the generated HTML before calling `buildPrototypeFrameUrl` (`http://atriumproto.localhost` on Windows/Android, `atriumproto://localhost` elsewhere); do not depend on parent DOM access or postMessage.
- Keep everything bundled/local: no remote fonts, scripts, images or CDN assets in graphs, generator or mockups. `atriumproto` already enforces `connect-src 'none'`; the existing Rust tests for protocol bounds/CSP must stay green.

## Implementation guidance

- **Proposed module boundaries** (under `apps/desktop/src/modules/brief/`; exact v2 JSON keys are P10-05's job):
  - `spec/` — types + pure `specIndex`, flatten/filter, focus-subgraph selector, coverage/link validation.
  - `graph/` — generic `GraphCanvas` (React Flow wrapper, toolbar/controls/minimap/background, empty/error states, test hooks), `FunctionalSpider`, shared layout/cache helpers, module-level node/edge registries.
  - `er/` — `ErCanvas`, memoized `ErEntityNode`, `ErRelationEdge`, ER view-model/layout/cardinality helpers, inspector editing shared with table view.
  - `mockup/` — deterministic `renderWireframe(screen, { highlightElementId, state })`, URL builder reuse, `MockupPreview`, gallery; keep the Rust protocol untouched.
  - `BriefEnvironment` owns selection and drill-down path (serializable/deep-linkable) and passes data + revision-guarded `onChange` callbacks; map, catalog tree, inspector and mockup stay synchronized. No new global state library.
- **Required linkage fields/capabilities:** each spec node has kind/title/status/source refs, optional `screen_id` + `element_id` (and optional state), plus typed edges. Screens own compact layout/wireframe specs; resolve node → screen → highlighted element. Missing links show an explicit "no mockup linked" warning and reduce coverage; never substitute a different screen silently.
- **Wireframe generation:** one deterministic, self-contained HTML/CSS/JS generator with `data-atrium-el` anchors, static-wireframe banner and source-citation footer; inline only, no external assets. Measure final bytes including injected highlight/banner; reject/compact before the 45 KiB cap. Store screen specs (or one HTML per screen), not N duplicated node copies; per-node static export calls the same generator with its highlight.
- **ER cards/edges:** entity height = header + visible rows × fixed row height + padding (collapsed = header + counts) so dagre gets explicit sizes. Source handles on FK columns, target handles on referenced PK columns; `ErRelationEdge` draws orthogonal/rounded `getSmoothStepPath` with SVG crow's-foot/one markers at the correct ends, column/cardinality label via `EdgeLabelRenderer`, `<title>`/aria-label and a selected state. Prefer explicit endpoint cardinalities in v2; if only v1 `one_to_many` etc. exists, derive labels conservatively (do not guess nullability). Re-layout on entity collapse/expand; table view remains the editable accessible fallback.
- **Focus/navigation:** clicking an aggregate node drills in; clicking a leaf selects it and opens the inspector; selecting in tree/search/map updates the same selection and reveals it in the graph. Inspector shows title/kind/status, parent/children, incoming/outgoing links (click to navigate), source references, linked screen + highlight target, and the single mockup preview.
- **Editing/persistence:** edits go through existing workspace mutation/save/revision flow; map/ER edit controls disable in read-only/review states. Dragging nodes in read-only maps is off; if manual layout editing is added, persist explicit overrides and offer "re-layout".

## Risks, constraints and revisit triggers

- **React Flow node-count risk:** DOM graphs degrade with rich nodes at high counts; mitigations are budgets, aggregation, caching and virtualized catalog. P10-26 must measure the budget in real WebView2; the ≤80/≤120 figure is unvalidated until then.
- **Layout-quality risk:** dagre ignores per-column port ordering and edge obstacles; ER edges may cross. Trigger for ELKjs (ports/orthogonal routing) or libavoid-js (routing pass) only after real-model evaluation; check licence/CSP/bundle impact.
- **iframe cap risk:** 45 KiB is tight for rich wireframes; generator discipline and final-byte tests are mandatory. The Rust protocol limit is authoritative; client checks are UX only.
- **Example/licence risk:** do not copy xyflow Pro examples (Expand and Collapse, Auto Layout, Edge Routing) or AGPL ChartDB/DrawDB code; use free examples and own implementations. Verify dependencies/licences before adding any new package.
- **Revisit triggers:** user testing shows dagre layout quality is blocking; drag-reparenting of large trees becomes core (react-arborist); a need arises for very large network/force views (Cytoscape); or mockups outgrow inline HTML and move to the artifact store (separate ADR).

## References

- [RF-docs] React Flow docs: API (incl. `onlyRenderVisibleElements`) https://reactflow.dev/api-reference/react-flow · performance https://reactflow.dev/learn/advanced-use/performance · testing https://reactflow.dev/learn/advanced-use/testing · accessibility https://reactflow.dev/learn/advanced-use/accessibility · layouting https://reactflow.dev/learn/layouting/layouting
- [RF-examples] React Flow examples & UI: Dagre Tree https://reactflow.dev/examples/layout/dagre · ELK https://reactflow.dev/examples/layout/elkjs · ELK handles https://reactflow.dev/examples/layout/elkjs-multiple-handles · Expand/Collapse (Pro) https://reactflow.dev/examples/layout/expand-collapse · Auto Layout (Pro) https://reactflow.dev/examples/layout/auto-layout · Edge Routing (Pro) https://reactflow.dev/examples/edges/edge-routing · Custom Nodes https://reactflow.dev/examples/nodes/custom-node · Edge Markers https://reactflow.dev/examples/edges/markers · Sub Flows https://reactflow.dev/examples/grouping/sub-flows · Stress Test https://reactflow.dev/examples/nodes/stress · Workflow Editor https://reactflow.dev/ui/templates/workflow-editor · Database Schema Node https://reactflow.dev/ui/components/database-schema-node
- [RF-v13] React Flow 13 release https://xyflow.com/blog/react-flow-13-major-release · npm @xyflow/react 13.1.0 https://www.npmjs.com/package/@xyflow/react/v/13.1.0
- [Cyto] Cytoscape.js https://js.cytoscape.org/ (layout extensions https://js.cytoscape.org/#extensions/layouts)
- [X6] AntV X6 https://x6.antv.antgroup.com/en · React nodes https://x6.antv.antgroup.com/en/tutorial/intermediate/react · virtual rendering https://x6.antv.antgroup.com/en/examples/showcase/practices/virtualrender
- [Mermaid] ER syntax https://mermaid.js.org/syntax/entityRelationshipDiagram.html · layouts https://mermaid.js.org/config/layouts.html
- [D3] https://d3js.org/ · d3-hierarchy https://d3js.org/d3-hierarchy · d3-force https://d3js.org/d3-force
- [Dagre] https://github.com/dagrejs/dagre · [ELK] https://github.com/kieler/elkjs · [libavoid] https://github.com/Aksem/libavoid-js and https://www.adaptagrams.org/documentation/libavoid.html
- [ChartDB] https://github.com/chartdb/chartdb · canvas https://github.com/chartdb/chartdb/blob/main/src/pages/editor-page/canvas/canvas.tsx · relationship edge https://github.com/chartdb/chartdb/blob/main/src/pages/editor-page/canvas/relationship-edge/relationship-edge.tsx · package.json https://github.com/chartdb/chartdb/blob/main/package.json
- [DrawDB] https://github.com/drawdb-io/drawdb · layout engines https://github.com/drawdb-io/drawdb/blob/main/src/utils/layout.js
- [DBML] dbdiagram https://dbdiagram.io/home · DBML docs https://dbml.dbdiagram.io/docs/
- [Langflow] https://github.com/langflow-ai/langflow/blob/main/src/frontend/package.json
- [Virtual] TanStack Virtual https://tanstack.com/virtual/latest/docs/introduction · [Arborist] https://github.com/jameskerr/react-arborist
- [Tauri] Webview versions https://v2.tauri.app/reference/webview-versions/ · CSP https://v2.tauri.app/security/csp/
- Local: `apps/desktop/src-tauri/src/prototype.rs`, `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/src/modules/brief/workspace.ts`, `docs/tasks/P10.md`, `docs/ADR.md` (ADR-011).
