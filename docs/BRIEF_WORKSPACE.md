# Atrium Brief Workspace — design proposal (P10)

Status: **Slice 1 implemented and deployed (mock/design validation)**. This document describes the
target briefing/prototyping environment in Atrium and the subset delivered in Slice 1.

Implemented now:

- migration `0040_brief_workspace.sql` adds bounded `workspace jsonb` to `brief_documents` and
  immutable `brief_revisions`;
- existing Brief `GET/PATCH` endpoints carry `workspace` (optimistic revision conflict, review
  read-only guard, revision snapshots and restore; 12 MiB JSON request cap, 8 MiB workspace cap;
  MCP request/response caps raised to 12 MiB / 8 MiB for full Brief v2 workspaces);
- MCP tools `atrium_brief_list`, `atrium_brief_get` and `atrium_brief_update_draft` (draft-only,
  expected revision, never approve/publish);
- Atrium Desktop Brief environment with seven sections (overview, steps, diagrams, data model,
  sandboxed prototype preview/editor, plan/waves, sources/activity/MCP reference) and a toggle back
  to the classic graph editor; briefs without workspace data still open in the classic editor;
- seeded mock project **ActiJobs – Briefing Demo (mock)** and read-only scaffold project
  **ActiJobs** (29 BookStack books / 299 pages summarized under four shelf steps, sources, three
  diagrams, ER model, clickable prototype, wave plan). Both projects have their loops paused and no
  tasks materialized.

Not implemented yet (next slices): background `brief.generate` / `brief.analyze_repo` jobs,
separate workspace/prototype REST routes, prototype upload to the artifact store, and progressive
wave materialization into real Atrium tasks. The UI exposes generation/materialization entry
points only as explanatory next-slice controls. Nothing in Slice 1 starts or modifies the ActiJobs
repository or processes its task queue.

## 1. Product goal

Atrium Brief becomes a project briefing and prototyping workspace, not only a graph editor:

- start a **new project** from a prompt → the Orchestrator (Aria) drafts the application
  structure, logical steps, diagrams, data model, static prototype and a phased task plan;
- **adopt an existing project** (repository) → read-only AI analysis drafts the current-state
  brief, diagrams, database model, clickable prototype and a gap/next-step plan; the repository
  is never modified during analysis;
- humans can edit, review, approve, regenerate and roll back every part of the brief;
- agents (Orchestrator / MCP clients) can read and draft updates through the internal API/MCP,
  but cannot silently approve or publish a brief;
- approved briefs materialise into real Atrium tasks in **progressive waves** so the autonomous
  loop can deliver the whole application.

## 2. Human UI (Atrium Desktop → Brief window)

The Brief window keeps its project/context header and becomes a sectioned workspace. Existing
brief documents without workspace data continue to open in the classic graph editor.

### 2.1 Project bar and entry modes

- Project selector, brief title/status/revision, Save, Review/Approve, revision history.
- **New project** wizard: project name/slug, prompt (vision, users, goals, constraints, tech
  stack), optional target repository settings. Creates a draft brief and requests an Aria
  authoring job.
- **Adopt existing project** wizard: project repository URL/branch (or existing project),
  optional focus prompt. Requests a read-only Aria repository-analysis job.
- **Mock/demo** mode: seeded workspace for UX tuning, clearly labelled `Demo / mock data`.

### 2.2 Sections

1. **Overview** — editable vision/summary, applications/modules, tech stack, constraints,
   generation source and provenance, completion/approval state, quick counts (steps, diagrams,
   entities, prototype screens, waves/tasks).
2. **Logical steps** — hierarchical tree grouped by application/module (overview → detail);
   each step has title, summary, detailed description, status (`todo`, `in_progress`, `done`,
   `needs_decision`), open questions and links to diagrams/screens/tasks. Human CRUD, reorder,
   move, add sub-step; filters/search.
3. **Flows & algorithms** — multiple diagrams of kind `application_flow`, `algorithm`,
   `state_machine`, `dependency`; interactive SVG/canvas with pan/zoom/fit, node selection,
   inspector, labelled edges, and a step-through playback for algorithms/state machines.
   Human can edit nodes/edges and add diagrams; Aria can draft/regenerate them.
4. **Data model** — ER diagram and table view: entities/tables, columns (type, nullable, PK, FK,
   unique, default), relations with cardinality; side panel to edit an entity, its columns or a
   relation; human add/remove/reorder; Aria can generate from prompt or migration/schema analysis.
5. **Prototype** — versioned clickable static HTML/CSS/JS prototype (no backend). Sandboxed
   preview iframe with desktop/mobile viewport, fullscreen/reload, screen map and source/HTML
   editing for manual fixes; prototype bytes live in the artifact store and are referenced from
   the brief workspace. Human can regenerate, replace or approve.
