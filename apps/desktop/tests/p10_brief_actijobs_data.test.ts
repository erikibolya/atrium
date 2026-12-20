import { beforeAll, describe, expect, it } from "vitest";
// @ts-expect-error - plain Node scaffold script without emitted TypeScript declarations
import { buildActijobsV2 as buildRaw } from "../../../scripts/actijobs-scaffold/build-actijobs-v2.mjs";
// @ts-expect-error - plain Node scaffold script without emitted TypeScript declarations
import { buildDemoV2 } from "../../../scripts/brief-demo/build-demo-v2.mjs";
import type { BriefWorkspaceView } from "../src/modules/brief/types";
import { renderWireframeHtml, WIREFRAME_HTML_MAX_BYTES } from "../src/modules/brief/wireframe";

const projectRefs = {
  admin: { projectId: "proj-admin", briefId: "brief-admin" },
  business: { projectId: "proj-business", briefId: "brief-business" },
  public: { projectId: "proj-public", briefId: "brief-public" },
};

interface Built {
  variants: Record<
    "master" | "admin" | "business" | "public",
    { workspace: BriefWorkspaceView; stats: Record<string, number> }
  >;
  sizes: Record<string, number>;
}

function buildActijobsV2(refs: Record<string, { projectId: string; briefId: string }>): Built {
  return buildRaw({ projectRefs: refs }) as Built;
}

