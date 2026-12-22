import dagre from "@dagrejs/dagre";

import type {
  BriefWorkspaceDiagram,
  BriefWorkspaceDiagramKind,
  BriefWorkspaceDiagramNode,
} from "./types";
import {
  DIAGRAM_HEIGHT,
  DIAGRAM_NODE_HEIGHT,
  DIAGRAM_NODE_WIDTH,
  DIAGRAM_WIDTH,
  type DiagramNodeBox,
} from "./workspace";

/** Normalized visual node kinds supported by the curated diagram canvas. */
export type DiagramNodeKind =
  | "start"
  | "process"
  | "decision"
  | "state"
  | "screen"
  | "end"
  | "data"
  | "external"
  | "note"
  | "module";

const DIAGRAM_NODE_KINDS: ReadonlySet<string> = new Set<DiagramNodeKind>([
  "start",
  "process",
  "decision",
  "state",
  "screen",
  "end",
  "data",
  "external",
  "note",
  "module",
]);

const KIND_ALIASES: Record<string, DiagramNodeKind> = {
  begin: "start",
  entry: "start",
  entrypoint: "start",
  trigger: "start",
  initial: "start",
  exit: "end",
  finish: "end",
  terminal: "end",
  final: "end",
  step: "process",
  action: "process",
  task: "process",
  operation: "process",
  api: "process",
  service: "process",
  backend: "process",
  server: "process",
  condition: "decision",
  branch: "decision",
  rule: "decision",
  choice: "decision",
  gateway: "decision",
  status: "state",
  machine: "state",
  page: "screen",
  view: "screen",
  ui: "screen",
  frontend: "screen",
  browser: "screen",
  database: "data",
  db: "data",
  store: "data",
  storage: "data",
  entity: "data",
  integration: "external",
  thirdparty: "external",
  annotation: "note",
  app: "module",
  component: "module",
};

export interface DiagramKindStyle {
  accent: string;
  border: string;
  background: string;
  radiusClass: string;
  borderStyle?: "dashed" | "solid";
}

/** Token-only styling for each visual node kind. Never use raw color literals here. */
const DIAGRAM_KIND_STYLES: Record<DiagramNodeKind, DiagramKindStyle> = {
  start: {
    accent: "var(--atrium-node-success)",
    border: "var(--atrium-node-success)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-full",
  },
  process: {
    accent: "var(--atrium-node-border)",
    border: "var(--atrium-node-border)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-lg",
  },
  decision: {
    accent: "var(--atrium-node-warning)",
    border: "var(--atrium-node-warning)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-md",
  },
  state: {
    accent: "var(--atrium-info)",
    border: "var(--atrium-info)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-md",
  },
  screen: {
    accent: "var(--atrium-brand)",
    border: "var(--atrium-brand)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-lg",
  },
  end: {
    accent: "var(--atrium-node-danger)",
    border: "var(--atrium-node-danger)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-full",
  },
  data: {
    accent: "var(--atrium-node-running)",
    border: "var(--atrium-node-running)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-sm",
  },
  external: {
    accent: "var(--atrium-border-strong)",
    border: "var(--atrium-border-strong)",
    background: "var(--atrium-bg-panel-raised)",
    radiusClass: "rounded-lg",
    borderStyle: "dashed",
  },
  note: {
    accent: "var(--atrium-text-muted)",
    border: "var(--atrium-border-subtle)",
    background: "var(--atrium-bg-panel-raised)",
    radiusClass: "rounded-sm",
  },
  module: {
    accent: "var(--atrium-info-border)",
    border: "var(--atrium-info-border)",
    background: "var(--atrium-node-bg)",
    radiusClass: "rounded-md",
  },
};

export function normalizeDiagramNodeKind(
  kind: string | undefined | null,
  diagramKind?: BriefWorkspaceDiagramKind,
): DiagramNodeKind {
  const raw = (kind ?? "").trim().toLowerCase().replace(/[\s-]+/g, "_");
  if (raw) {
    if (DIAGRAM_NODE_KINDS.has(raw)) return raw as DiagramNodeKind;
    const alias = KIND_ALIASES[raw];
    if (alias) return alias;
    return "process";
  }
  switch (diagramKind) {
    case "state_machine":
      return "state";
    case "dependency":
      return "module";
    default:
      return "process";
  }
}

export function diagramKindStyle(kind: DiagramNodeKind): DiagramKindStyle {
  return DIAGRAM_KIND_STYLES[kind];
}

export interface DiagramLayoutResult {
  boxes: Map<string, DiagramNodeBox>;
  source: "coordinates" | "dagre";
  width: number;
  height: number;
}

function clampValue(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}

function hasFiniteCoordinates(node: BriefWorkspaceDiagramNode): boolean {
  return (
    typeof node.x === "number" &&
    Number.isFinite(node.x) &&
    typeof node.y === "number" &&
    Number.isFinite(node.y)
  );
}

function isNormalizedNode(node: BriefWorkspaceDiagramNode): boolean {
  return (
    hasFiniteCoordinates(node) &&
    node.x! >= 0 &&
    node.x! <= 1 &&
    node.y! >= 0 &&
    node.y! <= 1
  );
}

