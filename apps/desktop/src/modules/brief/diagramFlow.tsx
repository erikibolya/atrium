import * as React from "react";
import {
  Background,
  BackgroundVariant,
  BaseEdge,
  Controls,
  Handle,
  MiniMap,
  ReactFlow,
  MarkerType,
  Position,
  getBezierPath,
  type Edge,
  type EdgeProps,
  type EdgeTypes,
  type Node,
  type NodeProps,
  type NodeTypes,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";

import { cn } from "@atrium/ui";

import type { BriefWorkspaceDiagram } from "./types";
import {
  diagramKindStyle,
  layoutDiagramNodes,
  normalizeDiagramNodeKind,
  type DiagramNodeKind,
} from "./diagramLayout";
import { DIAGRAM_NODE_HEIGHT, DIAGRAM_NODE_WIDTH } from "./workspace";

export type BriefDiagramFlowNodeData = {
  title: string;
  text?: string;
  group?: string;
  kind: DiagramNodeKind;
  selected: boolean;
  stepActive: boolean;
  onSelect: (id: string) => void;
} & Record<string, unknown>;

export type BriefDiagramFlowNode = Node<BriefDiagramFlowNodeData, "briefDiagram">;

export type BriefDiagramFlowEdgeData = {
  label: string;
  kind: string;
  stepActive: boolean;
} & Record<string, unknown>;

export type BriefDiagramFlowEdge = Edge<BriefDiagramFlowEdgeData, "briefDiagram">;

const HANDLE_SIZE = 8;

const FLOW_STYLE = {
  "--xy-edge-stroke": "var(--atrium-node-border)",
  "--xy-edge-stroke-width": "1.5",
  "--xy-edge-stroke-selected": "var(--atrium-node-selected)",
  "--xy-background-color": "var(--atrium-bg-canvas)",
  "--xy-node-background-color": "var(--atrium-node-bg)",
  "--xy-node-border": "1px solid var(--atrium-node-border)",
  "--xy-node-color": "var(--atrium-node-text)",
  "--xy-minimap-background-color": "var(--atrium-bg-panel)",
  "--xy-minimap-mask-background-color": "var(--atrium-bg-scrim)",
  "--xy-minimap-mask-stroke-color": "var(--atrium-border-strong)",
  "--xy-minimap-node-background-color": "var(--atrium-node-border)",
  "--xy-controls-button-background-color": "var(--atrium-bg-panel)",
  "--xy-controls-button-background-color-hover": "var(--atrium-bg-hover)",
  "--xy-controls-button-color": "var(--atrium-text-primary)",
  "--xy-controls-button-border-color": "var(--atrium-border-subtle)",
  "--xy-attribution-background-color": "var(--atrium-bg-panel)",
  "--xy-edge-label-background-color": "var(--atrium-bg-panel)",
  "--xy-edge-label-color": "var(--atrium-text-secondary)",
} as React.CSSProperties;

function BriefDiagramNodeComponent({
  id,
  data,
}: NodeProps<BriefDiagramFlowNode>) {
  const style = diagramKindStyle(data.kind);
  const isActive = data.stepActive;
  const isSelected = data.selected;
  const isHighlighted = isActive || isSelected;
  return (
    <div
      role="button"
      tabIndex={0}
      aria-label={data.title || id}
      aria-pressed={isSelected}
      data-diagram-node={id}
      data-diagram-kind={data.kind}
      className={cn(
        "relative flex h-full w-full flex-col justify-center gap-0.5 overflow-hidden border px-2.5 py-1.5 text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-focus-ring",
        style.radiusClass,
      )}
      style={{
        borderColor: isHighlighted ? "var(--atrium-node-selected)" : style.border,
        borderStyle: style.borderStyle ?? "solid",
        borderWidth: isActive ? 3 : isSelected ? 2 : 1,
        backgroundColor: isActive ? "var(--atrium-bg-selected)" : style.background,
        boxShadow: isHighlighted ? "0 0 0 1px var(--atrium-node-selected)" : undefined,
      }}
      onClick={() => data.onSelect(id)}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          event.stopPropagation();
          data.onSelect(id);
        }
      }}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <span
          aria-hidden="true"
          className="size-1.5 shrink-0 rounded-full"
          style={{ backgroundColor: style.accent }}
        />
        <span
          className="min-w-0 truncate text-[11px] font-semibold"
          style={{ color: "var(--atrium-node-text)" }}
        >
          {data.title || id}
        </span>
      </div>
      {data.text ? (
        <span className="line-clamp-2 text-[9px] leading-tight text-secondary">{data.text}</span>
      ) : null}
      {data.group ? (
        <span className="truncate text-[8px] uppercase tracking-wide text-muted">{data.group}</span>
      ) : null}
      <Handle
        id="target"
        type="target"
        position={Position.Left}
        isConnectable={false}
        className="!border-0 !bg-transparent !opacity-0"
        style={{ width: HANDLE_SIZE, height: HANDLE_SIZE, opacity: 0, pointerEvents: "none" }}
      />
      <Handle
        id="source"
        type="source"
        position={Position.Right}
        isConnectable={false}
        className="!border-0 !bg-transparent !opacity-0"
        style={{ width: HANDLE_SIZE, height: HANDLE_SIZE, opacity: 0, pointerEvents: "none" }}
      />
    </div>
  );
}

