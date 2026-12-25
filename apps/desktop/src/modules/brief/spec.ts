import type {
  BriefScreenSpec,
  BriefSpecEdge,
  BriefSpecNode,
  BriefWorkspaceSourceRef,
  BriefWorkspaceView,
} from "./types";

export interface BriefSpecIndex {
  nodes: BriefSpecNode[];
  byId: Map<string, BriefSpecNode>;
  childrenByParent: Map<string | null, BriefSpecNode[]>;
  rootIds: string[];
  edges: BriefSpecEdge[];
  incoming: Map<string, BriefSpecEdge[]>;
  outgoing: Map<string, BriefSpecEdge[]>;
  screens: BriefScreenSpec[];
  screensById: Map<string, BriefScreenSpec>;
  nodesByScreen: Map<string, BriefSpecNode[]>;
  sources: BriefWorkspaceSourceRef[];
}

function compareNodes(left: BriefSpecNode, right: BriefSpecNode): number {
  const leftOrder = typeof left.order === "number" ? left.order : Number.MAX_SAFE_INTEGER;
  const rightOrder = typeof right.order === "number" ? right.order : Number.MAX_SAFE_INTEGER;
  if (leftOrder !== rightOrder) return leftOrder - rightOrder;
  return left.title.localeCompare(right.title, "cs");
}

function asObjectArray<T>(value: unknown): T[] {
  return Array.isArray(value)
    ? (value.filter((item) => item && typeof item === "object") as T[])
    : [];
}

function isUsableNode(value: unknown): value is BriefSpecNode {
  const node = value as BriefSpecNode | null;
  return Boolean(
    node &&
      typeof node === "object" &&
      typeof node.id === "string" &&
      node.id.length > 0 &&
      typeof node.title === "string",
  );
}

function isUsableScreen(value: unknown): value is BriefScreenSpec {
  const screen = value as BriefScreenSpec | null;
  return Boolean(
    screen &&
      typeof screen === "object" &&
      typeof screen.id === "string" &&
      screen.id.length > 0 &&
      typeof screen.title === "string",
  );
}

function sanitizeRefs(value: unknown): BriefWorkspaceSourceRef[] {
  return asObjectArray<BriefWorkspaceSourceRef>(value).filter(
    (ref) => typeof ref.label === "string",
  );
}

function normalizeNode(node: BriefSpecNode): BriefSpecNode {
  const refsOk =
    node.source_refs === undefined ||
    (Array.isArray(node.source_refs) &&
      node.source_refs.every(
        (ref) => Boolean(ref && typeof ref === "object" && typeof ref.label === "string"),
      ));
  const tagsOk =
    node.tags === undefined ||
    (Array.isArray(node.tags) && node.tags.every((tag) => typeof tag === "string"));
  if (refsOk && tagsOk && typeof node.kind === "string") return node;
  return {
    ...node,
    kind: typeof node.kind === "string" ? node.kind : "unknown",
    source_refs: sanitizeRefs(node.source_refs),
    tags: tagsOk ? node.tags : Array.isArray(node.tags) ? node.tags.filter((tag) => typeof tag === "string") : [],
  };
}

function normalizeScreen(screen: BriefScreenSpec): BriefScreenSpec {
  const refsOk =
    screen.source_refs === undefined ||
    (Array.isArray(screen.source_refs) &&
      screen.source_refs.every(
        (ref) => Boolean(ref && typeof ref === "object" && typeof ref.label === "string"),
      ));
  if (refsOk && typeof screen.app_key === "string" && typeof screen.route === "string") {
    return screen;
  }
  return {
    ...screen,
    app_key: typeof screen.app_key === "string" ? screen.app_key : "cross",
    route: typeof screen.route === "string" ? screen.route : "/",
    source_refs: sanitizeRefs(screen.source_refs),
    sections: Array.isArray(screen.sections) ? screen.sections : [],
    actions: Array.isArray(screen.actions) ? screen.actions.filter((item) => typeof item === "string") : [],
    states: Array.isArray(screen.states) ? screen.states.filter((item) => typeof item === "string") : [],
    image_refs: Array.isArray(screen.image_refs) ? screen.image_refs.filter((item) => typeof item === "string") : [],
  };
}

