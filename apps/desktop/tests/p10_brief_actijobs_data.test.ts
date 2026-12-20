import { describe, expect, it } from "vitest";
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
  it("builds master and three app-scoped portfolios from BookStack + repo sources", () => {
    const built = buildActijobsV2(projectRefs);
    expect(Object.keys(built.variants)).toEqual(["master", "admin", "business", "public"]);
    const master = built.variants.master.workspace;
    expect(master.schema_version).toBe(2);
    expect(master.app_scope).toBe("cross");
    expect(master.screens?.length).toBe(299);
    expect((master.spec_nodes ?? []).length).toBeGreaterThanOrEqual(2200);
    expect((master.spec_edges ?? []).length).toBeGreaterThanOrEqual(600);
    expect((master.spec_nodes ?? []).filter((node) => node.kind === "integration").length).toBeGreaterThanOrEqual(20);
    expect((master.spec_edges ?? []).filter((edge) => edge.kind === "cross_app").length).toBeGreaterThanOrEqual(50);
    const scaffoldMapped = (master.screens ?? []).filter((screen) =>
      (screen.source_refs ?? []).some((ref) => ref.label.startsWith("Razor:")),
    );
    expect(scaffoldMapped.length).toBeGreaterThanOrEqual(200);
    expect(master.screens?.find((screen) => screen.book_slug === "hledani")?.route).toBe("/hledani");
    expect(master.screens?.find((screen) => screen.book_slug === "home")?.route).toBe("/");
    expect(master.diagrams?.length).toBeGreaterThanOrEqual(4);
    expect(master.data_models?.[0]?.entities?.length).toBe(40);
    expect(master.data_models?.[0]?.relations?.length).toBeGreaterThanOrEqual(50);
    expect(master.overview?.apps?.map((app) => app.key)).toEqual(["admin", "business", "public"]);
    const adminApp = master.overview?.apps?.find((app) => app.key === "admin");
    expect(adminApp?.project_slug).toBe("actijobs-admin");
    expect(adminApp?.project_id).toBe("proj-admin");
    expect(adminApp?.brief_id).toBe("brief-admin");
    expect(master.plan?.tasks?.length).toBeGreaterThanOrEqual(15);
    expect(master.plan?.tasks?.every((task) => master.plan?.waves?.some((wave) => wave.id === task.wave_id))).toBe(true);
  });

  it("links every page/action/rule/state step to an existing screen and keeps source refs", () => {
    const built = buildActijobsV2(projectRefs);
    for (const variant of Object.values(built.variants)) {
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

  it("creates app-scoped workspaces with external cross-app references and independent scopes", () => {
    const built = buildActijobsV2(projectRefs);
    for (const [scope, key] of [
      ["admin", "admin"],
      ["business", "business"],
      ["public", "public"],
    ] as const) {
      const workspace = built.variants[key].workspace;
      expect(workspace.app_scope).toBe(scope);
      expect((workspace.spec_nodes ?? []).length).toBeGreaterThan(200);
      expect((workspace.spec_nodes ?? []).some((node) => node.kind === "external")).toBe(true);
      expect((workspace.overview?.sources ?? []).every((source) => source.kind !== "prompt")).toBe(true);
      expect(workspace.overview?.team_notes?.join(" ")).toContain("loop");
      expect((workspace.plan?.tasks ?? []).length).toBeLessThan((built.variants.master.workspace.plan?.tasks ?? []).length);
      expect((workspace.plan?.waves ?? []).length).toBeLessThan((built.variants.master.workspace.plan?.waves ?? []).length);
    }
    const adminNodes = built.variants.admin.workspace.spec_nodes ?? [];
    expect(adminNodes.every((node) => node.kind === "external" || node.app_key === "admin" || node.app_key === "cross")).toBe(true);
    expect(built.sizes.master).toBeLessThan(8 * 1024 * 1024);
  });

  it("builds the curated mock demonstration workspace from the same source pipeline", () => {
    const demo = buildDemoV2() as { workspace: BriefWorkspaceView; stats: { nodes: number; screens: number; bytes: number } };
    expect(demo.workspace.mode).toBe("mock");
    expect(demo.stats.screens).toBe(104);
    expect(demo.stats.nodes).toBeGreaterThanOrEqual(1000);
    expect(demo.stats.bytes).toBeLessThan(4 * 1024 * 1024);
    expect((demo.workspace.overview?.team_notes ?? []).join(" ")).toContain("Mock");
    expect((demo.workspace.overview?.apps ?? []).every((app) => !app.project_id && !app.brief_id)).toBe(true);
    expect((demo.workspace.spec_edges ?? []).filter((edge) => edge.kind === "cross_app").length).toBeGreaterThan(0);
  });
});
