import { describe, expect, it } from "vitest";
import {
  ancestorsOf,
  buildFocusGraph,
  buildSpecIndex,
  flattenSpecTree,
  searchSpecNodes,
  specCoverage,
} from "../src/modules/brief/spec";
import type { BriefWorkspaceView } from "../src/modules/brief/types";
import { journeyGraph } from "../src/modules/brief/journeyGraph";

it("keeps the selected state in the bounded graph beyond the first 64 entries", () => {
  const states = Array.from({length: 300}, (_, order) => ({
    id: `s${order}`, title: `Screen ${order}`, kind: "state", parent_id: "path", order,
  }));
  const index = buildSpecIndex({spec_nodes:[
    {kind:"journey", id:"path", title:"Path", main:states.map(n => n.id)}, ...states,
  ]});
  for (const mode of ["path","all"] as const) {
    const graph = journeyGraph(index, states[299]!, mode);
    expect(graph.nodes).toHaveLength(64);
    expect(graph.nodes.at(-1)?.id).toBe("s299");
    if (mode === "path") {
      expect(graph.edges).toHaveLength(63);
      expect(graph.edges.at(-1)).toMatchObject({from:"s298",to:"s299"});
    }
  }
});

it("normalizes search fields once per immutable node and refreshes edited results", () => {
  let reads = 0;
  const node = {
    id: "sample", kind: "state", title: "Test", status: "draft",
    get summary() { reads++; return "Příliš"; },
  };
  const index = buildSpecIndex({spec_nodes: [node]});
  expect(searchSpecNodes(index, "", {status: "draft"})).toHaveLength(1);
  expect(reads).toBe(0);
  expect(searchSpecNodes(index, "PŘÍ")).toHaveLength(1);
  expect(searchSpecNodes(index, "příliš test")).toHaveLength(1);
  expect(reads).toBe(1);
  const edited = buildSpecIndex({spec_nodes: [{...node, summary: "Nový"}]});
  expect(searchSpecNodes(edited, "příliš")).toHaveLength(0);
  expect(searchSpecNodes(edited, "NOVÝ")).toHaveLength(1);
});

function makeWorkspace(): BriefWorkspaceView {
  return {
    schema_version: 2,
    app_scope: "cross",
    overview: {
      sources: [{ kind: "bookstack", label: "BookStack root", url: "https://bookstack.example" }],
    },
    spec_nodes: [
      { id: "portfolio", kind: "portfolio", title: "Portfolio", app_key: "cross" },
      { id: "app-admin", parent_id: "portfolio", kind: "app", title: "Admin", app_key: "admin" },
      { id: "app-public", parent_id: "portfolio", kind: "app", title: "Public", app_key: "public" },
      { id: "book-tikety", parent_id: "app-admin", kind: "book", title: "Tikety", app_key: "admin" },
      {
        id: "page-vypis",
        parent_id: "book-tikety",
        kind: "page",
        title: "Tikety – Výpis",
        summary: "Výpis tiketů a filtrů",
        app_key: "admin",
        screen_id: "screen-vypis",
        source_refs: [{ kind: "bookstack", label: "BookStack: Tikety – Výpis", url: "https://bookstack.example/page" }],
      },
      {
        id: "act-filtry",
        parent_id: "page-vypis",
        kind: "action",
        title: "Tlačítko Filtry",
        detail: "Otevře modal filtrů",
        app_key: "admin",
        screen_id: "screen-vypis",
        element_id: "act-0",
        source_refs: [{ kind: "bookstack", label: "BookStack: Tikety – Výpis", url: "https://bookstack.example/page" }],
      },
      {
        id: "rule-validace",
        parent_id: "page-vypis",
        kind: "rule",
        title: "Povinné pole",
        app_key: "admin",
        screen_id: "screen-vypis",
        source_refs: [{ kind: "bookstack", label: "BookStack: Tikety – Výpis", url: "https://bookstack.example/page" }],
      },
      { id: "page-home", parent_id: "app-public", kind: "page", title: "Home", app_key: "public", screen_id: "screen-home" },
      { id: "act-hledat", parent_id: "page-home", kind: "action", title: "Hledat práci", app_key: "public", screen_id: "screen-home" },
    ],
    spec_edges: [
      { id: "e1", from: "page-vypis", to: "page-home", kind: "cross_app", label: "Public" },
      { id: "e2", from: "act-filtry", to: "page-vypis", kind: "triggers", label: "modal" },
    ],
    screens: [
      {
        id: "screen-vypis",
        app_key: "admin",
        route: "/admin/tikety/vypis",
        title: "Tikety – Výpis",
        layout: "list",
        sections: [{ id: "sec-1", kind: "text", text: "Seznam" }],
      },
      {
        id: "screen-home",
        app_key: "public",
        route: "/public/home",
        title: "Home",
        layout: "public_home",
        sections: [{ id: "sec-1", kind: "hero", text: "Hero" }],
      },
    ],
  };
}