export function buildSpecIndex(workspace: BriefWorkspaceView): BriefSpecIndex {
  // Be defensive against malformed agent drafts (server validates v2 shapes, but older/partial
  // workspaces must never crash the desktop renderer).
  const seenNodeIds = new Set<string>();
  const nodes = asObjectArray<BriefSpecNode>((workspace as { spec_nodes?: unknown }).spec_nodes)
    .filter(isUsableNode)
    .map(normalizeNode)
    .filter((node) => {
      if (seenNodeIds.has(node.id)) return false;
      seenNodeIds.add(node.id);
      return true;
    });
  const byId = new Map<string, BriefSpecNode>();
  for (const node of nodes) byId.set(node.id, node);

  const childrenByParent = new Map<string | null, BriefSpecNode[]>();
  for (const node of nodes) {
    const parent =
      node.parent_id && byId.has(node.parent_id) && node.parent_id !== node.id ? node.parent_id : null;
    const list = childrenByParent.get(parent) ?? [];
    list.push(node);
    childrenByParent.set(parent, list);
  }
  for (const list of childrenByParent.values()) list.sort(compareNodes);
  const rootIds = (childrenByParent.get(null) ?? []).map((node) => node.id);

  const edgeIds = new Set<string>();
  const edges = asObjectArray<BriefSpecEdge>((workspace as { spec_edges?: unknown }).spec_edges).filter(
    (edge) => {
      if (
        !edge ||
        typeof edge.id !== "string" ||
        typeof edge.from !== "string" ||
        typeof edge.to !== "string" ||
        edgeIds.has(edge.id)
      ) {
        return false;
      }
      edgeIds.add(edge.id);
      return true;
    },
  );
  const incoming = new Map<string, BriefSpecEdge[]>();
  const outgoing = new Map<string, BriefSpecEdge[]>();
  for (const edge of edges) {
    const out = outgoing.get(edge.from) ?? [];
    out.push(edge);
    outgoing.set(edge.from, out);
    const inc = incoming.get(edge.to) ?? [];
    inc.push(edge);
    incoming.set(edge.to, inc);
  }

  const seenScreenIds = new Set<string>();
  const screens = asObjectArray<BriefScreenSpec>((workspace as { screens?: unknown }).screens)
    .filter(isUsableScreen)
    .map(normalizeScreen)
    .filter((screen) => {
      if (seenScreenIds.has(screen.id)) return false;
      seenScreenIds.add(screen.id);
      return true;
    });
  const screensById = new Map<string, BriefScreenSpec>();
  for (const screen of screens) screensById.set(screen.id, screen);

  const nodesByScreen = new Map<string, BriefSpecNode[]>();
  for (const node of nodes) {
    if (!node.screen_id) continue;
    const list = nodesByScreen.get(node.screen_id) ?? [];
    list.push(node);
    nodesByScreen.set(node.screen_id, list);
  }

  const sourceSeen = new Set<string>();
  const sources: BriefWorkspaceSourceRef[] = [];
  const overview = workspace.overview && typeof workspace.overview === "object" ? workspace.overview : {};
  for (const source of asObjectArray<BriefWorkspaceSourceRef>((overview as { sources?: unknown }).sources)) {
    if (!source || typeof source.label !== "string") continue;
    const key = `${source.kind}|${source.url ?? source.path ?? source.label}`;
    if (!sourceSeen.has(key)) {
      sourceSeen.add(key);
      sources.push(source);
    }
  }
  for (const node of nodes) {
    for (const ref of asObjectArray<BriefWorkspaceSourceRef>(node.source_refs)) {
      if (!ref || typeof ref.label !== "string") continue;
      const key = `${ref.kind}|${ref.url ?? ref.path ?? ref.label}`;
      if (!sourceSeen.has(key)) {
        sourceSeen.add(key);
        sources.push(ref);
      }
    }
  }
  for (const screen of screens) {
    for (const ref of asObjectArray<BriefWorkspaceSourceRef>(screen.source_refs)) {
      if (!ref || typeof ref.label !== "string") continue;
      const key = `${ref.kind}|${ref.url ?? ref.path ?? ref.label}`;
      if (!sourceSeen.has(key)) {
        sourceSeen.add(key);
        sources.push(ref);
      }
    }
  }

  return {
    nodes,
    byId,
    childrenByParent,
    rootIds,
    edges,
    incoming,
    outgoing,
    screens,
    screensById,
    nodesByScreen,
    sources,
  };
}

export function childrenOf(index: BriefSpecIndex, id: string | null): BriefSpecNode[] {
  return index.childrenByParent.get(id) ?? [];
}

export function ancestorsOf(index: BriefSpecIndex, id: string | null): BriefSpecNode[] {
  const chain: BriefSpecNode[] = [];
  const seen = new Set<string>();
  let current = id ? index.byId.get(id) : undefined;
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    chain.unshift(current);
    current = current.parent_id ? index.byId.get(current.parent_id) : undefined;
  }
  return chain;
}

