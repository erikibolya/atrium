import * as React from "react";
import {
  AppWindow,
  BookOpen,
  Boxes,
  CircleDot,
  Database,
  ExternalLink as ExternalLinkIcon,
  FileText,
  GitBranch,
  Library,
  Link2,
  Monitor,
  Plug,
  Puzzle,
  Shield,
  Sparkles,
  Zap,
} from "lucide-react";
import {
  BaseEdge,
  EdgeLabelRenderer,
  Handle,
  Position,
  getSmoothStepPath,
  type Edge,
  type EdgeProps,
  type EdgeTypes,
  type Node,
  type NodeProps,
  type NodeTypes,
} from "@xyflow/react";
import { cn } from "@atrium/ui";
import type { LucideIcon } from "lucide-react";

export type FlowMapNodeRole = "focus" | "child" | "external";

export interface FlowMapKindMeta {
  label: string;
  badgeClass: string;
  borderClass: string;
  dotClass: string;
  icon: LucideIcon;
}

function normalizeKind(kind: string | undefined): string {
  return (kind ?? "other").trim().toLowerCase() || "other";
}

export function flowMapKindLabel(kind?: string): string {
  const normalized = normalizeKind(kind);
  return normalized
    .split(/[_\s-]+/)
    .filter(Boolean)
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}

export function flowMapKindMeta(kind?: string): FlowMapKindMeta {
  switch (normalizeKind(kind)) {
    case "portfolio":
      return {
        label: flowMapKindLabel("portfolio"),
        badgeClass: "border-brand bg-selected text-primary",
        borderClass: "border-brand",
        dotClass: "bg-brand",
        icon: Sparkles,
      };
    case "app":
      return {
        label: flowMapKindLabel("app"),
        badgeClass: "border-info-border bg-info-bg text-info",
        borderClass: "border-info-border",
        dotClass: "bg-info",
        icon: AppWindow,
      };
    case "shelf":
      return {
        label: flowMapKindLabel("shelf"),
        badgeClass: "border-info-border bg-panel-raised text-info",
        borderClass: "border-info-border",
        dotClass: "bg-info",
        icon: Library,
      };
    case "book":
      return {
        label: flowMapKindLabel("book"),
        badgeClass: "border-warning-border bg-warning-bg text-warning",
        borderClass: "border-warning-border",
        dotClass: "bg-warning",
        icon: BookOpen,
      };
    case "page":
      return {
        label: flowMapKindLabel("page"),
        badgeClass: "border-default bg-panel-raised text-primary",
        borderClass: "border-default",
        dotClass: "bg-secondary",
        icon: FileText,
      };
    case "module":
    case "feature":
      return {
        label: flowMapKindLabel(kind),
        badgeClass: "border-brand bg-selected text-primary",
        borderClass: "border-brand",
        dotClass: "bg-brand",
        icon: Puzzle,
      };
    case "screen":
      return {
        label: flowMapKindLabel("screen"),
        badgeClass: "border-success-border bg-success-bg text-success",
        borderClass: "border-success-border",
        dotClass: "bg-success",
        icon: Monitor,
      };
    case "action":
      return {
        label: flowMapKindLabel("action"),
        badgeClass: "border-brand bg-selected text-primary",
        borderClass: "border-brand",
        dotClass: "bg-brand",
        icon: Zap,
      };
    case "rule":
      return {
        label: flowMapKindLabel("rule"),
        badgeClass: "border-warning-border bg-warning-bg text-warning",
        borderClass: "border-warning-border",
        dotClass: "bg-warning",
        icon: Shield,
      };
    case "state":
      return {
        label: flowMapKindLabel("state"),
        badgeClass: "border-info-border bg-info-bg text-info",
        borderClass: "border-info-border",
        dotClass: "bg-info",
        icon: CircleDot,
      };
    case "api":
    case "integration":
      return {
        label: flowMapKindLabel(kind),
        badgeClass: "border-info-border bg-panel-raised text-info",
        borderClass: "border-info-border",
        dotClass: "bg-info",
        icon: Plug,
      };
    case "data":
      return {
        label: flowMapKindLabel("data"),
        badgeClass: "border-default bg-panel-raised text-secondary",
        borderClass: "border-default",
        dotClass: "bg-secondary",
        icon: Database,
      };
    case "decision":
      return {
        label: flowMapKindLabel("decision"),
        badgeClass: "border-warning-border bg-warning-bg text-warning",
        borderClass: "border-warning-border",
        dotClass: "bg-warning",
        icon: GitBranch,
      };
    case "external":
      return {
        label: flowMapKindLabel("external"),
        badgeClass: "border-strong bg-panel-raised text-secondary",
        borderClass: "border-strong",
        dotClass: "bg-muted",
        icon: Link2,
      };
    default:
      return {
        label: flowMapKindLabel(kind),
        badgeClass: "border-default bg-panel-raised text-secondary",
        borderClass: "border-default",
        dotClass: "bg-muted",
        icon: Boxes,
      };
  }
}