describe("ActiJobs Brief v2 source-driven scaffold", () => {
  let built: Built;

  beforeAll(() => {
    built = buildActijobsV2(projectRefs);
  });

  it("builds master and three app-scoped portfolios from BookStack + repo sources", () => {
    expect(Object.keys(built.variants)).toEqual(["master", "admin", "business", "public"]);
    const master = built.variants.master.workspace;
    expect(master.schema_version).toBe(2);
    expect(master.app_scope).toBe("cross");
    expect(master.screens?.length).toBe(299);
    expect(master.spec_nodes?.length).toBe(2640);
    expect(master.spec_edges?.length).toBe(766);
    expect((master.spec_edges ?? []).filter((edge) => edge.kind === "cross_app").length).toBe(84);
    expect(master.spec_nodes?.filter((node) => node.kind === "page").length).toBe(299);
    expect(master.spec_nodes?.filter((node) => node.kind === "action").length).toBe(1345);
    expect(master.spec_nodes?.filter((node) => node.kind === "rule").length).toBe(205);
    expect(master.spec_nodes?.filter((node) => node.kind === "state").length).toBe(257);
    expect(master.spec_nodes?.filter((node) => node.kind === "integration").length).toBe(58);
    // Master has a single drill-down root; the "Zadání / platforma" branch hangs under it.
    expect(master.spec_nodes?.filter((node) => !node.parent_id).map((node) => node.id)).toEqual([
      "portfolio-root",
    ]);
    expect(
      master.spec_nodes?.find((node) => node.id === "shelf-zadani")?.parent_id,
    ).toBe("portfolio-root");
    expect((master.spec_nodes ?? []).filter((node) => node.id.startsWith("platform-project-")).length).toBe(32);
    expect(
      master.screens?.reduce((total, screen) => total + (screen.image_refs?.length ?? 0), 0),
    ).toBe(1393);
    const scaffoldMapped = (master.screens ?? []).filter((screen) =>
      (screen.source_refs ?? []).some((ref) => ref.label.startsWith("Razor:")),
    );
    expect(scaffoldMapped.length).toBe(268);
    expect(new Set(scaffoldMapped.map((screen) => screen.route)).size).toBe(54);
    expect(master.screens?.find((screen) => screen.book_slug === "hledani")?.route).toBe("/hledani");
    expect(master.screens?.find((screen) => screen.book_slug === "home")?.route).toBe("/");
    expect(master.diagrams?.length).toBeGreaterThanOrEqual(4);
    // Structured BookStack tables are preserved as real table sections, not flattened into prose.
    const tableScreen = master.screens?.find((screen) => screen.id === "screen-muj-ucet-sUe-stavy-a-pravidla");
    const tableSection = tableScreen?.sections.find((section) => section.kind === "table");
    expect(tableSection?.table?.headers).toHaveLength(7);
    expect(tableSection?.table?.rows?.length).toBe(7);
    expect(tableSection?.table?.headers).toContain("Stav profilu");
    expect(master.screens?.filter((screen) => screen.sections.some((section) => section.table)).length).toBe(5);
    const noisyTableActions = master.spec_nodes?.filter((node) =>
      node.screen_id === tableScreen?.id && node.title.includes("Aktivníano"),
    );
    expect(noisyTableActions).toEqual([]);
    // Interactive children under one page must have unique visible titles.
    const childTitleKeys = new Set<string>();
    const duplicateTitles: string[] = [];
    for (const node of master.spec_nodes ?? []) {
      if (!["action", "rule", "state"].includes(node.kind)) continue;
      const key = `${node.parent_id}|${String(node.title).trim().toLocaleLowerCase("cs")}`;
      if (childTitleKeys.has(key)) duplicateTitles.push(key);
      childTitleKeys.add(key);
    }
    expect(duplicateTitles).toEqual([]);
    // Generic fallback action bars respect the screen layout instead of always showing Filtry/Hledat.
    const publicSettings = master.screens?.find(
      (screen) => screen.id === "screen-muj-ucet-oX5-profil-uchazece",
    );
    expect(publicSettings?.layout).toBe("settings");
    expect(publicSettings?.actions).toEqual(["Uložit nastavení", "Zpět"]);
    const adminDashboard = master.screens?.find(
      (screen) => screen.id === "screen-homepage-homepage-login-a-dashboard",
    );
    expect(adminDashboard?.layout).toBe("dashboard");
    expect(adminDashboard?.actions).toEqual(["Přehled", "Nastavení"]);
    // Every screen resolves to a concrete layout; no generic/public_shell fallbacks remain.
    expect(
      (master.screens ?? []).filter((screen) =>
        ["public_shell", "generic"].includes(screen.layout),
      ),
    ).toEqual([]);
    expect(
      master.screens?.find((screen) => screen.id === "screen-muj-ucet-oX5-zmena-emailu")
        ?.layout,
    ).toBe("form");
    expect(
      master.screens?.find((screen) => screen.id === "screen-napoveda-a-faq-faq")?.layout,
    ).toBe("help");
    expect(
      master.screens?.find((screen) => screen.id === "screen-inzerenti-vap-inzerenti-smazani-inzerenti")
        ?.layout,
    ).toBe("list");
    expect(
      master.screens?.find((screen) => screen.id === "screen-cenik-info-a-napoveda")?.layout,
    ).toBe("modal");
    const interactiveNodes = (master.spec_nodes ?? []).filter((node) =>
      ["action", "rule", "state"].includes(node.kind),
    );
    const elementIds = interactiveNodes.map((node) => node.element_id ?? "");
    expect(elementIds.filter((id) => id.includes("-item-")).length).toBe(698);
    expect(elementIds.filter((id) => id.includes("-row-")).length).toBe(7);
    expect(elementIds.filter((id) => id === "sec-1").length).toBeLessThan(320);
    const entities = master.data_models?.[0]?.entities ?? [];
    const lookupStubs = entities.filter((entity) =>
      String(entity.description ?? "").startsWith("Lookup / helper EF entita"),
    );
    expect(entities.length).toBe(46);
    expect(entities.length - lookupStubs.length).toBe(40);
    expect(lookupStubs.map((entity) => entity.name).sort()).toEqual([
      "AccommodationOption",
      "ActiJobsQueuedEmailAttachments",
      "Education",
      "EmployeeScope",
      "FioAccount",
      "WorkExperience",
    ]);
    expect(entities.reduce((total, entity) => total + (entity.columns?.length ?? 0), 0)).toBe(617);
    expect(
      entities
        .filter((entity) => !lookupStubs.includes(entity))
        .reduce((total, entity) => total + (entity.columns?.length ?? 0), 0),
    ).toBe(611);
    const relations = master.data_models?.[0]?.relations ?? [];
    expect(relations.length).toBe(70);
    const entityIds = new Set(entities.map((entity) => entity.id));
    expect(
      relations.every(
        (relation) =>
          entityIds.has(relation.from_entity) && entityIds.has(relation.to_entity),
      ),
    ).toBe(true);
    expect(master.overview?.apps?.map((app) => app.key)).toEqual(["admin", "business", "public"]);
    const adminApp = master.overview?.apps?.find((app) => app.key === "admin");
    expect(adminApp?.project_slug).toBe("actijobs-admin");
    expect(adminApp?.project_id).toBe("proj-admin");
    expect(adminApp?.brief_id).toBe("brief-admin");
    expect(master.plan?.tasks?.length).toBeGreaterThanOrEqual(15);
    expect(master.plan?.tasks?.every((task) => master.plan?.waves?.some((wave) => wave.id === task.wave_id))).toBe(true);
    expect(master.overview?.open_questions?.length).toBe(57);
  });

  it("links every page/action/rule/state step to an existing screen and keeps source refs including Razor refs", () => {
    for (const [variantKey, variant] of Object.entries(built.variants)) {
      const workspace = variant.workspace;
      const screenIds = new Set((workspace.screens ?? []).map((screen) => screen.id));
      const nodeIds = new Set((workspace.spec_nodes ?? []).map((node) => node.id));
      const required = (workspace.spec_nodes ?? []).filter((node) =>
        ["page", "action", "rule", "state"].includes(node.kind),
      );
      expect(required.length).toBeGreaterThan(50);
      for (const node of required) {
        expect(node.screen_id, `${node.id} screen`).toBeTruthy();
        expect(screenIds.has(node.screen_id!), `${node.id} -> ${node.screen_id}`).toBe(true);
        expect(node.source_refs?.length ?? 0, `${node.id} sources`).toBeGreaterThan(0);
        if (node.kind === "page") {
          const screen = (workspace.screens ?? []).find((item) => item.id === node.screen_id);
          if ((screen?.source_refs ?? []).some((ref) => ref.label.startsWith("Razor:"))) {
            expect(
              node.source_refs?.some((ref) => ref.label.startsWith("Razor:")),
              `${variantKey} ${node.id} inherits Razor ref`,
            ).toBe(true);
          }
        }
      }
      for (const edge of workspace.spec_edges ?? []) {
        expect(nodeIds.has(edge.from), `edge from ${edge.id}`).toBe(true);
        expect(nodeIds.has(edge.to), `edge to ${edge.id}`).toBe(true);
      }
      const screenById = new Map((workspace.screens ?? []).map((screen) => [screen.id, screen]));
      const interactive = required.filter((node) => ["action", "rule", "state"].includes(node.kind));
      expect(interactive.length).toBeGreaterThan(50);
      for (const node of interactive) {
        const screen = screenById.get(node.screen_id!);
        expect(screen, `${node.id} -> ${node.screen_id}`).toBeTruthy();
        const html = renderWireframeHtml(screen!, {
          highlightElementId: node.element_id,
          highlightLabel: node.title,
        });
        expect(html, `${node.id} highlight`).toContain("data-atrium-highlight=\"true\"");
      }
      for (const screen of workspace.screens ?? []) {
        expect(screen.sections.length, screen.id).toBeGreaterThan(0);
        expect(screen.source_refs?.length ?? 0, screen.id).toBeGreaterThan(0);
        const html = renderWireframeHtml(screen, { appName: screen.app_key });
        expect(new TextEncoder().encode(html).length, screen.id).toBeLessThanOrEqual(WIREFRAME_HTML_MAX_BYTES);
        expect(html).toContain("Statický HTML náčrt");
      }
    }
  });

  it("creates app-scoped workspaces with incoming and outgoing external references within own scope", () => {
    for (const [scope, key, expectedNodes, expectedScreens] of [
      ["admin", "admin", 1008, 114],
      ["business", "business", 1179, 128],
      ["public", "public", 469, 52],
    ] as const) {
      const workspace = built.variants[key].workspace;
      expect(workspace.app_scope).toBe(scope);
      expect(workspace.spec_nodes?.length).toBe(expectedNodes);
      expect(workspace.screens?.length).toBe(expectedScreens);
      const nodeById = new Map((workspace.spec_nodes ?? []).map((node) => [node.id, node]));
      const external = (workspace.spec_nodes ?? []).filter((node) => node.kind === "external");
      expect(external.some((node) => node.tags?.includes("outgoing"))).toBe(true);
      expect(external.some((node) => node.tags?.includes("incoming"))).toBe(true);
      expect(workspace.spec_nodes?.filter((node) => node.app_key !== scope)).toEqual([]);
      for (const node of external) {
        expect(node.parent_id, `${node.id} parent`).toBeTruthy();
        expect(nodeById.has(node.parent_id!), `${node.id} -> ${node.parent_id}`).toBe(true);
        expect(node.source_refs?.length ?? 0).toBeGreaterThan(0);
      }
      // No edge in an app workspace may point at a dropped sibling target.
      for (const edge of workspace.spec_edges ?? []) {
        expect(nodeById.has(edge.from), `${scope} edge from ${edge.id}`).toBe(true);
        expect(nodeById.has(edge.to), `${scope} edge to ${edge.id}`).toBe(true);
      }
      expect((workspace.overview?.sources ?? []).every((source) => source.kind !== "prompt")).toBe(true);
      expect(workspace.overview?.team_notes?.join(" ")).toContain("loop");
      expect((workspace.plan?.tasks ?? []).length).toBeLessThan((built.variants.master.workspace.plan?.tasks ?? []).length);
      expect((workspace.plan?.waves ?? []).length).toBeLessThan((built.variants.master.workspace.plan?.waves ?? []).length);
    }
    const businessNodes = built.variants.business.workspace.spec_nodes ?? [];
    const incoming = businessNodes.find((node) =>
      node.kind === "external" &&
      node.tags?.includes("incoming") &&
      node.parent_id === "page-muj-ucet-sUe-moznosti-firmy",
    );
    expect(incoming?.title).toContain("Admin");
    expect(incoming?.title).toContain("Detail inzerenta");
    expect(incoming?.app_key).toBe("business");
    expect(built.sizes.master).toBeLessThan(8 * 1024 * 1024);
  });

  it("builds the curated mock demonstration workspace from the same source pipeline", () => {
    const demo = buildDemoV2() as {
      workspace: BriefWorkspaceView;
      stats: { nodes: number; screens: number; edges: number; books: number; bytes: number };
    };
    expect(demo.workspace.mode).toBe("mock");
    expect(demo.stats.screens).toBe(104);
    expect(demo.stats.nodes).toBe(1241);
    expect(demo.stats.edges).toBe(284);
    expect(demo.stats.books).toBe(13);
    expect(demo.stats.bytes).toBeLessThan(4 * 1024 * 1024);
    expect((demo.workspace.overview?.team_notes ?? []).join(" ")).toContain("Mock");
    expect((demo.workspace.overview?.apps ?? []).every((app) => !app.project_id && !app.brief_id)).toBe(true);
    expect((demo.workspace.spec_edges ?? []).filter((edge) => edge.kind === "cross_app").length).toBe(34);
    expect((demo.workspace.spec_nodes ?? []).filter((node) => node.kind === "integration").length).toBe(21);
    expect(demo.workspace.overview?.open_questions?.length).toBe(57);
    // Demo overview sources must be the 13 included books (plus shelves/doc, never all 29 books).
    expect(demo.workspace.overview?.sources?.length).toBe(15);
    expect(
      demo.workspace.overview?.sources?.filter((source) => source.label.startsWith("BookStack kniha:")).length,
    ).toBe(13);
  });
});