6. **Task plan / waves** — milestones → waves → task drafts (title, role, kind, priority,
   description, acceptance criteria, dependencies). States: `draft`, `approved`, `materialized`,
   `done`. Shows real linked tasks once materialised. Human approves/edits/materialises; the first
   wave is created on approval, the next wave becomes materialisable when the previous wave's
   tasks are closed (automatic or manual trigger).
7. **Sources & agents** — source inputs (prompt, repository/ref, optional external documentation
   links such as BookStack pages), generation/audit activity, and the API/MCP surface available
   to agents (human-readable reference).

## 3. Workspace data model

Workspace content is stored as bounded, validated JSON inside the existing brief document and
brief revision snapshots (`workspace jsonb` column added to `brief_documents` and
`brief_revisions`). Revisions, review/approval, optimistic concurrency, restore and archive apply
to the whole workspace. Existing `graph`/`sketches` stay for backward compatibility and as one
diagram source.

```text
BriefWorkspace
  schema_version
  mode: new_project | existing_project | mock
  overview: { summary, apps[], tech_stack[], constraints[], source_inputs[] }
  steps[]: { id, parent_id?, app_key?, title, summary, detail, status,
             open_questions[], diagram_ids[], screen_ids[] }
  diagrams[]: { id, title, kind: application_flow|algorithm|state_machine|dependency,
                description, nodes[{id,kind,title,text,x,y,group?}],
                edges[{id,from,to,kind,label}] }
  data_models[]: { id, title, description,
                   entities[{id,name,description,columns[{id,name,type,nullable,
                              primary_key,unique,default,notes}]}],
                   relations[{id,from_entity,from_columns[],to_entity,to_columns[],
                              cardinality: one_to_one|one_to_many|many_to_many,label}] }
  prototype?: { id, title, artifact_id, sha256, screens[{id,title,description}],
                notes, updated_at }
  plan?: { status, waves[{id,milestone_id,title,sequence}],
           milestones[{id,title,description,status,wave_ids[]}],
           tasks[{id,wave_id,title,description,role_key,kind,priority,
                  acceptance_criteria[],dependency_ids[],state,materialized_task_id?}] }
  activity[]: bounded generation/review log metadata (no secrets)
```

Validation limits (bounded like existing brief content): unique ids, reference integrity, plain
text only (no raw HTML except the isolated prototype field), max steps/diagrams/nodes/entities/
columns/tasks, max text lengths, max workspace JSON size (8 MiB for Brief v2). In Slice 1 the
self-contained prototype HTML lives bounded in `prototype.html` inside the workspace (local preview
limit 45 KiB). Atrium Desktop serves it from the read-only `atriumproto:` Tauri protocol into a
`sandbox="allow-scripts"` iframe (no `allow-same-origin`) with its own restrictive CSP
(`default-src 'none'; connect-src 'none'`, inline prototype scripts only); this avoids inheriting
Tauri's app-document CSP hash that blocks `srcdoc` inline scripts. Moving prototype bytes to the
P4-01 artifact store remains a Slice 2 target.

## 4. Internal API and MCP for agents

### 4.1 REST (additive to existing brief routes; Slice 1 uses the existing GET/PATCH routes)

- Existing `GET/PATCH /api/v1/projects/{project_id}/briefs/{brief_id}` now includes `workspace`
  (optimistic revision via `If-Match`/`expected_revision`; only draft/changes_requested editable;
  approved revisions immutable; approved baseline changes open a new revision).
- Planned for Slice 2+: `GET/PATCH /briefs/{brief_id}/workspace` convenience read/replace/patch
  section (same revision guard) for agents; the Slice 1 UI and MCP use the existing brief
  endpoints.
- `GET /briefs/{brief_id}/prototype` bounded sandboxed preview (or existing artifact preview via
  artifact id); `POST /briefs/{brief_id}/prototype` upload/attach artifact metadata.
- `POST /api/v1/projects/{project_id}/briefs/generate` — new-project draft from prompt (Aria job).
- `POST /api/v1/projects/{project_id}/briefs/{brief_id}/analyze-repo` — read-only existing-repo
  analysis (Aria job).
- `POST /api/v1/projects/{project_id}/briefs/{brief_id}/plan/materialize-wave` — idempotently
  materialise the next approved wave into real tasks using existing task/goal/dependency rules.
- `GET /api/v1/projects/{project_id}/briefs/{brief_id}/jobs` — bounded generation job status.

### 4.2 MCP tools (proposal)

- `atrium_brief_list`, `atrium_brief_get` — read brief workspace + revision/status, project
  visibility enforced (`project:read` / `task:read`).
- `atrium_brief_update_draft` — update workspace draft sections with expected revision and
  idempotency key; draft/changes_requested only; never approves, never touches approved
  revisions or tasks (`task:write` or dedicated `brief:write`).
