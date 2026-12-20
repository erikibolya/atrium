# P10 Brief v2 — QA / UX review

Read-only review of branch `feat/brief-workspace-v2` at `881dff1`. No code, tests or git state changed.
Local Node is 20.11.1 (repo requires Node >=24.15), so Vitest/scripts could not be executed here; findings are
from static inspection of source, generated data pipeline and tests. No P0 found; 5 P1 and 10 P2 issues below.

## P1 — fix before relying on v2 for large/real briefs

1. **Server/MCP accept any workspace shape; malformed agent draft can crash the desktop renderer.**
   Evidence: `crates/atrium-core/src/brief.rs:1065-1081` and `crates/atrium-contracts/src/mcp.rs:1508-1526` only
   check `is_object()` + byte length; `apps/desktop/src/modules/brief/spec.ts:31-33,58` spreads
   `spec_nodes`/`screens` and reads `node.id` without `Array.isArray`/element checks. A workspace with
   `spec_nodes: {}` or `[null]` (allowed today via `atrium_brief_update_draft` or PATCH) throws during render.
   Fix: shared core validator for v2 shape (arrays, unique ids, parent/screen/edge refs, string fields, caps),
   desktop defensive filtering, 422 on PATCH/MCP; tests for malformed shape, dangling refs and duplicate ids.

2. **App-scoped variants drop every incoming cross-app link and leak sibling `app_key`s.**
   Evidence: `scripts/actijobs-scaffold/build-actijobs-v2.mjs:1428-1454` handles only `fromOwn && toOwn` and
   `fromOwn && !toOwn`; `!fromOwn && toOwn` (sibling page → this app, `xref → this app` target edge, …) is silently
   discarded. External nodes are created with the *target* app key (`:1440-1451`), so an Admin brief exposes
   Business/Public app-filter options (`BriefEnvironmentCatalog.tsx:172-183`) and counts them under other apps in
   `spec.ts:440`. Test `p10_brief_actijobs_data.test.ts:98-117` only checks "some external node exists".
   Fix: synthesize external source nodes for incoming edges too; keep target app in a separate field (or own
   `app_key` + tag); add test asserting a known incoming edge/node (e.g. Admin xref → Business `Události`) exists
   in the Business variant and that filter app options stay within own/cross apps.

3. **45 KiB cap accounting is wrong and unbounded fields can still exceed the limit.**
   Evidence: `wireframe.ts:490` compacts only while `bytes > 45*1024 - 64`, but `buildPrototypeSrcDoc` injects a
   184-byte CSP meta (`workspace.ts:125-151`), and `route`/`page_slug`/section `id` are never clamped
   (`wireframe.ts:83,363,390,479-493`). A page at 46,016–46,080 B passes `renderWireframeHtml` and export
   validation (`export-mockups.mjs:48-50`), yet `BriefMockupPreview.tsx:38-41` rejects the final `srcDoc` as
   "too large" and the Rust `atriumproto` cap rejects it; a hand-edited long `route` exceeds the cap even after
   all 3 shrink levels. Fix: reserve `TextEncoder().encode(PROTOTYPE_CSP_META).length`, clamp route/page_slug/ids,
   assert `buildPrototypeSrcDoc(html)` bytes <= 45 KiB after compaction; test a boundary fixture and long route.

4. **Virtualized catalog keyboard focus breaks on Home/End and long jumps.**
   Evidence: `BriefEnvironmentCatalog.tsx:291-301` calls `virtualizer.scrollToIndex` then immediately queries
   `[data-brief-catalog-index=N]` before React renders the new virtual rows. If the target row is not mounted
   (End jumps to row 2604, or arrow past overscan), `element` is null; focus stays on the old row (now
   `tabIndex=-1`) whose `rowIndex` closure is stale, so the next ArrowDown moves from the wrong index.
   Existing test (`p10_brief_catalog.test.tsx:539-583`) only uses 8 rows and never asserts `activeElement`.
   Fix: keep `pendingFocusId`, focus in a `useLayoutEffect` after rows render / via `scrollToIndex` settle;
   test 1,500-node End/Home then ArrowUp and assert `document.activeElement` is the selected row.