export function descendantCount(index: BriefSpecIndex, id: string): number {
  let total = 0;
  const stack = [...childrenOf(index, id)];
  const seen = new Set<string>();
  while (stack.length > 0) {
    const node = stack.pop()!;
    if (seen.has(node.id)) continue;
    seen.add(node.id);
    total += 1;
    stack.push(...childrenOf(index, node.id));
  }
  return total;
}

export function resolveNodeScreen(
  index: BriefSpecIndex,
  node: BriefSpecNode | undefined,
): BriefScreenSpec | null {
  if (!node?.screen_id) return null;
  return index.screensById.get(node.screen_id) ?? null;
}

export interface SpecSearchFilters {
  app_key?: string;
  kind?: string;
  status?: string;
  withScreen?: boolean;
  withSources?: boolean;
}

// Workspace edits replace changed nodes. Unchanged nodes can share their normalized
// text across keystrokes and tabs without retaining a discarded document.
const searchText = new WeakMap<BriefSpecNode, string>();

export function searchSpecNodes(
  index: BriefSpecIndex,
  query: string,
  filters: SpecSearchFilters = {},
): BriefSpecNode[] {
  const tokens = query
    .toLocaleLowerCase("cs")
    .split(/\s+/)
    .map((token) => token.trim())
    .filter(Boolean);
  return index.nodes.filter((node) => {
    if (filters.app_key && node.app_key !== filters.app_key) return false;
    if (filters.kind && node.kind !== filters.kind) return false;
    if (filters.status && (node.status ?? "") !== filters.status) return false;
    if (filters.withScreen && !resolveNodeScreen(index, node)) return false;
    if (filters.withSources && !(node.source_refs?.length ?? 0)) return false;
    if (tokens.length === 0) return true;
    let haystack = searchText.get(node);
    if (haystack === undefined) {
      haystack = [
        node.id,
        node.title,
        node.summary,
        node.detail,
        node.route,
        node.app_key,
        node.kind,
        node.status,
        node.actor,
        node.trigger,
        node.outcome,
        ...(node.tags ?? []),
        ...(node.source_refs ?? []).map((ref) => `${ref.label} ${ref.url ?? ""} ${ref.path ?? ""}`),
      ]
        .filter(Boolean)
        .join(" ")
        .toLocaleLowerCase("cs");
      searchText.set(node, haystack);
    }
    return tokens.every((token) => haystack.includes(token));
  });
}

export interface FocusGraphOptions {
  maxNodes?: number;
  maxExternal?: number;
  maxChildren?: number;
}

export interface FocusGraphNode {
  node: BriefSpecNode;
  role: "focus" | "child" | "external";
  childCount: number;
}

export interface FocusGraphEdge {
  edge: BriefSpecEdge;
  external: boolean;
}

export interface FocusGraph {
  focus: BriefSpecNode | null;
  focusId: string | null;
  breadcrumbs: BriefSpecNode[];
  nodes: FocusGraphNode[];
  edges: FocusGraphEdge[];
  hiddenChildren: number;
  hiddenExternals: number;
}