- `atrium_brief_plan_propose` — append/replace draft wave tasks and dependencies only
  (`task:write`); materialisation stays a human/trusted action.
- MCP resources mirror `atrium://projects/{id}/briefs` and `atrium://briefs/{id}` for discovery;
  all agent output remains untrusted data and is audited/redacted.

## 5. Orchestration and progressive delivery

- Add a read-only **brief authoring worker job** (new worker command kind, for example
  `brief.generate` / `brief.analyze_repo`) executed by the Orchestrator/OpenCode with a strict
  JSON output contract and bounded prototype artifact upload. The server validates and writes a
  new brief draft revision; it never auto-approves.
- **New project** job prompt gets project name, prompt, constraints, available roles and toolchain
  evidence; returns overview, steps, diagrams, data model, prototype screens/HTML and wave plan.
- **Existing project** job gets a read-only snapshot of the project repository (configured
  `repository_url` + branch) and returns current-state brief/flow/ER/prototype plus gap plan; no
  repository writes.
- **Waves**: approval materialises only the first approved wave (goal/milestones + tasks with
  dependencies/acceptance criteria using `create_task_with_dependencies_in_tx`). When the last
  task of a wave reaches a closed status, the next approved wave becomes eligible; the server can
  materialise it automatically or the human can press "Materialize next wave". Aria can refine
  the next wave draft before materialisation if requested.
- Every generation/materialisation records events, audit, provenance (model/worker/run), and
  secret-redaction; failures are typed and never fabricate artifacts or tasks.

## 6.5 Brief Workspace v2 (implemented on `feat/brief-workspace-v2`)

The v2 slice turns the workspace into a source-driven functional map + mockup pipeline:

- **Library stack (ADR `docs/adr/P10-brief-visualization.md`)**: `@xyflow/react` 13 for the
  functional spider map, curated diagrams and ER canvas; `@dagrejs/dagre` 3 for deterministic
  focused layouts; `@tanstack/react-virtual` 3 for the virtualized catalog tree and screen gallery
  (handles 1,000+ nodes / 299 screens without mounting every row). React Flow / dagre / virtual
  bundles stay local (no CDN).
- **Workspace v2 fields** (backward compatible; legacy briefs without them keep the old UI):
  - `app_scope`, `spec_nodes[]` (`id, parent_id, app_key, kind, title, summary, detail, route,
    actor, trigger, outcome, status, source_refs[], screen_id, element_id, tags[], order`) and
    `spec_edges[]` (`id, from, to, kind, label`). Kinds: `portfolio`, `app`, `shelf`, `book`,
    `page`, `action`, `rule`, `state`, `api`, `integration`, `platform`, `external`.
  - `screens[]` of structured wireframe specs (`id, app_key, route, title, layout, sections[],
    actions[], states[], notes, source_refs[], image_refs[]`) with deterministic HTML rendered on
    demand by `apps/desktop/src/modules/brief/wireframe.ts`; no per-node HTML blobs duplicated in
    the workspace.
  - `wireframe_version`, `portfolio` links and `overview.open_questions` / `team_notes`; topology
    helper `apps/desktop/src/modules/brief/spec.ts` builds indexes, focus subgraphs, search,
    flattening and coverage.
- **Limits**: core workspace JSON cap 7 MiB (leaves headroom below the 8 MiB PostgreSQL jsonb
  CHECK raised by migration `0041_brief_workspace_v2.sql`), Brief HTTP body cap 12 MiB, MCP
  request/response caps 12 MiB / 10 MiB. Every generated screen/wireframe (including the injected
  CSP meta) stays under the 45 KiB `atriumproto:` sandbox cap; oversized pages are compacted
  deterministically. Interactive steps carry item/table-row anchors (`sec-N-item-M` / `sec-N-row-M`)
  where the source line matches a specific list/card/table element. Validated v2 shape: unique ids, parent/screen/edge references, string fields
  and node/edge/screen caps (422 on REST/MCP).
- **UI**: Overview with function/screen/action/rule/state/edge/cross-app coverage (100% of
  mockup-eligible nodes in ActiJobs), team/open-question panels and subproject cards; **Functional
  map** with bounded drill-down (portfolio → app → book → page → action/rule/state), breadcrumbs,
  search, filters, cross-app boundary nodes and linked mockup inspector; **Catalog** virtualized
  tree with editable detail and mockup; **Flows & algorithms**/curated diagrams on React Flow;
  **Data model** ER React Flow canvas with 46 entity cards (40 core + 6 lookup stub entities) / all 611 core EF columns + 6 stub PK columns (PK/FK/type
  markers), 60 cardinality edges, neighborhood scope for large models, search (also read-only),
  inspector/table editing and relation column refs kept in sync on rename; **Prototype** gallery for
  searchable 299 screens with preview/fullscreen/HTML code/copy/download; existing Plan and
  Sources/Agents tabs.
