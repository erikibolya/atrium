import type { BadgeVariant } from "@atrium/ui";

import type { BriefMessageKey } from "./catalog";
import type { BriefSpecIndex } from "./spec";
import type {
  BriefWorkspaceDiagram,
  BriefWorkspaceDiagramEdge,
  BriefWorkspaceDiagramNode,
  BriefWorkspaceOverview,
  BriefWorkspacePlan,
  BriefWorkspacePrototype,
  BriefWorkspaceView,
} from "./types";

export type WorkspaceTranslate = (
  key: BriefMessageKey,
  params?: Record<string, string | number>,
) => string;

export interface WorkspaceSectionProps {
  designAction?: (nodeId: string, screen: string) => React.ReactNode;
  workspace: BriefWorkspaceView;
  mapIndex?: BriefSpecIndex;
  t: WorkspaceTranslate;
  disabled?: boolean;
  onChange: (next: BriefWorkspaceView) => void;
  /** Shared node selection across the Functional map and Catalog tabs (optional for legacy). */
  selectedNodeId?: string | null;
  selectedFrame?: number;
  onSelectNode?: (nodeId: string | null, frame?: number) => void;
  /** Request from the Overview app cards to open Catalog pre-filtered to one application. */
  appFilterRequest?: { appKey: string; nonce: number } | null;
}

export function cloneWorkspace(workspace?: BriefWorkspaceView | null): BriefWorkspaceView {
  if (!workspace || typeof workspace !== "object") return {};
  return JSON.parse(JSON.stringify(workspace)) as BriefWorkspaceView;
}

export function mutateWorkspace(
  workspace: BriefWorkspaceView,
  mutator: (draft: BriefWorkspaceView) => void,
): BriefWorkspaceView {
  const next = cloneWorkspace(workspace);
  mutator(next);
  return next;
}

function prototypeHasContent(prototype: BriefWorkspacePrototype | null | undefined): boolean {
  if (!prototype || typeof prototype !== "object") return false;
  return Boolean(
    (prototype.html ?? "").trim().length > 0 ||
      (prototype.title ?? "").trim().length > 0 ||
      (prototype.id ?? "").trim().length > 0 ||
      (prototype.notes ?? "").trim().length > 0 ||
      (prototype.screens?.length ?? 0) > 0,
  );
}

function planHasContent(plan: BriefWorkspacePlan | null | undefined): boolean {
  if (!plan || typeof plan !== "object") return false;
  return Boolean(
    (plan.status ?? "").trim().length > 0 ||
      (plan.milestones?.length ?? 0) > 0 ||
      (plan.waves?.length ?? 0) > 0 ||
      (plan.tasks?.length ?? 0) > 0,
  );
}

function overviewHasContent(overview: BriefWorkspaceOverview | undefined): boolean {
  if (!overview || typeof overview !== "object") return false;
  return Boolean(
    (overview.summary ?? "").trim().length > 0 ||
      (overview.apps?.length ?? 0) > 0 ||
      (overview.tech_stack?.length ?? 0) > 0 ||
      (overview.constraints?.length ?? 0) > 0 ||
      (overview.sources?.length ?? 0) > 0,
  );
}

/**
 * True when the workspace document carries any renderable briefing content. Legacy briefs use an
 * empty `{}` workspace and keep opening in the classic graph editor.
 */
export function workspaceHasContent(workspace?: BriefWorkspaceView | null): boolean {
  if (!workspace || typeof workspace !== "object") return false;
  if (overviewHasContent(workspace.overview)) return true;
  if ((workspace.steps?.length ?? 0) > 0) return true;
  if ((workspace.diagrams?.length ?? 0) > 0) return true;
  if ((workspace.data_models?.length ?? 0) > 0) return true;
  if (prototypeHasContent(workspace.prototype)) return true;
  if (planHasContent(workspace.plan)) return true;
  if ((workspace.spec_nodes?.length ?? 0) > 0) return true;
  if ((workspace.spec_edges?.length ?? 0) > 0) return true;
  if ((workspace.screens?.length ?? 0) > 0) return true;
  if ((workspace.overview?.open_questions?.length ?? 0) > 0) return true;
  if (workspace.app_scope) return true;
  return false;
}