const BriefDiagramNode = React.memo(BriefDiagramNodeComponent);

function BriefDiagramEdgeComponent({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  markerEnd,
  markerStart,
  data,
}: EdgeProps<BriefDiagramFlowEdge>) {
  const [edgePath, labelX, labelY] = getBezierPath({
    sourceX,
    sourceY,
    sourcePosition,
    targetX,
    targetY,
    targetPosition,
  });
  const active = Boolean(data?.stepActive);
  const label = data?.label ?? "";
  const stroke = active ? "var(--atrium-node-selected)" : "var(--atrium-node-border)";
  const labelWidth = Math.max(26, label.length * 5.8 + 12);
  return (
    <>
      <BaseEdge
        id={id}
        path={edgePath}
        markerEnd={markerEnd}
        markerStart={markerStart}
        interactionWidth={16}
        style={{ stroke, strokeWidth: active ? 2.5 : 1.5 }}
      />
      {label ? (
        <g
          transform={`translate(${labelX}, ${labelY})`}
          data-brief-edge-label={id}
          style={{ pointerEvents: "none" }}
        >
          <rect
            x={-labelWidth / 2}
            y={-9}
            width={labelWidth}
            height={18}
            rx={4}
            strokeWidth={1}
            style={{
              fill: "var(--atrium-bg-panel)",
              stroke: active ? "var(--atrium-node-selected)" : "var(--atrium-border-subtle)",
            }}
          />
          <text
            textAnchor="middle"
            dominantBaseline="central"
            fontSize={10}
            style={{ fill: "var(--atrium-text-secondary)" }}
          >
            {label}
          </text>
        </g>
      ) : null}
    </>
  );
}

const BriefDiagramEdge = React.memo(BriefDiagramEdgeComponent);

const DIAGRAM_NODE_TYPES: NodeTypes = {
  briefDiagram: BriefDiagramNode as unknown as NodeTypes[string],
};

const DIAGRAM_EDGE_TYPES: EdgeTypes = {
  briefDiagram: BriefDiagramEdge as unknown as EdgeTypes[string],
};

export interface BriefDiagramCanvasProps {
  diagram: BriefWorkspaceDiagram;
  selectedNodeId: string | null;
  activeStepId: string | null;
  activeEdgeIds: ReadonlySet<string>;
  canvasLabel: string;
  onSelectNode: (nodeId: string) => void;
}