5. **Every edit in the environment deep-clones the full 2–3 MB workspace twice and re-renders derived data.**
   Evidence: `mutateWorkspace` clones whole workspace via JSON (`workspace.ts:31-38`); Catalog/DataModel call it
   per keystroke (`BriefEnvironmentCatalog.tsx:320-328`), then `applyWorkspaceChange` clones `content` again
   including workspace (`BriefModule.tsx:900-909`). Each keystroke rebuilds `specIndex`/`flattenSpecTree`/
   `specCoverage` (`Catalog.tsx:117,153-158,208`) and regenerates the wireframe HTML because `screens` objects get
   new identities (`BriefMockupPreview.tsx:55-58`, deps include `screen`). On the 2,605-node master this is
   visible typing lag and needless iframe/DOM churn. Fix: path-copy only the touched node/workspace branch
   (structural sharing for untouched `screens`/`spec_nodes`), skip `cloneContent` workspace re-clone in
   `applyWorkspaceChange`, memoize wireframe by stable screen id + relevant fields, defer search with
   `useDeferredValue`; add a render-count/reference-stability test (screens identity unchanged on node edit).

## P2 — data quality, UX and robustness gaps

6. **Master functional map has two roots: the „Zadání/platforma“ branch is outside the portfolio drill-down.**
   Evidence: `build-actijobs-v2.mjs:758-771` leaves `shelf-zadani` without `parent_id`; master re-parents only
   `admin/business/public-root` (`:1408-1414`). `spec.ts:235-236` focuses `rootIds[0]`, so root view shows only
   3 apps; `platform-root`, 26 cross-app integration nodes and the Zadání pages are only reachable by search or
   the second catalog root. Fix: parent `shelf-zadani` under `portfolio-root` for master (or add hierarchy edge);
   test master `rootIds` length 1 and root children include `shelf-zadani`.

7. **Node-level repository/Razor traceability is missing; mockup preview refs are not clickable.**
   Evidence: screens get curated route + `Razor:` ref (`build-actijobs-v2.mjs:576-592`), but page nodes carry
   only the BookStack ref (`:818`) and action/rule/state nodes only BookStack (`:862-868`). FlowMap inspector
   (`flowmapInspector.tsx:173,332-340`) and Catalog show only `node.source_refs`; `BriefMockupPreview.tsx:124-133`
   renders source refs as non-link badges (kind only). Users inspecting any step cannot open the repo/scaffold
   trace. Fix: copy curated route + Razor/scaffold refs onto page nodes and inherit the screen repo ref on child
   nodes, include screen refs in inspector, make preview badges/links clickable; test page node has `Razor:` ref.

8. **Per-step mockup highlight often falls back to an unrelated section; anchors and tests are too weak.**
   Evidence: unmapped candidates fall back to the first section (`build-actijobs-v2.mjs:838-847`); `act-N` ids
   repeat across action bar and every section (`wireframe.ts:162-171,196-203,391`), and `act-6/7` can be
   referenced (`:829-832`, `finalActions` up to 8) while the action bar renders only 6 (`wireframe.ts:385`).
   Validation only checks that *some* `data-atrium-highlight="true"` exists (`p10_brief_actijobs_data.test.ts:82-86`,
   `export-mockups.mjs:61-68`). Fix: unique anchors scoped by section, map `act-N` only when rendered, show "no
   specific element" instead of highlighting section 0; validate the highlighted element id/title matches the node.

9. **ER read-only search is disabled; large-model default hides the schema and clicks collapse everything.**
   Evidence: `erCanvas.tsx:623-631` passes `disabled={disabled}` to the search input (test `p10_brief_er.test.tsx:609-616`
   codifies it), unlike Catalog/FlowMap where read-only still allows search. With 40 ActiJobs entities,
   `BriefEnvironmentDataModel.tsx:52-54,69-78` starts with all entities collapsed + neighborhood-only focus, and
   `selectEntity` (`:119-130`) collapses every other entity on each selection. Renaming a column leaves relation
   `from_columns`/`to_columns` names stale (`:331-340,853-857`), losing FK markers/handles. Fix: keep search enabled
   when locked (update test), default expand the selected entity / offer clear focus toggle, don't bulk-collapse on
   inspector selection, update relation column refs on column rename; add tests.

10. **Schema, stats and doc inconsistencies.**
    Evidence: builder emits cardinality `many_to_one` (`build-actijobs-v2.mjs:1204`) and UI can save it
    (`er.ts:29-34`) while `BriefWorkspaceCardinality` omits it (`types.ts:307`) and legacy `cardinalityLabel`
    maps it to `one_to_many` (`workspace.ts:386-400`); overview badge counts `overview.sources.length` while the
    coverage card next to it counts deduped node/screen refs (`BriefEnvironmentOverview.tsx:89,171-174` vs
    `spec.ts:70-110,469`); `README.md:39` says 2,300 nodes while docs/P10 say 2,605; demo overview keeps all 29
    book sources although only 13 books are included (`build-demo-v2.mjs:72-78`). Fix: add `many_to_one` to the
    schema type/helpers or normalize direction, use one source metric everywhere, regenerate doc/demo stats;
    test exact generated counts and matching source count.