export function linesFromText(value: string): string[] {
  return value
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

export function textFromLines(values: string[] | undefined): string {
  return (values ?? []).join("\n");
}

export function nextWorkspaceId(prefix: string, existing: Iterable<string>): string {
  const taken = new Set(existing);
  for (let index = 1; index < 10_000; index += 1) {
    const candidate = `${prefix}-${index}`;
    if (!taken.has(candidate)) return candidate;
  }
  return `${prefix}-${Date.now()}`;
}

/** Only absolute http(s) URLs may become clickable links; everything else stays plain text. */
export function safeHttpUrl(value?: string | null): string | null {
  const raw = (value ?? "").trim();
  if (!raw) return null;
  try {
    const parsed = new URL(raw);
    if (parsed.protocol === "http:" || parsed.protocol === "https:") return raw;
  } catch {
    return null;
  }
  return null;
}

export const PROTOTYPE_CSP =
  "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src 'none'";

export const PROTOTYPE_CSP_META = `<meta http-equiv="Content-Security-Policy" content="${PROTOTYPE_CSP}">`;
export const PROTOTYPE_PREVIEW_MAX_BYTES = 45 * 1024;
export const PROTOTYPE_PROTOCOL_SCHEME = "atriumproto";

/**
 * Injects a restrictive CSP meta into the prototype document head when missing. Prototype HTML is
 * rendered from the dedicated `atriumproto:` preview protocol in a sandboxed iframe that never
 * receives `allow-same-origin` (see `apps/desktop/src-tauri/src/prototype.rs`).
 */
export function buildPrototypeSrcDoc(html: string): string {
  const source = html ?? "";
  if (/http-equiv\s*=\s*["']?content-security-policy/i.test(source)) return source;
  const headOpen = /<head\b[^>]*>/i.exec(source);
  if (headOpen && typeof headOpen.index === "number") {
    const insertAt = headOpen.index + headOpen[0].length;
    return `${source.slice(0, insertAt)}${PROTOTYPE_CSP_META}${source.slice(insertAt)}`;
  }
  if (/<html\b[^>]*>/i.test(source)) {
    return source.replace(
      /<html\b[^>]*>/i,
      (match) => `${match}<head>${PROTOTYPE_CSP_META}</head>`,
    );
  }
  return `<!doctype html><html><head>${PROTOTYPE_CSP_META}</head><body>${source}</body></html>`;
}

export function prototypeHtmlBytes(html: string): number {
  return new TextEncoder().encode(html ?? "").length;
}

export function encodePrototypePayload(html: string): string {
  const bytes = new TextEncoder().encode(html ?? "");
  let binary = "";
  const chunk = 0x8000;
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode(...bytes.subarray(index, index + chunk));
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

export function defaultPrototypeProtocolBase(): string {
  const userAgent = typeof navigator !== "undefined" ? navigator.userAgent : "";
  return /Windows|Android/i.test(userAgent)
    ? `http://${PROTOTYPE_PROTOCOL_SCHEME}.localhost`
    : `${PROTOTYPE_PROTOCOL_SCHEME}://localhost`;
}

/**
 * Builds the custom-protocol URL for a prototype document. The document is served by the Tauri
 * shell with its own CSP header instead of inheriting the app document CSP via `srcdoc`.
 */
export function buildPrototypeFrameUrl(
  html: string,
  base: string = defaultPrototypeProtocolBase(),
): string {
  return `${base.replace(/\/$/, "")}/preview?p=${encodePrototypePayload(html)}`;
}

export const DIAGRAM_WIDTH = 900;
export const DIAGRAM_HEIGHT = 520;
export const DIAGRAM_NODE_WIDTH = 168;
export const DIAGRAM_NODE_HEIGHT = 64;

export interface DiagramNodeBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, value));
}

function defaultNodeCenter(index: number): { x: number; y: number } {
  const columns = 3;
  const column = index % columns;
  const row = Math.floor(index / columns);
  return {
    x: 150 + column * 300,
    y: 90 + row * 150,
  };
}

/** Deterministic node boxes. Accepts either normalized (0..1) or pixel-like x/y values. */
export function diagramNodeBoxes(
  diagram: BriefWorkspaceDiagram,
): Map<string, DiagramNodeBox> {
  const nodes = diagram.nodes ?? [];
  const boxes = new Map<string, DiagramNodeBox>();
  const hasCoordinates = nodes.some(
    (node) =>
      typeof node.x === "number" &&
      Number.isFinite(node.x) &&
      typeof node.y === "number" &&
      Number.isFinite(node.y),
  );
  const normalized =
    hasCoordinates &&
    nodes.every(
      (node) =>
        typeof node.x !== "number" ||
        typeof node.y !== "number" ||
        (node.x >= 0 && node.x <= 1 && node.y >= 0 && node.y <= 1),
    );
  const halfWidth = DIAGRAM_NODE_WIDTH / 2;
  const halfHeight = DIAGRAM_NODE_HEIGHT / 2;
  nodes.forEach((node, index) => {
    const fallback = defaultNodeCenter(index);
    let centerX: number;
    let centerY: number;
    if (typeof node.x === "number" && typeof node.y === "number" && Number.isFinite(node.x) && Number.isFinite(node.y)) {
      if (normalized) {
        centerX = 40 + clamp(node.x, 0, 1) * (DIAGRAM_WIDTH - 80);
        centerY = 40 + clamp(node.y, 0, 1) * (DIAGRAM_HEIGHT - 80);
      } else {
        centerX = clamp(node.x, halfWidth + 8, DIAGRAM_WIDTH - halfWidth - 8);
        centerY = clamp(node.y, halfHeight + 8, DIAGRAM_HEIGHT - halfHeight - 8);
      }
    } else {
      centerX = fallback.x;
      centerY = fallback.y;
    }
    boxes.set(node.id, {
      x: centerX - halfWidth,
      y: centerY - halfHeight,
      width: DIAGRAM_NODE_WIDTH,
      height: DIAGRAM_NODE_HEIGHT,
    });
  });
  return boxes;
}

function boxBoundaryToward(from: DiagramNodeBox, target: DiagramNodeBox) {
  const fromX = from.x + from.width / 2;
  const fromY = from.y + from.height / 2;
  const toX = target.x + target.width / 2;
  const toY = target.y + target.height / 2;
  const dx = toX - fromX;
  const dy = toY - fromY;
  if (dx === 0 && dy === 0) return { x: fromX, y: fromY };
  const scaleX = dx !== 0 ? from.width / 2 / Math.abs(dx) : Number.POSITIVE_INFINITY;
  const scaleY = dy !== 0 ? from.height / 2 / Math.abs(dy) : Number.POSITIVE_INFINITY;
  const scale = Math.min(scaleX, scaleY);
  return { x: fromX + dx * scale, y: fromY + dy * scale };
}

export function diagramEdgePoints(
  from: DiagramNodeBox,
  to: DiagramNodeBox,
): { x1: number; y1: number; x2: number; y2: number } {
  const start = boxBoundaryToward(from, to);
  const end = boxBoundaryToward(to, from);
  return { x1: start.x, y1: start.y, x2: end.x, y2: end.y };
}

/** Ordered node ids for step-through playback (follows edges, then appends leftovers). */
export function diagramStepOrder(diagram: BriefWorkspaceDiagram): string[] {
  const nodes: BriefWorkspaceDiagramNode[] = diagram.nodes ?? [];
  const ids = nodes.map((node) => node.id);
  if (ids.length === 0) return [];
  const idSet = new Set(ids);
  const incoming = new Set<string>();
  const outgoing = new Map<string, string[]>();
  for (const edge of diagram.edges ?? []) {
    if (!idSet.has(edge.from) || !idSet.has(edge.to)) continue;
    incoming.add(edge.to);
    const list = outgoing.get(edge.from) ?? [];
    list.push(edge.to);
    outgoing.set(edge.from, list);
  }
  const roots = ids.filter((id) => !incoming.has(id));
  const starts = roots.length > 0 ? roots : [ids[0]!];
  const visited = new Set<string>();
  const order: string[] = [];
  const walk = (start: string) => {
    let current: string | undefined = start;
    while (current && !visited.has(current)) {
      visited.add(current);
      order.push(current);
      const next: string | undefined = (outgoing.get(current) ?? []).find(
        (candidate) => !visited.has(candidate),
      );
      current = next;
    }
  };
  for (const start of starts) walk(start);
  for (const id of ids) {
    if (!visited.has(id)) walk(id);
  }
  return order;
}

const STATE_KEY_BY_VALUE: Record<string, BriefMessageKey> = {
  todo: "brief.env.state.todo",
  in_progress: "brief.env.state.in_progress",
  done: "brief.env.state.done",
  partial: "brief.env.state.partial",
  needs_decision: "brief.env.state.needs_decision",
  ready: "brief.env.state.ready",
  locked: "brief.env.state.locked",
  planned: "brief.env.state.planned",
  blocked: "brief.env.state.blocked",
  draft: "brief.env.state.draft",
  approved: "brief.env.state.approved",
  materialized: "brief.env.state.materialized",
  pending: "brief.env.state.pending",
};

export function workspaceStateLabel(t: WorkspaceTranslate, state?: string | null): string {
  const value = (state ?? "").trim();
  if (!value) return "";
  const key = STATE_KEY_BY_VALUE[value];
  return key ? t(key) : value;
}

export function workspaceStateTone(state?: string | null): BadgeVariant {
  switch ((state ?? "").trim()) {
    case "done":
    case "approved":
    case "materialized":
      return "success";
    case "in_progress":
    case "ready":
      return "info";
    case "partial":
    case "needs_decision":
      return "warning";
    case "blocked":
      return "danger";
    default:
      return "neutral";
  }
}

export function stepStatusTone(status?: string | null): BadgeVariant {
  return workspaceStateTone(status);
}

export function stepStatusLabel(
  t: WorkspaceTranslate,
  status?: string | null,
): string {
  const value = (status ?? "todo").trim() || "todo";
  const key = `brief.env.steps.status.${value}` as BriefMessageKey;
  if (
    value === "todo" ||
    value === "in_progress" ||
    value === "done" ||
    value === "partial" ||
    value === "needs_decision"
  ) {
    return t(key);
  }
  return workspaceStateLabel(t, value);
}

export function cardinalityLabel(
  t: WorkspaceTranslate,
  cardinality?: string | null,
  short = false,
): string {
  const value =
    cardinality === "one_to_one" ||
    cardinality === "one_to_many" ||
    cardinality === "many_to_many" ||
    cardinality === "many_to_one"
      ? cardinality
      : "one_to_many";
  return short
    ? t(`brief.env.data.cardShort.${value}` as BriefMessageKey)
    : t(`brief.env.data.card.${value}` as BriefMessageKey);
}

export function cardinalityShort(value?: string | null): string {
  switch (value) {
    case "one_to_one":
      return "1 : 1";
    case "many_to_many":
      return "N : M";
    case "many_to_one":
      return "N : 1";
    default:
      return "1 : N";
  }
}

export function diagramKindLabel(t: WorkspaceTranslate, kind?: string | null): string {
  switch (kind) {
    case "application_flow":
      return t("brief.env.diagrams.kind.application_flow");
    case "algorithm":
      return t("brief.env.diagrams.kind.algorithm");
    case "state_machine":
      return t("brief.env.diagrams.kind.state_machine");
    case "dependency":
      return t("brief.env.diagrams.kind.dependency");
    default:
      return kind ?? "";
  }
}

export function isStepThroughDiagram(diagram: BriefWorkspaceDiagram | null | undefined): boolean {
  return diagram?.kind === "algorithm" || diagram?.kind === "state_machine";
}

export function diagramNodeById(
  diagram: BriefWorkspaceDiagram,
  nodeId: string | null,
): BriefWorkspaceDiagramNode | null {
  if (!nodeId) return null;
  return (diagram.nodes ?? []).find((node) => node.id === nodeId) ?? null;
}

export function diagramEdgeById(
  diagram: BriefWorkspaceDiagram,
  edgeId: string | null,
): BriefWorkspaceDiagramEdge | null {
  if (!edgeId) return null;
  return (diagram.edges ?? []).find((edge) => edge.id === edgeId) ?? null;
}