/**
 * Deterministic layout for curated diagrams.
 *
 * - If every node has finite coordinates, normalized (0..1) values are mapped into the logical
 *   canvas just like the legacy SVG canvas and pixel-like values are treated as node centers.
 * - Only when coordinates are missing or invalid do we fall back to dagre (LR, fixed node sizes,
 *   stable input order and edge ids) so layout stays pure and deterministic across runs.
 */
export function layoutDiagramNodes(
  diagram: BriefWorkspaceDiagram,
  width: number = DIAGRAM_WIDTH,
  height: number = DIAGRAM_HEIGHT,
): DiagramLayoutResult {
  const nodes = diagram.nodes ?? [];
  const boxes = new Map<string, DiagramNodeBox>();
  if (nodes.length === 0) {
    return { boxes, source: "coordinates", width, height };
  }

  const everyNodeHasCoordinates = nodes.every(hasFiniteCoordinates);
  if (everyNodeHasCoordinates) {
    const normalized = nodes.every(isNormalizedNode);
    const halfWidth = DIAGRAM_NODE_WIDTH / 2;
    const halfHeight = DIAGRAM_NODE_HEIGHT / 2;
    for (const node of nodes) {
      let centerX: number;
      let centerY: number;
      if (normalized) {
        centerX = 40 + clampValue(node.x!, 0, 1) * (width - 80);
        centerY = 40 + clampValue(node.y!, 0, 1) * (height - 80);
      } else {
        centerX = clampValue(node.x!, halfWidth + 8, width - halfWidth - 8);
        centerY = clampValue(node.y!, halfHeight + 8, height - halfHeight - 8);
      }
      boxes.set(node.id, {
        x: centerX - halfWidth,
        y: centerY - halfHeight,
        width: DIAGRAM_NODE_WIDTH,
        height: DIAGRAM_NODE_HEIGHT,
      });
    }
    return { boxes, source: "coordinates", width, height };
  }

  // Dagre auto-layout fallback: deterministic insertion and fixed sizes.
  const graph = new dagre.graphlib.Graph();
  graph.setGraph({
    rankdir: "LR",
    nodesep: 36,
    ranksep: 64,
    marginx: 24,
    marginy: 24,
    ranker: "network-simplex",
  });
  graph.setDefaultEdgeLabel(() => ({}));
  const nodeIds = new Set(nodes.map((node) => node.id));
  for (const node of nodes) {
    graph.setNode(node.id, {
      width: DIAGRAM_NODE_WIDTH,
      height: DIAGRAM_NODE_HEIGHT,
    });
  }
  const sortedEdges = [...(diagram.edges ?? [])].sort((left, right) =>
    left.id.localeCompare(right.id),
  );
  for (const edge of sortedEdges) {
    if (edge.from === edge.to) continue;
    if (!nodeIds.has(edge.from) || !nodeIds.has(edge.to)) continue;
    graph.setEdge(edge.from, edge.to);
  }

  let laidOut = false;
  try {
    dagre.layout(graph);
    laidOut = true;
  } catch {
    laidOut = false;
  }

  let maxX = 0;
  let maxY = 0;
  nodes.forEach((node, index) => {
    const position = laidOut
      ? (graph.node(node.id) as { x?: number; y?: number } | undefined)
      : undefined;
    let x: number;
    let y: number;
    if (
      position &&
      typeof position.x === "number" &&
      Number.isFinite(position.x) &&
      typeof position.y === "number" &&
      Number.isFinite(position.y)
    ) {
      x = position.x - DIAGRAM_NODE_WIDTH / 2;
      y = position.y - DIAGRAM_NODE_HEIGHT / 2;
    } else {
      const columns = 3;
      x = 40 + (index % columns) * (DIAGRAM_NODE_WIDTH + 48);
      y = 40 + Math.floor(index / columns) * (DIAGRAM_NODE_HEIGHT + 48);
    }
    x = Math.round(x);
    y = Math.round(y);
    boxes.set(node.id, {
      x,
      y,
      width: DIAGRAM_NODE_WIDTH,
      height: DIAGRAM_NODE_HEIGHT,
    });
    maxX = Math.max(maxX, x + DIAGRAM_NODE_WIDTH);
    maxY = Math.max(maxY, y + DIAGRAM_NODE_HEIGHT);
  });

  return {
    boxes,
    source: "dagre",
    width: Math.max(width, maxX + 24),
    height: Math.max(height, maxY + 24),
  };
}

export function diagramNodeBoxesForFlow(
  diagram: BriefWorkspaceDiagram,
): Map<string, DiagramNodeBox> {
  return layoutDiagramNodes(diagram).boxes;
}

/** Edge ids highlighted during step-through: the transition entering the active step. */
export function diagramActiveStepEdgeIds(
  diagram: BriefWorkspaceDiagram,
  activeStepId: string | null,
  previousStepId: string | null,
): Set<string> {
  const active = new Set<string>();
  if (!activeStepId) return active;
  const edges = diagram.edges ?? [];
  for (const edge of edges) {
    if (edge.to !== activeStepId) continue;
    if (!previousStepId || edge.from === previousStepId) {
      active.add(edge.id);
    }
  }
  if (active.size === 0 && previousStepId) {
    for (const edge of edges) {
      if (edge.to === activeStepId) active.add(edge.id);
    }
  }
  return active;
}