export function flowMapEdgeKindLabel(kind?: string): string {
  const normalized = (kind ?? "").trim();
  if (!normalized) return flowMapKindLabel("related");
  if (normalized === "cross_app") return "Cross-app";
  if (normalized === "navigation") return "Navigation";
  return flowMapKindLabel(normalized);
}

export interface FlowMapNodeData extends Record<string, unknown> {
  nodeId: string;
  kind: string;
  kindLabel: string;
  title: string;
  statusLabel?: string;
  appLabel?: string;
  role: FlowMapNodeRole;
  childCount: number;
  childCountLabel: string;
  externalLabel: string;
  drillLabel: string;
  ariaLabel: string;
  selected: boolean;
  onDrill?: (nodeId: string) => void;
}

export type FlowMapNodeType = Node<FlowMapNodeData, "briefMapNode">;

function FlowMapNodeComponent({
  id,
  data,
  selected,
}: NodeProps<FlowMapNodeType>) {
  const meta = flowMapKindMeta(data.kind);
  const Icon = meta.icon;
  const external = data.role === "external";
  const isSelected = Boolean(selected) || data.selected;
  return (
    <div
      data-map-node-id={id}
      data-map-node-role={data.role}
      data-map-node-kind={data.kind}
      data-map-node-selected={isSelected ? "true" : "false"}
      data-map-external={external ? "true" : "false"}
      data-map-focus-node={data.role === "focus" ? "true" : "false"}
      aria-label={data.ariaLabel}
      title={data.ariaLabel}
      className={cn(
        "flex h-full w-full flex-col gap-1 overflow-hidden rounded-md border bg-panel px-2.5 py-2 text-left transition-colors",
        meta.borderClass,
        external && "border-dashed border-strong bg-panel-raised",
        data.role === "focus" && !external && "border-2",
        isSelected && "bg-selected ring-2 ring-focus-ring",
      )}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <span
          className={cn(
            "inline-flex size-4 shrink-0 items-center justify-center rounded-sm border",
            meta.badgeClass,
          )}
        >
          <Icon className="size-2.5" aria-hidden="true" />
        </span>
        <span
          className={cn(
            "truncate rounded-sm border px-1 py-0.5 text-[9px] font-semibold uppercase leading-none tracking-wide",
            meta.badgeClass,
          )}
        >
          {data.kindLabel}
        </span>
        {external ? (
          <span className="ml-auto inline-flex shrink-0 items-center gap-0.5 rounded-sm border border-strong bg-panel-raised px-1 py-0.5 text-[9px] font-medium leading-none text-secondary">
            <ExternalLinkIcon className="size-2.5" aria-hidden="true" />
            {data.externalLabel}
          </span>
        ) : null}
      </div>
      <div className="line-clamp-2 min-w-0 break-words text-xs font-semibold leading-snug text-primary">
        {data.title}
      </div>
      <div className="mt-auto flex min-w-0 items-center justify-between gap-1">
        <span className="min-w-0 truncate text-[10px] text-secondary">
          {data.childCount > 0 ? data.childCountLabel : data.statusLabel ?? data.appLabel ?? ""}
        </span>
        {data.childCount > 0 && !external ? (
          <button
            type="button"
            data-map-drill={id}
            aria-label={`${data.drillLabel}: ${data.title}`}
            onClick={(event) => {
              event.stopPropagation();
              event.preventDefault();
              data.onDrill?.(id);
            }}
            onDoubleClick={(event) => event.stopPropagation()}
            className="nodrag nopan inline-flex shrink-0 items-center gap-0.5 rounded-sm border border-default bg-panel-raised px-1 py-0.5 text-[9px] font-medium leading-none text-secondary hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
          >
            {data.drillLabel}
          </button>
        ) : null}
      </div>
      <Handle
        type="target"
        position={Position.Top}
        isConnectable={false}
        className="!size-1.5 !border-default !bg-panel-raised"
      />
      <Handle
        type="source"
        position={Position.Bottom}
        isConnectable={false}
        className="!size-1.5 !border-default !bg-panel-raised"
      />
    </div>
  );
}