11. **Hardcoded English strings in v2 gallery and inspector despite CS locale.**
    Evidence: `BriefEnvironmentPrototypeGallery.tsx:371` ("No matching screens."), `:433` ("{n} linked"),
    `:603` ("Copy failed."), meta labels Summary/Layout/Route/States/Actions `:638-691`; `flowmapInspector.tsx:254-281`
    ("Actor", "Trigger", "Outcome", "Tags"). CS tests only use a v1 workspace (`p10_brief_workspace.test.tsx:933-957`)
    so v2 Czech UI is untested. Fix: add i18n keys and a CS v2 test asserting Czech gallery/inspector labels.

12. **Undo crosses modes; focus/selection go stale on revision reload.**
    Evidence: `BriefModule.tsx:808-830` records undo only in classic edits; workspace edits `:900-909` don't push
    undo, so classic edit → env edit → classic Undo silently restores the pre-env workspace. FlowMap/Catalog keep
    local `focusId`/`selectedId` (`BriefEnvironmentFlowMap.tsx:67-68`, `Catalog.tsx:122-124`); after
    `reloadLatest`/restore deletes the node, FlowMap falls back to first root with stale state (`spec.ts:234-236`)
    and Catalog shows "no selection" instead of selecting a valid node. Fix: clear or integrate undo on view/
    workspace change; reconcile selection/focus with index on workspace revision change; regression test reload
    with removed selected node.

13. **Large-workspace cap mismatches at MCP and DB boundaries.**
    Evidence: MCP response cap equals workspace cap (`crates/atrium-server/src/mcp/mod.rs:71-73` vs
    `brief.rs:38`), so an 8 MiB workspace plus envelope/brief fields/escaping exceeds the response and
    `atrium_brief_get` returns `internal_error` (`mcp/mod.rs:655-658`). Core validates compact
    `serde_json::to_vec` <= 8 MiB (`brief.rs:1072-1074`) while the DB checks `octet_length(workspace::text) <= 8388608`
    (`migrations/0041_brief_workspace_v2.sql:20-24,30-34`), and PostgreSQL `jsonb::text` adds spaces after `:`/`,`,
    so a near-cap workspace passes validation then fails the CHECK as a 500. Fix: response cap > workspace cap,
    reserve margin for jsonb text (or measure with `jsonb` format) and map check errors to validation; tests near
    cap for HTTP roundtrip and MCP `atrium_brief_get`.

14. **Remaining UX/checklist gaps and demo seed safety.**
    Evidence: map and catalog keep independent selection (no shared/deep link, `FlowMap.tsx:67-68`,
    `Catalog.tsx:122-124`); overview counters/subproject refs are not navigable (`Overview.tsx:131-142,413-420`);
    Sources tab is not searchable and has no linked-node/screen counts (`BriefEnvironmentAgents.tsx:93-151`);
    `scripts/brief-demo/seed.mjs:133-146` skips only `in_review`, so a rerun silently overwrites an approved demo
    brief and clears approval (seed-v2 correctly skips approved, `seed-v2.mjs:187-191`). Fix: lift selection to
    BriefEnvironment/deep-link, add source search/counts and clickable gaps, skip approved/archived in demo seed.

15. **Test gaps and isolation/flakiness risks.**
    Evidence: v2 components are tested only in isolated harnesses; `p10_brief_workspace.test.tsx` uses
    `schema_version: 1` fixtures (`:33-251`) so BriefModule save/conflict/reload/classic-toggle/locked is never
    exercised with v2 tabs/data. No tests for malformed workspace, incoming cross-app refs, node Razor refs,
    exact 45 KiB boundary, catalog End focus, or DB/MCP near-cap. `p10_brief_gallery.test.tsx:410-461,463-486`
    overwrites `navigator.clipboard`, `URL.createObjectURL`, `HTMLAnchorElement.prototype.click` and
    `document.execCommand` without restoring them, making later tests order-dependent. `p10_brief_actijobs_data.test.ts`
    rebuilds the whole model 4× and renders 299 screens × interactive nodes per test (with global 20 s timeout).
    Fix: add BriefModule v2 integration tests and boundary/malformed/incoming cases, build once in `beforeAll`
    with exact stats, restore global stubs in `afterEach`.
