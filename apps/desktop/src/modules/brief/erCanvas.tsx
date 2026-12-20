import * as React from "react";
import {
  Background,
  BackgroundVariant,
  Controls,
  Handle,
  MarkerType,
  MiniMap,
  Position,
  ReactFlow,
  ReactFlowProvider,
  getSmoothStepPath,
  useReactFlow,
  type Edge,
  type EdgeProps,
  type EdgeTypes,
  type Node,
  type NodeHandle,
  type NodeProps,
  type NodeTypes,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { ChevronDown, ChevronRight, Maximize2, Minimize2, Search } from "lucide-react";
import { Button, Input, cn } from "@atrium/ui";

import type {
  BriefWorkspaceColumn,
  BriefWorkspaceEntity,
  BriefWorkspaceRelation,
} from "./types";
import {
  ER_BODY_PADDING,
  ER_ENTITY_WIDTH,
  ER_HANDLE_SIZE,
  ER_HEADER_HEIGHT,
  ER_ROW_HEIGHT,
  filterErEntities,
  erCardinalityLabel,
  erCardinalityMarks,
  erCardinalityShortLabel,
  erEntityHandles,
  erEntityHeight,
  erForeignKeyColumnIds,
  erRelationCount,
  erRelationHandleIds,
  layoutErGraph,
  normalizeCardinality,
} from "./er";
import type { WorkspaceTranslate } from "./workspace";

export type ErEntityNodeData = {
  entity: BriefWorkspaceEntity;
  columns: BriefWorkspaceColumn[];
  collapsed: boolean;
  columnCount: number;
  relationCount: number;
  matchedColumnIds: string[];
  fkColumnIds: string[];
  selectedColumnId: string | null;
  t: WorkspaceTranslate;
  onSelectColumn: (entityId: string, columnId: string) => void;
  onToggleCollapse: (entityId: string) => void;
};

export type ErEntityFlowNode = Node<ErEntityNodeData, "erEntity">;

export type ErRelationEdgeData = {
  cardinality: string;
  shortLabel: string;
  relationLabel: string;
  fromName: string;
  toName: string;
  sourceMark: string;
  targetMark: string;
  onSelectRelation: (relationId: string) => void;
};

export type ErRelationFlowEdge = Edge<ErRelationEdgeData, "erRelation">;

const ErEntityNode = React.memo(function ErEntityNode({
  data,
  selected,
}: NodeProps<ErEntityFlowNode>) {
  const { entity, columns, collapsed, t } = data;
  const fkIds = React.useMemo(() => new Set(data.fkColumnIds), [data.fkColumnIds]);
  const matchedIds = React.useMemo(
    () => new Set(data.matchedColumnIds),
    [data.matchedColumnIds],
  );
  const handles = React.useMemo(
    () => erEntityHandles(columns, collapsed),
    [columns, collapsed],
  );
  const entityName = entity.name || entity.id;
  const collapseLabel = collapsed
    ? `${t("brief.env.data.expand")}: ${entityName}`
    : `${t("brief.env.data.collapse")}: ${entityName}`;

  return (
    <div
      data-er-entity-id={entity.id}
      data-brief-entity-id={entity.id}
      data-entity-selected={selected ? "true" : "false"}
      data-er-collapsed={collapsed ? "true" : "false"}
      className={cn(
        "nopan nodrag relative flex h-full w-full flex-col overflow-hidden rounded-md border bg-panel text-primary shadow-sm",
        selected ? "border-node-selected ring-1 ring-node-selected" : "border-default",
      )}
    >
      <div
        className="flex shrink-0 flex-col justify-center gap-0.5 border-b border-subtle bg-panel-raised px-2"
        style={{ height: ER_HEADER_HEIGHT }}
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="min-w-0 flex-1 truncate text-xs font-semibold text-primary">
            {entityName}
          </span>
          <button
            type="button"
            data-er-collapse-toggle={entity.id}
            aria-expanded={!collapsed}
            aria-label={collapseLabel}
            title={collapseLabel}
            className="nodrag nopan inline-flex size-4 shrink-0 items-center justify-center rounded-sm text-muted hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
            onClick={(event) => {
              event.stopPropagation();
              data.onToggleCollapse(entity.id);
            }}
          >
            {collapsed ? (
              <ChevronRight className="size-3" aria-hidden="true" />
            ) : (
              <ChevronDown className="size-3" aria-hidden="true" />
            )}
          </button>
        </div>
        <div
          className="flex min-w-0 items-center gap-1.5 overflow-hidden whitespace-nowrap text-[10px] leading-none text-muted"
          data-er-entity-counts="true"
        >
          <span className="truncate">
            {t("brief.env.data.columnsCount", { count: data.columnCount })}
          </span>
          <span aria-hidden="true">·</span>
          <span className="truncate">
            {t("brief.env.data.relationsCount", { count: data.relationCount })}
          </span>
        </div>
      </div>

      {collapsed ? null : (
        <div
          className="flex min-h-0 flex-1 flex-col"
          style={{ paddingBottom: columns.length > 0 ? ER_BODY_PADDING : 0 }}
        >
          {columns.map((column) => {
            const isPk = Boolean(column.primary_key);
            const isFk = fkIds.has(column.id);
            const isUnique = Boolean(column.unique);
            const isNullable = Boolean(column.nullable);
            const isSelected = data.selectedColumnId === column.id;
            const isMatched = matchedIds.has(column.id);
            const columnLabel = [
              column.name,
              column.data_type,
              isPk ? t("brief.env.data.primaryKey") : null,
              isFk ? t("brief.env.data.foreignKey") : null,
              isUnique ? t("brief.env.data.unique") : null,
              isNullable ? t("brief.env.data.nullable") : null,
            ]
              .filter(Boolean)
              .join(" ");
            return (
              <button
                key={column.id}
                type="button"
                data-brief-er-column-id={column.id}
                data-er-column-id={column.id}
                data-column-pk={isPk ? "true" : "false"}
                data-column-fk={isFk ? "true" : "false"}
                data-column-unique={isUnique ? "true" : "false"}
                data-column-nullable={isNullable ? "true" : "false"}
                data-er-column-selected={isSelected ? "true" : "false"}
                aria-label={columnLabel}
                className={cn(
                  "nodrag nopan flex w-full shrink-0 items-center gap-1 border-b border-subtle px-2 text-left text-[10px] leading-none last:border-b-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                  isSelected
                    ? "bg-selected text-primary"
                    : isMatched
                      ? "bg-info-bg text-primary"
                      : "text-primary hover:bg-hover",
                )}
                style={{ height: ER_ROW_HEIGHT }}
                onClick={(event) => {
                  event.stopPropagation();
                  data.onSelectColumn(entity.id, column.id);
                }}
              >
                <span className="min-w-0 flex-1 truncate font-medium">{column.name}</span>
                <span className="max-w-16 shrink-0 truncate font-mono text-[9px] text-muted">
                  {column.data_type ?? ""}
                </span>
                <span className="flex shrink-0 items-center gap-0.5">
                  {isPk ? (
                    <span
                      data-er-column-pk="true"
                      className="rounded-sm border border-brand bg-selected px-1 text-[8px] font-semibold leading-4 text-primary"
                    >
                      {t("brief.env.data.primaryKey")}
                    </span>
                  ) : null}
                  {isFk ? (
                    <span
                      data-er-column-fk="true"
                      className="rounded-sm border border-info-border bg-info-bg px-1 text-[8px] font-semibold leading-4 text-info"
                    >
                      {t("brief.env.data.foreignKey")}
                    </span>
                  ) : null}
                  {isUnique ? (
                    <span
                      data-er-column-unique="true"
                      className="rounded-sm border border-warning-border bg-warning-bg px-1 text-[8px] font-semibold leading-4 text-warning"
                    >
                      {t("brief.env.data.unique")}
                    </span>
                  ) : null}
                  {isNullable ? (
                    <span
                      data-er-column-nullable="true"
                      className="rounded-sm border border-default bg-panel-raised px-1 text-[8px] font-semibold leading-4 text-muted"
                    >
                      NULL
                    </span>
                  ) : null}
                </span>
              </button>
            );
          })}
        </div>
      )}

      {handles.map((handle) => (
        <Handle
          key={handle.id}
          id={handle.id}
          type={handle.type}
          position={handle.position === "left" ? Position.Left : Position.Right}
          isConnectable={false}
          className="!border-0 !bg-transparent !opacity-0"
          style={{
            top: handle.y,
            left: handle.position === "left" ? 0 : undefined,
            right: handle.position === "right" ? 0 : undefined,
            transform:
              handle.position === "left"
                ? "translate(-50%, -50%)"
                : "translate(50%, -50%)",
            width: ER_HANDLE_SIZE,
            height: ER_HANDLE_SIZE,
            minWidth: ER_HANDLE_SIZE,
            minHeight: ER_HANDLE_SIZE,
            opacity: 0,
            pointerEvents: "none",
          }}
        />
      ))}
    </div>
  );
});

const ErRelationEdge = React.memo(function ErRelationEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  markerEnd,
  markerStart,
  selected,
  data,
}: EdgeProps<ErRelationFlowEdge>) {
  const relationId = id;
  const cardinality = data?.cardinality ?? "one_to_many";
  const shortLabel = data?.shortLabel ?? "1 : N";
  const relationLabel = data?.relationLabel ?? "";
  const sourceMark = data?.sourceMark ?? "1";
  const targetMark = data?.targetMark ?? "N";
  const [edgePath, labelX, labelY] = getSmoothStepPath({
    sourceX,
    sourceY,
    sourcePosition,
    targetX,
    targetY,
    targetPosition,
    borderRadius: 8,
    offset: 18,
  });
  const labelText = relationLabel ? `${shortLabel} · ${relationLabel}` : shortLabel;
  const labelWidth = Math.max(38, labelText.length * 5.6 + 14);
  const labelHeight = 18;

  return (
    <g
      data-er-relation-id={relationId}
      data-brief-relation-id={relationId}
      data-er-cardinality={cardinality}
      data-cardinality={cardinality}
      data-relation-selected={selected ? "true" : "false"}
      data-er-source-mark={sourceMark}
      data-er-target-mark={targetMark}
      className="nopan cursor-pointer"
      aria-label={`${data?.fromName ?? ""} → ${data?.toName ?? ""} ${shortLabel}`}
      onClick={(event) => {
        event.stopPropagation();
        data?.onSelectRelation(relationId);
      }}
    >
      <title>{labelText}</title>
      <path
        d={edgePath}
        fill="none"
        strokeWidth={18}
        strokeOpacity={0}
        className="react-flow__edge-interaction"
        style={{ pointerEvents: "stroke" }}
      />
      <path
        d={edgePath}
        fill="none"
        strokeWidth={selected ? 2.5 : 1.75}
        markerEnd={markerEnd}
        markerStart={markerStart}
        className={cn(
          "react-flow__edge-path",
          selected ? "stroke-node-selected" : "stroke-strong",
        )}
      />
      <text
        x={sourceX + 8}
        y={sourceY - 6}
        fontSize={10}
        fontWeight={600}
        className="pointer-events-none fill-node-text"
        data-er-source-mark-label="true"
      >
        {sourceMark}
      </text>
      <text
        x={targetX - 8}
        y={targetY - 6}
        textAnchor="end"
        fontSize={10}
        fontWeight={600}
        className="pointer-events-none fill-node-text"
        data-er-target-mark-label="true"
      >
        {targetMark}
      </text>
      <g
        transform={`translate(${labelX}, ${labelY})`}
        className="pointer-events-auto"
        data-er-edge-label="true"
      >
        <rect
          x={-labelWidth / 2}
          y={-labelHeight / 2}
          width={labelWidth}
          height={labelHeight}
          rx={4}
          strokeWidth={1}
          className={selected ? "fill-selected stroke-node-selected" : "fill-panel stroke-subtle"}
        />
        <text
          x={0}
          y={0}
          dy="0.35em"
          textAnchor="middle"
          fontSize={10}
          className="fill-node-text"
        >
          {labelText}
        </text>
      </g>
    </g>
  );
});

