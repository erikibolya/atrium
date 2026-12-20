# ActiJobs Brief v2 scaffold pipeline

Offline, deterministic pipeline that turns the ActiJobs BookStack assignment and the read-only
repository scaffold into Atrium Brief Workspace v2 data (master portfolio brief + app-scoped
Admin/Business/Public briefs + mock demonstration brief) and static HTML mockups.

## Inputs

| File | What it is |
| --- | --- |
| `bookstack-pages.json` | Normalized snapshot of 4 shelves / 29 books / 299 BookStack pages (headings, lists, tables, links, image references, text), extracted through the logged-in browser session. |
| `bookstack-structure.json` | Machine-friendly domain map: per-book/page hints, 26 curated cross-app flows with citations/gaps, 53 open questions/contradictions. |
| `repo-scaffold.json` | Read-only scaffold of `D:\dev\ActiJobs`: 33 projects, 54 controllers / 384 actions, 116 Razor pages, 129 components, 23 menus / 100 items, 40 core EF entities / 611 columns + 6 lookup stub entities, 70 relations, design tokens/layout notes. |
| `repo-scaffold-summary.md` | Human-readable summary of the repository scaffold. |
| `../../docs/BOOKSTACK_ACTIJOBS_MAP.md` | Czech domain map of the BookStack assignment, screenshot observations and cross-app flows. |

The repository `D:\dev\ActiJobs` is never modified by this pipeline.

## Pipeline

```bash
# 1. Build and validate master + app variants, print counts (no writes)
node scripts/actijobs-scaffold/build-actijobs-v2.mjs

# 2. Validate references/citations/HTML caps and optionally export static HTML
node scripts/actijobs-scaffold/export-mockups.mjs
node scripts/actijobs-scaffold/export-mockups.mjs --out C:/temp/actijobs-mockups
#    -> screens/<screen-id>.html (299 screens)
#    -> nodes/<node-id>.html   (one highlighted HTML per page/action/rule/state node)
#    -> index.json             (mapping node -> screen -> file)

# 3. Seed production/local Atrium (idempotent; pauses loops; creates no tasks)
ATRIUM_URL=https://atrium.ibolya.cz ATRIUM_EMAIL=admin@ibolya.cz \
ATRIUM_PASSWORD_FILE=... node scripts/actijobs-scaffold/seed.mjs   # delegates to seed-v2.mjs
```

What seeding creates:

- `ActiJobs` (`actijobs`) — master brief "architektura a integrace" with the complete 2,640-node
  functional map (299 screens, 777 edges incl. all 615 unique page links, 84 cross-app links, 46-entity ER model = 40 core + 6 lookup stubs, 70 relations, 17-task plan).
- `ActiJobs Admin` / `actijobs-admin` — 114 screens, 1,008 nodes; own default team, paused loop.
- `ActiJobs Business` / `actijobs-business` — 128 screens, 1,179 nodes; own default team, paused loop.
- `ActiJobs Public` / `actijobs-public` — 52 screens, 469 nodes; own default team, paused loop.
- App briefs include external cross-app reference nodes and app-scoped plan waves (discovery +
  app waves); integration/release wave lives in the master brief.
- `scripts/brief-demo/seed.mjs` seeds the mock project from a curated 104-screen subset built by
  `scripts/brief-demo/build-demo-v2.mjs`.

Loops for all ActiJobs projects stay `paused`; no tasks are materialised or queued.

## How mockups are generated

`apps/desktop/src/modules/brief/wireframe.ts` is the single deterministic HTML/CSS/JS generator.
It is imported both by Atrium Desktop (Vite) and by the Node scripts above (Node 24 strip-types).
It renders a self-contained wireframe with:

- app-specific shell: Admin teal left menu, Business header + membership strip, Public header and
  footer, Public home/detail/search/auth layouts, Admin settings/dashboard/list/detail/form/modal;
- the actual BookStack page title, summary, headings, lists, actions, states and source references;
- deterministic static JS hooks (`data-action`, `data-tab`, `data-filter`, toast) and a highlight
  anchor (`data-atrium-highlight`) for the selected action/rule/state node;
- structured BookStack tables are rendered as real HTML tables (headers/rows, bounded and
  escaped); a strict 45 KiB cap: oversized pages are compacted deterministically before insertion
  into the `atriumproto:` sandbox preview protocol.

Screens store compact specs (`screens[]` in workspace JSON), not N duplicated HTML blobs. The
browser renders HTML on demand for the selected screen/node; the export script writes the same HTML
to files for offline review.

## Known limitations / extension notes

- Page text is parsed generically; all 1,393 BookStack image references are preserved for
  traceability, but representative screenshots (shells/layouts) were inspected manually rather than
  OCR'ing every image.
- Some BookStack pages are placeholders (`služby/*`, `Homepage admina`, etc.); the generator marks
  them `needs_decision` / `partial` and uses a clearly labelled sample layout block when the page
  has no concrete block structure.
- 268 of 299 screens map to actual Razor routes/paths from `repo-scaffold.json` (54 distinct
  routes) and carry a `Razor: <path>` source ref; the remaining 31 (mostly placeholders or
  cross-app Zadaní) keep synthetic `/app/book/page` scaffold identities.
- Cross-app flows come from `bookstack-structure.json`; missing target pages are skipped and the
  export validation will fail on dangling references.
- Generation/analyze jobs, artifact-store prototype storage and wave materialisation remain later
  Atrium slices (the UI only shows explanatory next-slice notes).