export function buildFocusGraph(
  index: BriefSpecIndex,
  focusId: string | null | undefined,
  options: FocusGraphOptions = {},
): FocusGraph {
  const maxNodes = options.maxNodes ?? 70;
  const maxExternal = options.maxExternal ?? 10;
  const maxChildren = options.maxChildren ?? Math.max(1, maxNodes - 1 - maxExternal);

  let focus: BriefSpecNode | null = focusId ? index.byId.get(focusId) ?? null : null;
  const firstRootId = index.rootIds[0];
  if (!focus && firstRootId) focus = index.byId.get(firstRootId) ?? null;
  if (!focus) {
    return {
      focus: null,
      focusId: null,
      breadcrumbs: [],
      nodes: [],
      edges: [],
      hiddenChildren: 0,
      hiddenExternals: 0,
    };
  }

  const children = childrenOf(index, focus.id);
  const shownChildren = children.slice(0, maxChildren);
  const hiddenChildren = children.length - shownChildren.length;
  const shownIds = new Set<string>([focus.id, ...shownChildren.map((node) => node.id)]);

  const focusNodes: FocusGraphNode[] = [
    { node: focus, role: "focus", childCount: children.length },
    ...shownChildren.map((node) => ({
      node,
      role: "child" as const,
      childCount: childrenOf(index, node.id).length,
    })),
  ];

  const edges: FocusGraphEdge[] = [];
  const addedExternal = new Map<string, BriefSpecNode>();

  const addEdge = (edge: BriefSpecEdge) => {
    if (edges.some((item) => item.edge.id === edge.id)) return;
    const fromInside = shownIds.has(edge.from);
    const toInside = shownIds.has(edge.to);
    if (fromInside && toInside) {
      edges.push({ edge, external: false });
      return;
    }
    if (!fromInside && !toInside) return;
    const outsideId = fromInside ? edge.to : edge.from;
    const outsideNode = index.byId.get(outsideId);
    if (!outsideNode) return;
    if (!shownIds.has(outsideNode.id) && !addedExternal.has(outsideNode.id)) {
      if (addedExternal.size >= maxExternal) return;
      addedExternal.set(outsideNode.id, outsideNode);
    }
    edges.push({ edge, external: true });
  };

  // Edges touching the focus node and between its visible children first.
  for (const edge of index.edges) {
    const fromInside = shownIds.has(edge.from);
    const toInside = shownIds.has(edge.to);
    if (fromInside && toInside) {
      edges.push({ edge, external: false });
    }
  }
  for (const edge of index.edges) {
    if (edges.some((item) => item.edge.id === edge.id)) continue;
    const fromFocus = edge.from === focus.id;
    const toFocus = edge.to === focus.id;
    if (!fromFocus && !toFocus) continue;
    addEdge(edge);
  }
  for (const shown of shownChildren) {
    for (const edge of [...(index.outgoing.get(shown.id) ?? []), ...(index.incoming.get(shown.id) ?? [])]) {
      if (edges.length >= 140) break;
      addEdge(edge);
    }
  }

  const externalNodes: FocusGraphNode[] = [...addedExternal.values()]
    .slice(0, maxExternal)
    .map((node) => ({ node, role: "external", childCount: 0 }));
  const hiddenExternals = Math.max(0, addedExternal.size - externalNodes.length);

  return {
    focus,
    focusId: focus.id,
    breadcrumbs: ancestorsOf(index, focus.id),
    nodes: [...focusNodes, ...externalNodes].slice(0, maxNodes + maxExternal),
    edges,
    hiddenChildren,
    hiddenExternals,
  };
}

export interface FlattenedSpecRow {
  node: BriefSpecNode;
  depth: number;
  hasChildren: boolean;
  collapsed: boolean;
}

/**
 * Flattens the visible tree rows for virtualized display. With a non-empty query the tree is
 * expanded to show every matching node plus its ancestors.
 */
export function flattenSpecTree(
  index: BriefSpecIndex,
  expanded: ReadonlySet<string>,
  query = "",
  filters: SpecSearchFilters = {},
): FlattenedSpecRow[] {
  const trimmed = query.trim();
  const rows: FlattenedSpecRow[] = [];
  const seen = new Set<string>();
  if (trimmed.length > 0 || filters.app_key || filters.kind || filters.status || filters.withScreen || filters.withSources) {
    const matches = searchSpecNodes(index, trimmed, filters);
    const visible = new Set<string>();
    for (const match of matches) {
      visible.add(match.id);
      for (const ancestor of ancestorsOf(index, match.id)) visible.add(ancestor.id);
    }
    const roots = index.nodes
      .filter((node) => visible.has(node.id) && (!node.parent_id || !visible.has(node.parent_id)))
      .sort(compareNodes);
    const visitFiltered = (node: BriefSpecNode, depth: number) => {
      if (rows.length > 5000 || seen.has(node.id)) return;
      seen.add(node.id);
      const children = childrenOf(index, node.id).filter((child) => visible.has(child.id));
      rows.push({ node, depth, hasChildren: children.length > 0, collapsed: false });
      for (const child of children) visitFiltered(child, depth + 1);
    };
    for (const root of roots) visitFiltered(root, 0);
    for (const match of matches) {
      if (!seen.has(match.id)) visitFiltered(match, 0);
    }
    return rows;
  }

  const visit = (node: BriefSpecNode, depth: number) => {
    if (seen.has(node.id) || depth > 32) return;
    seen.add(node.id);
    const children = childrenOf(index, node.id);
    const collapsed = children.length > 0 && !expanded.has(node.id);
    rows.push({ node, depth, hasChildren: children.length > 0, collapsed });
    if (!collapsed) {
      for (const child of children) visit(child, depth + 1);
    }
  };
  for (const rootId of index.rootIds) {
    const root = index.byId.get(rootId);
    if (root) visit(root, 0);
  }
  const hasSeenAncestor = (node: BriefSpecNode): boolean => {
    const visited = new Set<string>([node.id]);
    let parentId = node.parent_id;
    while (parentId) {
      if (seen.has(parentId)) return true;
      if (visited.has(parentId)) return false;
      visited.add(parentId);
      parentId = index.byId.get(parentId)?.parent_id;
    }
    return false;
  };
  for (const node of index.nodes) {
    if (seen.has(node.id) || hasSeenAncestor(node)) continue;
    visit(node, 0);
  }
  return rows;
}