export function BriefDiagramCanvas({
  diagram,
  selectedNodeId,
  activeStepId,
  activeEdgeIds,
  canvasLabel,
  onSelectNode,
}: BriefDiagramCanvasProps) {
  const layout = React.useMemo(() => layoutDiagramNodes(diagram), [diagram]);

  const nodes = React.useMemo<BriefDiagramFlowNode[]>(() => {
    return (diagram.nodes ?? []).map((node) => {
      const box = layout.boxes.get(node.id) ?? {
        x: 0,
        y: 0,
        width: DIAGRAM_NODE_WIDTH,
        height: DIAGRAM_NODE_HEIGHT,
      };
      const kind = normalizeDiagramNodeKind(node.kind, diagram.kind);
      const isSelected = selectedNodeId === node.id;
      const isStepActive = activeStepId === node.id;
      const domAttributes = {
        "data-brief-node-id": node.id,
        "data-diagram-node-id": node.id,
        "data-node-title": node.title,
        "data-node-kind": kind,
        "data-node-selected": isSelected ? "true" : "false",
        "data-node-highlighted": isSelected || isStepActive ? "true" : "false",
        "data-node-step-active": isStepActive ? "true" : "false",
        "data-node-x": String(box.x),
        "data-node-y": String(box.y),
      } as NonNullable<BriefDiagramFlowNode["domAttributes"]>;
      return {
        id: node.id,
        type: "briefDiagram" as const,
        position: { x: box.x, y: box.y },
        width: box.width,
        height: box.height,
        measured: { width: box.width, height: box.height },
        handles: [
          {
            id: "target",
            type: "target" as const,
            position: Position.Left,
            x: 0,
            y: box.height / 2 - HANDLE_SIZE / 2,
            width: HANDLE_SIZE,
            height: HANDLE_SIZE,
          },
          {
            id: "source",
            type: "source" as const,
            position: Position.Right,
            x: box.width - HANDLE_SIZE,
            y: box.height / 2 - HANDLE_SIZE / 2,
            width: HANDLE_SIZE,
            height: HANDLE_SIZE,
          },
        ],
        focusable: false,
        selectable: true,
        draggable: false,
        connectable: false,
        selected: isSelected,
        ariaLabel: node.title || node.id,
        className: "brief-diagram-node nopan nodrag",
        domAttributes,
        data: {
          title: node.title,
          text: node.text,
          group: node.group,
          kind,
          selected: isSelected,
          stepActive: isStepActive,
          onSelect: onSelectNode,
        },
      };
    });
  }, [diagram, layout, selectedNodeId, activeStepId, onSelectNode]);

  const edges = React.useMemo<BriefDiagramFlowEdge[]>(() => {
    const nodeIds = new Set((diagram.nodes ?? []).map((node) => node.id));
    return (diagram.edges ?? [])
      .filter((edge) => nodeIds.has(edge.from) && nodeIds.has(edge.to))
      .map((edge) => {
        const active = activeEdgeIds.has(edge.id);
        const label = edge.label ?? "";
        const domAttributes = {
          "data-brief-edge": edge.id,
          "data-diagram-edge-id": edge.id,
          "data-edge-from": edge.from,
          "data-edge-to": edge.to,
          "data-edge-kind": edge.kind ?? "flow",
          "data-edge-label": label,
          "data-edge-step-active": active ? "true" : "false",
        } as NonNullable<BriefDiagramFlowEdge["domAttributes"]>;
        return {
          id: edge.id,
          source: edge.from,
          target: edge.to,
          sourceHandle: "source",
          targetHandle: "target",
          type: "briefDiagram" as const,
          selected: false,
          focusable: false,
          ariaLabel: label
            ? `${edge.from} to ${edge.to}: ${label}`
            : `${edge.from} to ${edge.to}`,
          markerEnd: {
            type: MarkerType.ArrowClosed,
            width: 16,
            height: 16,
            color: active ? "var(--atrium-node-selected)" : "var(--atrium-node-border)",
          },
          domAttributes,
          data: {
            label,
            kind: edge.kind ?? "flow",
            stepActive: active,
          },
        };
      });
  }, [diagram, activeEdgeIds]);

  const handleNodeClick = React.useCallback(
    (_event: React.MouseEvent, node: BriefDiagramFlowNode) => {
      onSelectNode(node.id);
    },
    [onSelectNode],
  );

  return (
    <div
      role="region"
      aria-label={canvasLabel}
      data-brief-diagram={diagram.id}
      data-brief-diagram-canvas={diagram.id}
      data-brief-diagram-kind={diagram.kind ?? ""}
      data-brief-diagram-layout={layout.source}
      className="brief-diagram-canvas h-[520px] w-full overflow-hidden rounded-sm border border-subtle bg-canvas"
      style={FLOW_STYLE}
    >
      <ReactFlow
        key={diagram.id}
        nodes={nodes}
        edges={edges}
        nodeTypes={DIAGRAM_NODE_TYPES}
        edgeTypes={DIAGRAM_EDGE_TYPES}
        onNodeClick={handleNodeClick}
        fitView
        fitViewOptions={{ padding: 0.18, maxZoom: 1.1 }}
        minZoom={0.2}
        maxZoom={2}
        nodesDraggable={false}
        nodesConnectable={false}
        nodesFocusable={false}
        edgesFocusable={false}
        elementsSelectable={false}
        panOnDrag
        zoomOnScroll
        attributionPosition="top-right"
      >
        <Background
          variant={BackgroundVariant.Dots}
          gap={20}
          size={1}
          color="var(--atrium-border-subtle)"
        />
        <Controls showInteractive={false} position="bottom-left" />
        <MiniMap
          pannable
          zoomable
          position="bottom-right"
          nodeColor="var(--atrium-node-border)"
          nodeStrokeColor="var(--atrium-node-selected)"
          maskColor="var(--atrium-bg-scrim)"
          maskStrokeColor="var(--atrium-border-strong)"
          style={{
            width: 132,
            height: 84,
            backgroundColor: "var(--atrium-bg-panel)",
            border: "1px solid var(--atrium-border-subtle)",
          }}
        />
      </ReactFlow>
    </div>
  );
}