export const FlowMapNode = React.memo(FlowMapNodeComponent);

export interface FlowMapEdgeData extends Record<string, unknown> {
  label?: string;
  kind: string;
  external: boolean;
  highlighted: boolean;
}

export type FlowMapEdgeType = Edge<FlowMapEdgeData, "briefMapEdge">;

function FlowMapEdgeComponent({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  markerEnd,
  data,
}: EdgeProps<FlowMapEdgeType>) {
  const edgeData: FlowMapEdgeData = data ?? {
    kind: "related",
    external: false,
    highlighted: false,
  };
  const external = Boolean(edgeData.external);
  const highlighted = Boolean(edgeData.highlighted);
  const label = edgeData.label;
  const [path, labelX, labelY] = getSmoothStepPath({
    sourceX,
    sourceY,
    sourcePosition,
    targetX,
    targetY,
    targetPosition,
    borderRadius: 14,
  });
  const stroke = external
    ? "var(--atrium-info)"
    : highlighted
      ? "var(--atrium-brand)"
      : "var(--atrium-border-strong)";
  return (
    <g
      data-map-edge={id}
      data-map-edge-external={external ? "true" : "false"}
      data-map-edge-kind={edgeData.kind}
      data-map-edge-active={highlighted ? "true" : "false"}
    >
      <BaseEdge
        id={id}
        path={path}
        markerEnd={markerEnd}
        interactionWidth={18}
        style={{
          stroke,
          strokeWidth: external || highlighted ? 1.75 : 1.25,
          strokeDasharray: external ? "6 4" : undefined,
        }}
      />
      {label ? (
        <EdgeLabelRenderer>
          <div
            data-map-edge-label={id}
            title={label}
            style={{
              transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`,
            }}
            className={cn(
              "pointer-events-none absolute z-10 max-w-40 truncate rounded-sm border bg-panel px-1 py-0.5 text-[10px] font-medium leading-none",
              external ? "border-info-border text-info" : "border-default text-secondary",
            )}
          >
            {label}
          </div>
        </EdgeLabelRenderer>
      ) : null}
    </g>
  );
}

export const FlowMapEdge = React.memo(FlowMapEdgeComponent);

export const FLOWMAP_NODE_TYPES = {
  briefMapNode: FlowMapNode,
} as unknown as NodeTypes;

export const FLOWMAP_EDGE_TYPES = {
  briefMapEdge: FlowMapEdge,
} as unknown as EdgeTypes;

/** Token-based MiniMap colors derived from the node data, kept module-level for stable identity. */
export function flowMapMiniMapNodeColor(node: Node): string {
  const data = node.data as Partial<FlowMapNodeData> | undefined;
  if (data?.role === "external") return "var(--atrium-info)";
  if (data?.role === "focus") return "var(--atrium-brand)";
  return "var(--atrium-border-strong)";
}