/** Returns the nodes whose row is visible when the tree is expanded along a selected path. */
export function expandedAncestorsFor(index: BriefSpecIndex, nodeId: string | null): string[] {
  if (!nodeId) return [];
  return ancestorsOf(index, nodeId)
    .slice(0, -1)
    .map((node) => node.id);
}

export interface SpecCoverage {
  totalNodes: number;
  byKind: Record<string, number>;
  byApp: Record<string, number>;
  byStatus: Record<string, number>;
  screens: number;
  nodesWithScreen: number;
  nodesWithoutScreen: number;
  /** Nodes that represent visual/behavioural steps and therefore should carry a mockup. */
  mockupEligible: number;
  /** Eligible nodes with an explicitly linked screen mockup. */
  mockupCovered: number;
  nodesWithSources: number;
  totalEdges: number;
  crossAppEdges: number;
  sourceRefs: number;
  actionNodes: number;
  ruleNodes: number;
  stateNodes: number;
}

export function specCoverage(workspace: BriefWorkspaceView, index?: BriefSpecIndex): SpecCoverage {
  const built = index ?? buildSpecIndex(workspace);
  const byKind: Record<string, number> = {};
  const byApp: Record<string, number> = {};
  const byStatus: Record<string, number> = {};
  let nodesWithScreen = 0;
  let nodesWithSources = 0;
  let mockupEligible = 0;
  let mockupCovered = 0;
  const mockupKinds = new Set(["page", "screen", "action", "rule", "state", "module", "feature", "decision"]);
  for (const node of built.nodes) {
    byKind[node.kind || "other"] = (byKind[node.kind || "other"] ?? 0) + 1;
    byApp[node.app_key || "cross"] = (byApp[node.app_key || "cross"] ?? 0) + 1;
    byStatus[node.status || "unspecified"] = (byStatus[node.status || "unspecified"] ?? 0) + 1;
    const hasScreen = Boolean(resolveNodeScreen(built, node));
    if (hasScreen) nodesWithScreen += 1;
    if (mockupKinds.has(node.kind)) {
      mockupEligible += 1;
      if (hasScreen) mockupCovered += 1;
    }
    if ((node.source_refs?.length ?? 0) > 0) nodesWithSources += 1;
  }
  const crossAppEdges = built.edges.filter((edge) => {
    if (edge.kind === "cross_app") return true;
    const from = built.byId.get(edge.from);
    const to = built.byId.get(edge.to);
    return Boolean(from?.app_key && to?.app_key && from.app_key !== to.app_key);
  }).length;
  return {
    totalNodes: built.nodes.length,
    byKind,
    byApp,
    byStatus,
    screens: built.screens.length,
    nodesWithScreen,
    nodesWithoutScreen: built.nodes.length - nodesWithScreen,
    mockupEligible,
    mockupCovered,
    nodesWithSources,
    totalEdges: built.edges.length,
    crossAppEdges,
    sourceRefs: built.sources.length,
    actionNodes: byKind.action ?? 0,
    ruleNodes: byKind.rule ?? 0,
    stateNodes: byKind.state ?? 0,
  };
}

export function relatedNodesFor(
  index: BriefSpecIndex,
  nodeId: string,
): { outgoing: Array<{ edge: BriefSpecEdge; node: BriefSpecNode }>; incoming: Array<{ edge: BriefSpecEdge; node: BriefSpecNode }> } {
  const outgoing = (index.outgoing.get(nodeId) ?? [])
    .map((edge) => ({ edge, node: index.byId.get(edge.to) }))
    .filter((item): item is { edge: BriefSpecEdge; node: BriefSpecNode } => Boolean(item.node));
  const incoming = (index.incoming.get(nodeId) ?? [])
    .map((edge) => ({ edge, node: index.byId.get(edge.from) }))
    .filter((item): item is { edge: BriefSpecEdge; node: BriefSpecNode } => Boolean(item.node));
  return { outgoing, incoming };
}
