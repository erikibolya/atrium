import dagre from "@dagrejs/dagre";

/** Explicit node dimensions shared by the dagre layout and the React Flow nodes. */
export const FLOWMAP_NODE_WIDTH = 228;
export const FLOWMAP_NODE_HEIGHT = 92;
export const FLOWMAP_NODE_SEP = 28;
export const FLOWMAP_RANK_SEP = 56;

/** Focus-graph budgets: stay well below the ~80 visible node / ~120 edge engineering budget. */
export const FLOWMAP_FOCUS_MAX_NODES = 70;
export const FLOWMAP_FOCUS_MAX_EXTERNAL = 10;
export const FLOWMAP_FOCUS_MAX_CHILDREN = 36;
export const FLOWMAP_SEARCH_LIMIT = 50;

const LAYOUT_CACHE_LIMIT = 32;

export interface FlowMapLayoutNode {
  id: string;
  width?: number;
  height?: number;
}

export interface FlowMapLayoutEdge {
  source: string;
  target: string;
}

export interface FlowMapLayoutPosition {
  x: number;
  y: number;
}

export interface FlowMapLayoutResult {
  positions: Map<string, FlowMapLayoutPosition>;
  width: number;
  height: number;
}

export type FlowMapLayoutDirection = "TB" | "LR";

const layoutCache = new Map<string, FlowMapLayoutResult>();

function roundCoordinate(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.round(value * 100) / 100;
}

function layoutCacheKey(
  nodes: readonly FlowMapLayoutNode[],
  edges: readonly FlowMapLayoutEdge[],
  direction: FlowMapLayoutDirection,
): string {
  const nodeKey = [...nodes]
    .map((node) => `${node.id}:${node.width ?? FLOWMAP_NODE_WIDTH}x${node.height ?? FLOWMAP_NODE_HEIGHT}`)
    .sort()
    .join("|");
  const edgeKey = [...edges]
    .map((edge) => `${edge.source}>${edge.target}`)
    .sort()
    .join("|");
  return `v1:${direction}:${nodeKey}::${edgeKey}`;
}

function computeLayout(
  nodes: readonly FlowMapLayoutNode[],
  edges: readonly FlowMapLayoutEdge[],
  direction: FlowMapLayoutDirection,
): FlowMapLayoutResult {
  const graph = new dagre.graphlib.Graph({ multigraph: false, compound: false });
  graph.setGraph({
    rankdir: direction,
    nodesep: FLOWMAP_NODE_SEP,
    ranksep: FLOWMAP_RANK_SEP,
    marginx: 24,
    marginy: 24,
    ranker: "network-simplex",
  });
  graph.setDefaultEdgeLabel(() => ({}));

  const sortedNodes = [...nodes].sort((left, right) => left.id.localeCompare(right.id));
  const heights = new Map<string, number>();
  for (const node of sortedNodes) {
    const width = node.width ?? FLOWMAP_NODE_WIDTH;
    const height = node.height ?? FLOWMAP_NODE_HEIGHT;
    heights.set(node.id, height);
    graph.setNode(node.id, { width, height });
  }

  const seenPairs = new Set<string>();
  const sortedEdges = [...edges].sort((left, right) => {
    const sourceCmp = left.source.localeCompare(right.source);
    return sourceCmp !== 0 ? sourceCmp : left.target.localeCompare(right.target);
  });
  for (const edge of sortedEdges) {
    if (edge.source === edge.target) continue;
    if (!graph.hasNode(edge.source) || !graph.hasNode(edge.target)) continue;
    const pairKey = `${edge.source}\u0000${edge.target}`;
    if (seenPairs.has(pairKey)) continue;
    seenPairs.add(pairKey);
    graph.setEdge(edge.source, edge.target);
  }

  dagre.layout(graph);

  const positions = new Map<string, FlowMapLayoutPosition>();
  let maxX = 0;
  let maxY = 0;
  for (const node of sortedNodes) {
    const placed = graph.node(node.id) as { x?: number; y?: number } | undefined;
    const width = node.width ?? FLOWMAP_NODE_WIDTH;
    const height = heights.get(node.id) ?? FLOWMAP_NODE_HEIGHT;
    const centerX = typeof placed?.x === "number" ? placed.x : 0;
    const centerY = typeof placed?.y === "number" ? placed.y : 0;
    const x = roundCoordinate(centerX - width / 2);
    const y = roundCoordinate(centerY - height / 2);
    positions.set(node.id, { x, y });
    maxX = Math.max(maxX, x + width);
    maxY = Math.max(maxY, y + height);
  }

  return { positions, width: Math.ceil(maxX), height: Math.ceil(maxY) };
}

/**
 * Deterministic dagre layout with a bounded LRU cache. Node and edge insertion order is sorted so
 * the same focus graph always produces the same coordinates.
 */
export function layoutFlowGraph(
  nodes: readonly FlowMapLayoutNode[],
  edges: readonly FlowMapLayoutEdge[],
  direction: FlowMapLayoutDirection = "TB",
): FlowMapLayoutResult {
  const key = layoutCacheKey(nodes, edges, direction);
  const cached = layoutCache.get(key);
  if (cached) {
    layoutCache.delete(key);
    layoutCache.set(key, cached);
    return cached;
  }
  const result = computeLayout(nodes, edges, direction);
  layoutCache.set(key, result);
  if (layoutCache.size > LAYOUT_CACHE_LIMIT) {
    const oldest = layoutCache.keys().next().value;
    if (oldest !== undefined) layoutCache.delete(oldest);
  }
  return result;
}

export function clearFlowMapLayoutCache(): void {
  layoutCache.clear();
}