const ER_NODE_TYPES = {
  erEntity: ErEntityNode,
} as unknown as NodeTypes;

const ER_EDGE_TYPES = {
  erRelation: ErRelationEdge,
} as unknown as EdgeTypes;

const ER_FLOW_STYLE = {
  background: "var(--atrium-bg-canvas)",
  "--xy-background-color": "var(--atrium-bg-canvas)",
  "--xy-background-pattern-dots-color": "var(--atrium-border-default)",
  "--xy-edge-stroke": "var(--atrium-border-strong)",
  "--xy-edge-stroke-selected": "var(--atrium-node-selected)",
  "--xy-controls-button-background-color": "var(--atrium-bg-panel-raised)",
  "--xy-controls-button-background-color-hover": "var(--atrium-bg-hover)",
  "--xy-controls-button-color": "var(--atrium-text-primary)",
  "--xy-controls-button-border-color": "var(--atrium-border-subtle)",
  "--xy-minimap-background-color": "var(--atrium-bg-panel)",
  "--xy-minimap-mask-background-color": "var(--atrium-bg-scrim)",
  "--xy-minimap-mask-stroke-color": "var(--atrium-border-default)",
  "--xy-attribution-background-color": "var(--atrium-bg-panel)",
} as React.CSSProperties;

export interface ErCanvasProps {
  entities: BriefWorkspaceEntity[];
  relations: BriefWorkspaceRelation[];
  allRelations?: BriefWorkspaceRelation[];
  selectedEntityId: string | null;
  selectedColumnId: string | null;
  selectedRelationId: string | null;
  collapsedIds: ReadonlySet<string>;
  disabled?: boolean;
  t: WorkspaceTranslate;
  onSelectEntity: (entityId: string) => void;
  onSelectColumn: (entityId: string, columnId: string) => void;
  onSelectRelation: (relationId: string) => void;
  onToggleCollapse: (entityId: string) => void;
  onCollapseAll: () => void;
  onExpandAll: () => void;
  onPaneClick?: () => void;
}