- **Source pipeline** (offline, deterministic, read-only against sources):
  - `scripts/actijobs-scaffold/bookstack-pages.json`: 4 shelves / 29 books / 299 pages / 1,393
    image references extracted through the logged-in browser session, including headings, lists,
    tables and links. `docs/BOOKSTACK_ACTIJOBS_MAP.md` + `bookstack-structure.json` capture the
    structured domain map, cross-app flows, state machines, open questions and older-screenshot
    navigation traps.
  - `scripts/actijobs-scaffold/repo-scaffold.json` + `repo-scaffold-summary.md`: 33 projects,
    54 controllers / 384 actions, 116 Razor pages, 129 components, 23 menus / 100 items, 40 EF
    entities / 611 columns, palette/typography/layout notes read from `D:\dev\ActiJobs`.
  - `build-actijobs-v2.mjs` builds master + Admin/Business/Public variants from those snapshots;
    `export-mockups.mjs` validates references/citations/size caps and can export per-screen and
    per-node static HTML files; `seed-v2.mjs` seeds the master project + three app subprojects
    with loops paused and zero tasks.
- **ActiJobs structure**: master project `ActiJobs` (`actijobs`) holds architecture/cross-app
  brief (2,640 nodes: 299 screens/pages, 1,345 actions, 205 rules, 257 states, 58 integration
  nodes, 32 platform projects, 384 API actions; 777 edges (all 615 unique BookStack page-to-page links), 84 cross-app edges including 26 curated
  integration-flow nodes, 46 entities (40 core + 6 lookup stubs), 70 relations, 17 plan tasks); independent subprojects
  `actijobs-admin` (1,008 nodes / 114 screens, 7 app tasks), `actijobs-business` (1,179 / 128,
  6 tasks), `actijobs-public` (469 / 52, 6 tasks)
  each have their own default team, paused loop, app-scoped brief with external cross-app
  reference nodes, app-scoped plan waves and the shared ER model. Mock demo
  `actijobs-briefing-demo` gets a curated 104-screen / 1,241-node subset.

Honest limitations of v2: BookStack page text is parsed structurally and representative
screenshots were inspected for shell/layout alignment, but all 1,393 images were not OCR'd; mockup
content is a static wireframe from source text (five pages with BookStack tables render real
HTML tables with headers/rows; sample rows are explicitly labelled when the page has no concrete data); 268 of 299 screens are mapped to actual Razor routes/paths from the repo
scaffold (`/hledani`, `/tikety`, `/nabidky/...`, `/ucet/...`) and the remaining 31 keep synthetic
`/app/book/page` identities; AI generation/analyze jobs, artifact-store prototype storage and
progressive wave materialisation remain later slices. No ActiJobs tasks were created or processed.

## 6. Mock project and first implementation slice

Create a seeded project **"ActiJobs – Briefing Demo"** (loop stopped, no runs, clearly marked
Mock/Demo) using real API/DB structures, with synthetic data inspired by the ActiJobs shelves:

- overview: three apps (ActiJobs.Business, ActiJobs.Public, ActiJobs.Admin), .NET + Blazor hybrid
  server/WASM, Postgres, shared Au.Net/Au.Net.UI, localization/identity notes;
- logical steps: registration/login, job search, job detail/response, business listing wizard,
  company verification/ticketing, admin moderation, billing/orders/invoices, settings/localization
  with open questions/statuses;
- diagrams: application flow across the three apps, registration/verification state machine,
  listing approval algorithm;
- data model: Companies, Users, JobListings, Applications, Orders, Invoices, Tickets, Services,
  Currencies/Banks with columns, keys and relations;
- clickable prototype: self-contained Czech HTML/CSS/JS screens (home/search, job detail,
  registration, business dashboard) with local navigation and mock data;
- task plan: milestones M0 foundations → M1 Public MVP → M2 Business portal → M3 Admin; first
  wave materialised/ready, next waves planned.

Implementation order:

1. **Slice 1 (mock/design validation)**: workspace schema + migration + REST/MCP read/draft
   update; new Brief workspace UI with the seeded ActiJobs demo project; human editing for
   steps/diagrams/data model/prototype/plan; no destructive ActiJobs work and no generation job
   yet (generation actions visible as next-phase entry points).
2. **Slice 2**: Aria brief-authoring job for new projects + prototype artifact generation.
3. **Slice 3**: read-only existing-repository analysis/onboarding.
4. **Slice 4**: progressive wave materialisation linked to the autonomous loop.
5. Only after the environment is tuned: import/process the real ActiJobs project.