describe("Brief v2 spec index and focus graph", () => {
  it("builds parent/child indexes, search and coverage", () => {
    const index = buildSpecIndex(makeWorkspace());
    expect(index.byId.size).toBe(9);
    expect(index.rootIds).toEqual(["portfolio"]);
    expect(index.childrenByParent.get("page-vypis")?.map((node) => node.id)).toEqual([
      "rule-validace",
      "act-filtry",
    ]);
    expect(ancestorsOf(index, "rule-validace").map((node) => node.id)).toEqual([
      "portfolio",
      "app-admin",
      "book-tikety",
      "page-vypis",
      "rule-validace",
    ]);
    expect(searchSpecNodes(index, "filt").map((node) => node.id)).toEqual([
      "page-vypis",
      "act-filtry",
    ]);
    expect(searchSpecNodes(index, "admin", { kind: "action" }).map((node) => node.id)).toEqual([
      "act-filtry",
    ]);
    expect(searchSpecNodes(index, "req:bookstack", {})).toEqual([]);
    const coverage = specCoverage(makeWorkspace(), index);
    expect(coverage.totalNodes).toBe(9);
    expect(coverage.screens).toBe(2);
    expect(coverage.nodesWithScreen).toBe(5);
    expect(coverage.crossAppEdges).toBe(1);
    expect(coverage.actionNodes).toBe(2);
    expect(coverage.ruleNodes).toBe(1);
    expect(coverage.sourceRefs).toBeGreaterThanOrEqual(2);
  });

  it("builds a bounded focus graph around a node with breadcrumbs and external boundary links", () => {
    const index = buildSpecIndex(makeWorkspace());
    const rootGraph = buildFocusGraph(index, undefined);
    expect(rootGraph.focus?.id).toBe("portfolio");
    expect(rootGraph.nodes.map((item) => item.node.id)).toEqual([
      "portfolio",
      "app-admin",
      "app-public",
    ]);
    expect(rootGraph.nodes.find((item) => item.node.id === "app-admin")?.childCount).toBe(1);

    const pageGraph = buildFocusGraph(index, "page-vypis");
    expect(pageGraph.focus?.id).toBe("page-vypis");
    expect(pageGraph.breadcrumbs.map((node) => node.id)).toEqual([
      "portfolio",
      "app-admin",
      "book-tikety",
      "page-vypis",
    ]);
    expect(pageGraph.nodes.map((item) => item.node.id)).toEqual([
      "page-vypis",
      "rule-validace",
      "act-filtry",
      "page-home",
    ]);
    expect(pageGraph.nodes.find((item) => item.node.id === "page-home")?.role).toBe("external");
    expect(pageGraph.edges.map((item) => item.edge.id)).toEqual(["e2", "e1"]);
    expect(pageGraph.edges.find((item) => item.edge.id === "e1")?.external).toBe(true);
  });

  it("flattens only expanded tree rows and shows all matches for a query", () => {
    const index = buildSpecIndex(makeWorkspace());
    const rowsCollapsed = flattenSpecTree(index, new Set(["portfolio"]));
    expect(rowsCollapsed.map((row) => row.node.id)).toEqual([
      "portfolio",
      "app-admin",
      "app-public",
    ]);
    const rowsExpanded = flattenSpecTree(
      index,
      new Set(["portfolio", "app-admin", "book-tikety", "page-vypis"]),
    );
    expect(rowsExpanded.map((row) => row.node.id)).toContain("rule-validace");
    expect(rowsExpanded.find((row) => row.node.id === "rule-validace")?.depth).toBe(4);
    const filtered = flattenSpecTree(index, new Set(), "validace");
    expect(filtered.map((row) => row.node.id)).toEqual([
      "portfolio",
      "app-admin",
      "book-tikety",
      "page-vypis",
      "rule-validace",
    ]);
  });

  it("survives malformed workspace shapes from older or agent-written drafts", () => {
    const malformed = {
      schema_version: 2,
      overview: { sources: "not-an-array", apps: {} },
      spec_nodes: [
        null,
        42,
        { id: "ok", kind: 7, title: "OK", source_refs: "broken", tags: { bad: true } },
        { id: "ok", kind: "page", title: "dup" },
        { title: "no id" },
      ],
      spec_edges: "broken",
      screens: { id: "not-an-array" },
    } as unknown as BriefWorkspaceView;
    const index = buildSpecIndex(malformed);
    expect(index.nodes.map((node) => node.id)).toEqual(["ok"]);
    expect(index.nodes[0]?.kind).toBe("unknown");
    expect(index.nodes[0]?.source_refs).toEqual([]);
    expect(index.nodes[0]?.tags).toEqual([]);
    expect(index.screens).toEqual([]);
    expect(index.edges).toEqual([]);
    expect(() => specCoverage(malformed, index)).not.toThrow();
    expect(() => searchSpecNodes(index, "ok")).not.toThrow();

    const brokenAll = {
      schema_version: 2,
      spec_nodes: { page: { id: "x" } },
      spec_edges: [null, { id: "e" }],
      screens: "nope",
      overview: "bad",
    } as unknown as BriefWorkspaceView;
    const empty = buildSpecIndex(brokenAll);
    expect(empty.nodes).toEqual([]);
    expect(empty.screens).toEqual([]);
    expect(empty.rootIds).toEqual([]);
  });

  it("handles broken parent references and cycles without losing nodes", () => {
    const workspace: BriefWorkspaceView = {
      schema_version: 2,
      spec_nodes: [
        { id: "a", parent_id: "missing", kind: "app", title: "A" },
        { id: "b", parent_id: "c", kind: "app", title: "B" },
        { id: "c", parent_id: "b", kind: "app", title: "C" },
      ],
    };
    const index = buildSpecIndex(workspace);
    expect(index.rootIds).toContain("a");
    const rows = flattenSpecTree(index, new Set(["b", "c"]));
    expect(new Set(rows.map((row) => row.node.id))).toEqual(new Set(["a", "b", "c"]));
    const graph = buildFocusGraph(index, "a");
    expect(graph.nodes[0]?.node.id).toBe("a");
  });

  it("handles a 1500-node hierarchy with bounded focus graph and fast search", () => {
    const nodes = [{ id: "root", kind: "portfolio", title: "Root portfolio" }];
    for (let index = 0; index < 1500; index += 1) {
      const parent = index < 10 ? "root" : `n-${Math.floor((index - 10) / 10)}`;
      const kind = index % 3 === 0 ? "action" : index % 3 === 1 ? "rule" : "page";
      nodes.push({
        id: `n-${index}`,
        parent_id: index < 10 ? "root" : parent,
        kind,
        title: `Function ${index} ${index === 1499 ? "needle" : ""}`,
        app_key: index % 2 === 0 ? "admin" : "public",
        screen_id: "screen-1",
      } as (typeof nodes)[number]);
    }
    const index = buildSpecIndex({
      schema_version: 2,
      spec_nodes: nodes,
      screens: [
        {
          id: "screen-1",
          app_key: "admin",
          route: "/x",
          title: "X",
          layout: "generic",
          sections: [{ id: "s", kind: "text", text: "x" }],
        },
      ],
    });
    expect(index.nodes).toHaveLength(1501);
    const graph = buildFocusGraph(index, "n-0");
    expect(graph.nodes.length).toBeLessThanOrEqual(80);
    expect(searchSpecNodes(index, "needle").map((node) => node.id)).toEqual(["n-1499"]);
  });
});