function ErCanvasInner({
  entities,
  relations,
  allRelations,
  selectedEntityId,
  selectedColumnId,
  selectedRelationId,
  collapsedIds,
  disabled,
  t,
  onSelectEntity,
  onSelectColumn,
  onSelectRelation,
  onToggleCollapse,
  onCollapseAll,
  onExpandAll,
  onPaneClick,
}: ErCanvasProps) {
  const [query, setQuery] = React.useState("");
  const { fitView } = useReactFlow();
  const visibleEntities = React.useMemo(
    () => filterErEntities(entities, query),
    [entities, query],
  );
  const relationSource = allRelations ?? relations;
  const visibleEntityIds = React.useMemo(
    () => new Set(visibleEntities.map((visible) => visible.entity.id)),
    [visibleEntities],
  );
  const layout = React.useMemo(
    () =>
      layoutErGraph(
        visibleEntities.map((visible) => ({
          id: visible.entity.id,
          columns: visible.columns,
        })),
        relations,
        collapsedIds,
      ),
    [visibleEntities, relations, collapsedIds],
  );
  const entityById = React.useMemo(
    () => new Map(entities.map((entity) => [entity.id, entity])),
    [entities],
  );

  const flowNodes = React.useMemo<ErEntityFlowNode[]>(() => {
    return visibleEntities.map((visible) => {
      const { entity, columns } = visible;
      const collapsed = collapsedIds.has(entity.id);
      const height = erEntityHeight(columns.length, collapsed);
      const position = layout.nodes.get(entity.id);
      const fkIds = erForeignKeyColumnIds(entity, relationSource);
      const relationCount = erRelationCount(entity.id, relationSource);
      const columnCount = (entity.columns ?? []).length;
      const entityName = entity.name || entity.id;
      const handles = erEntityHandles(columns, collapsed).map(
        (handle): NodeHandle => ({
          id: handle.id,
          type: handle.type,
          position: handle.position === "left" ? Position.Left : Position.Right,
          x: handle.x,
          y: handle.y,
          width: handle.width,
          height: handle.height,
        }),
      );
      return {
        id: entity.id,
        type: "erEntity",
        position: { x: position?.x ?? 0, y: position?.y ?? 0 },
        width: ER_ENTITY_WIDTH,
        height,
        measured: { width: ER_ENTITY_WIDTH, height },
        style: { width: ER_ENTITY_WIDTH, height },
        draggable: false,
        connectable: false,
        selected: selectedEntityId === entity.id,
        handles,
        ariaLabel: `${entityName}: ${t("brief.env.data.columnsCount", { count: columnCount })}, ${t("brief.env.data.relationsCount", { count: relationCount })}`,
        data: {
          entity,
          columns,
          collapsed,
          columnCount,
          relationCount,
          matchedColumnIds: [...visible.matchedColumnIds],
          fkColumnIds: [...fkIds],
          selectedColumnId:
            selectedEntityId === entity.id ? selectedColumnId : null,
          t,
          onSelectColumn,
          onToggleCollapse,
        },
      };
    });
  }, [
    visibleEntities,
    collapsedIds,
    layout,
    relationSource,
    selectedEntityId,
    selectedColumnId,
    t,
    onSelectColumn,
    onToggleCollapse,
  ]);

  const flowEdges = React.useMemo<ErRelationFlowEdge[]>(() => {
    return relations
      .filter(
        (relation) =>
          visibleEntityIds.has(relation.from_entity) &&
          visibleEntityIds.has(relation.to_entity),
      )
      .map((relation) => {
        const fromEntity = entityById.get(relation.from_entity);
        const toEntity = entityById.get(relation.to_entity);
        const cardinality = normalizeCardinality(relation.cardinality);
        const marks = erCardinalityMarks(cardinality);
        const shortLabel = erCardinalityShortLabel(t, cardinality);
        const fromVisible = visibleEntities.find(
          (visible) => visible.entity.id === relation.from_entity,
        );
        const toVisible = visibleEntities.find(
          (visible) => visible.entity.id === relation.to_entity,
        );
        const handles = erRelationHandleIds(
          relation,
          fromVisible?.columns,
          toVisible?.columns,
          collapsedIds.has(relation.from_entity),
          collapsedIds.has(relation.to_entity),
        );
        const fromName = fromEntity?.name || relation.from_entity;
        const toName = toEntity?.name || relation.to_entity;
        const fullLabel = erCardinalityLabel(t, cardinality);
        const relationLabel = relation.label ?? "";
        return {
          id: relation.id,
          type: "erRelation" as const,
          source: relation.from_entity,
          target: relation.to_entity,
          sourceHandle: handles.sourceHandle,
          targetHandle: handles.targetHandle,
          selected: selectedRelationId === relation.id,
          ariaLabel: `${fromName} → ${toName}: ${fullLabel}${relationLabel ? ` (${relationLabel})` : ""}`,
          markerEnd: { type: MarkerType.ArrowClosed, width: 14, height: 14 },
          data: {
            cardinality,
            shortLabel,
            relationLabel,
            fromName,
            toName,
            sourceMark: marks.source,
            targetMark: marks.target,
            onSelectRelation,
          },
        };
      });
  }, [
    relations,
    visibleEntityIds,
    entityById,
    visibleEntities,
    collapsedIds,
    selectedRelationId,
    t,
    onSelectRelation,
  ]);

  const hasEntities = entities.length > 0;
  const hasMatches = visibleEntities.length > 0;

  return (
    <div
      data-brief-er="true"
      data-er-canvas="true"
      className="space-y-2"
    >
      <div
        className="flex flex-wrap items-center gap-1.5"
        data-er-toolbar="true"
      >
        <div className="relative min-w-44 flex-1">
          <Search
            className="pointer-events-none absolute left-1.5 top-1/2 size-3 -translate-y-1/2 text-muted"
            aria-hidden="true"
          />
          <Input
            data-er-search="true"
            aria-label={t("brief.env.data.filterPlaceholder")}
            placeholder={t("brief.env.data.searchPlaceholder")}
            value={query}
            disabled={disabled}
            className="h-7 pl-6 text-xs"
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <Button
          size="xs"
          variant="secondary"
          disabled={!hasEntities}
          data-er-collapse-all="true"
          aria-label={t("brief.env.data.collapse")}
          title={t("brief.env.data.collapse")}
          onClick={onCollapseAll}
        >
          <Minimize2 className="size-3" aria-hidden="true" />
        </Button>
        <Button
          size="xs"
          variant="secondary"
          disabled={!hasEntities}
          data-er-expand-all="true"
          aria-label={t("brief.env.data.expand")}
          title={t("brief.env.data.expand")}
          onClick={onExpandAll}
        >
          <Maximize2 className="size-3" aria-hidden="true" />
        </Button>
        <Button
          size="xs"
          variant="secondary"
          disabled={!hasMatches}
          data-er-fit-view="true"
          aria-label={t("brief.env.data.fitView")}
          title={t("brief.env.data.fitView")}
          onClick={() => {
            void fitView({ padding: 0.18, maxZoom: 1 });
          }}
        >
          <Maximize2 className="size-3" aria-hidden="true" />
          {t("brief.env.data.fitView")}
        </Button>
      </div>

      {!hasMatches ? (
        <div
          className="flex h-40 items-center justify-center rounded-sm border border-subtle bg-canvas px-4 text-xs text-secondary"
          data-er-empty="true"
          role="status"
        >
          {hasEntities
            ? t("brief.env.data.noMatches")
            : t("brief.env.data.entitiesEmpty")}
        </div>
      ) : (
        <>
          <div
            className="relative h-[520px] w-full overflow-hidden rounded-sm border border-subtle bg-canvas"
            data-brief-er-canvas="true"
          >
            <ReactFlow
              nodes={flowNodes}
              edges={flowEdges}
              nodeTypes={ER_NODE_TYPES}
              edgeTypes={ER_EDGE_TYPES}
              onNodeClick={(_event, node) => onSelectEntity(node.id)}
              onEdgeClick={(_event, edge) => onSelectRelation(edge.id)}
              onPaneClick={onPaneClick}
              nodesDraggable={false}
              nodesConnectable={false}
              elementsSelectable
              nodesFocusable
              edgesFocusable
              panOnDrag
              zoomOnScroll
              zoomOnPinch
              zoomOnDoubleClick={false}
              panOnScroll={false}
              selectionOnDrag={false}
              deleteKeyCode={null}
              multiSelectionKeyCode={null}
              fitView
              fitViewOptions={{ padding: 0.18, maxZoom: 1 }}
              minZoom={0.25}
              maxZoom={1.75}
              defaultMarkerColor="var(--atrium-border-strong)"
              style={ER_FLOW_STYLE}
              aria-label={t("brief.env.data.title")}
            >
              <Background
                variant={BackgroundVariant.Dots}
                gap={18}
                size={1}
                color="var(--atrium-border-default)"
                bgColor="var(--atrium-bg-canvas)"
              />
              <Controls showInteractive={false} position="bottom-left" />
              <MiniMap
                position="bottom-right"
                pannable
                zoomable
                nodeColor="var(--atrium-node-bg)"
                nodeStrokeColor="var(--atrium-border-strong)"
                maskColor="var(--atrium-bg-scrim)"
                style={{ width: 132, height: 84 }}
              />
            </ReactFlow>
          </div>
          <p className="text-[11px] text-muted">{t("brief.env.data.graphHint")}</p>
        </>
      )}
    </div>
  );
}

export function ErCanvas(props: ErCanvasProps) {
  return (
    <ReactFlowProvider>
      <ErCanvasInner {...props} />
    </ReactFlowProvider>
  );
}
