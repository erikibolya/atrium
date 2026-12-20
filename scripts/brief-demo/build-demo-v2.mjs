// Curated mock/demo v2 workspace derived from the source-driven ActiJobs scaffold.
// Used by scripts/brief-demo/seed.mjs for UX tuning without creating any tasks.

import { buildActijobsV2 } from "../actijobs-scaffold/build-actijobs-v2.mjs";

const DEMO_BOOKS = new Set([
  "homepage",
  "tikety-r16",
  "inzerce",
  "navigace-adminu",
  "predstrankapro-firmy-a-home",
  "cenik",
  "nabidky-4To",
  "odpovedi-8NE",
  "home",
  "hledani",
  "registrace-a-prihlaseni-0wt",
  "nabidky",
  "odpoved",
]);

export function buildDemoV2() {
  const built = buildActijobsV2();
  const source = built.variants.master.workspace;
  const byParent = new Map();
  for (const node of source.spec_nodes) {
    if (!node.parent_id) continue;
    const list = byParent.get(node.parent_id) ?? [];
    list.push(node);
    byParent.set(node.parent_id, list);
  }
  const keep = new Set(["portfolio-root", "shelf-zadani", "platform-root"]);
  for (const node of source.spec_nodes) {
    if (node.kind === "app") keep.add(node.id);
    if (node.kind === "shelf" && ["shelf-admin", "shelf-business", "shelf-public"].includes(node.id)) keep.add(node.id);
    if (node.kind === "book" && DEMO_BOOKS.has(node.id.replace(/^book-/, ""))) keep.add(node.id);
    if (node.kind === "api" && ["admin", "business", "public"].includes(node.app_key)) keep.add(node.id);
  }
  const addDescendants = (id) => {
    for (const child of byParent.get(id) ?? []) {
      if (keep.has(child.id)) continue;
      keep.add(child.id);
      addDescendants(child.id);
    }
  };
  for (const node of source.spec_nodes) {
    if (node.kind === "book" && keep.has(node.id)) addDescendants(node.id);
  }
  // Keep API nodes attached to their app root; their API action children are included explicitly above.
  for (const node of source.spec_nodes) {
    if (node.kind === "api" && ["admin", "business", "public"].includes(node.app_key)) keep.add(node.id);
  }
  // Keep curated cross-app integration-flow nodes when at least one endpoint page is in the demo.
  for (const node of source.spec_nodes) {
    if (!node.id.startsWith("xref-")) continue;
    const linked = source.spec_edges.some(
      (edge) =>
        (edge.from === node.id && keep.has(edge.to)) || (edge.to === node.id && keep.has(edge.from)),
    );
    if (linked) keep.add(node.id);
  }
  const selectedBookTitles = new Set(
    source.spec_nodes
      .filter((node) => node.kind === "book" && keep.has(node.id))
      .map((node) => node.title.replace(/^BookStack kniha:\s*/, "")),
  );
  const filteredSources = (source.overview.sources ?? []).filter((item) => {
    if (item.kind !== "bookstack") return true;
    if (item.label.startsWith("BookStack police:")) return /Admin|Business|Public/.test(item.label);
    const title = item.label.replace(/^BookStack kniha:\s*/, "");
    return selectedBookTitles.has(title);
  });

  const nodes = source.spec_nodes.filter((node) => keep.has(node.id)).map((node) => ({ ...node }));
  const screenIds = new Set(nodes.map((node) => node.screen_id).filter(Boolean));
  const screens = source.screens.filter((screen) => screenIds.has(screen.id));
  const edges = source.spec_edges.filter((edge) => keep.has(edge.from) && keep.has(edge.to));

  const workspace = {
    ...source,
    mode: "mock",
    app_scope: "mock",
    spec_nodes: nodes,
    spec_edges: edges,
    screens,
    overview: {
      ...source.overview,
      summary:
        "Demo / mock pracovní prostor pro ladění Atrium Brief v2. Obsahuje kurátorovaný výběr 13 knih BookStacku (Admin, Business, Public) a odpovídající část repo scaffold modelu – funkční pavouk s akcemi, pravidly a stavy, ER model ze skutečných EF entit a statické HTML náčrty. Nejde o kompletní produkční zadání; kompletní data jsou v projektu ActiJobs a jeho třech subprojektech.",
      apps: (source.overview.apps ?? []).map((app) => {
        const copy = {
          ...app,
          project_slug: app.project_slug ? `${app.project_slug}-demo` : undefined,
          note: "Demo / mock app scope (bez vlastního Atrium subprojektu).",
        };
        delete copy.project_id;
        delete copy.brief_id;
        for (const key of Object.keys(copy)) if (copy[key] === undefined) delete copy[key];
        return copy;
      }),
      team_notes: [
        "Mock projekt pro ladění UI: loop je pozastavený, žádné úkoly se nevytvářejí ani nespouštějí.",
        "Data jsou deterministicky odvozená ze zdrojového scaffoldingu ActiJobs (BookStack snapshot + repo-scaffold.json).",
        "Pro kompletní 299 obrazovek a 2 600+ uzlů otevřete master projekt ActiJobs nebo jeho app subprojekty.",
      ],
      open_questions: [...(source.overview.open_questions ?? [])],
      sources: filteredSources,
    },
    activity: [
      {
        id: "demo-v2",
        at: "2026-12-20T00:00:00.000Z",
        actor: "Demo seed",
        action: "Naplněn mock workspace v2",
        detail: `Kurátorovaný výběr ${screens.length} obrazovek a ${nodes.length} uzlů z BookStack/repo scaffoldingu pro ladění funkční mapy, ER modelu a mockup galerie.`,
      },
    ],
  };
  return {
    workspace,
    stats: {
      nodes: nodes.length,
      screens: screens.length,
      edges: edges.length,
      books: nodes.filter((node) => node.kind === "book").length,
      pages: nodes.filter((node) => node.kind === "page").length,
      actions: nodes.filter((node) => node.kind === "action").length,
      bytes: new TextEncoder().encode(JSON.stringify(workspace)).length,
    },
  };
}

if (process.argv[1] && process.argv[1].endsWith("build-demo-v2.mjs")) {
  console.log(JSON.stringify(buildDemoV2().stats, null, 2));
}
