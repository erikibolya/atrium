/**
 * Pure ER view-model, cardinality and deterministic dagre layout helpers for the Brief
 * data-model canvas. No React/DOM dependencies so layout and filtering stay unit-testable.
 */
import dagre from "@dagrejs/dagre";

import type {
  BriefWorkspaceColumn,
  BriefWorkspaceEntity,
  BriefWorkspaceRelation,
} from "./types";
import type { WorkspaceTranslate } from "./workspace";

export type ErCardinality =
  | "one_to_one"
  | "one_to_many"
  | "many_to_many"
  | "many_to_one";

export type ErLayoutDirection = "LR" | "TB";

export const ER_ENTITY_WIDTH = 288;
export const ER_HEADER_HEIGHT = 52;
export const ER_ROW_HEIGHT = 24;
export const ER_BODY_PADDING = 6;
export const ER_HANDLE_SIZE = 6;
export const ER_LAYOUT_DIRECTION: ErLayoutDirection = "LR";

export const ER_CARDINALITIES: ErCardinality[] = [
  "one_to_one",
  "one_to_many",
  "many_to_many",
  "many_to_one",
];

export function normalizeCardinality(value?: string | null): ErCardinality {
  switch (value) {
    case "one_to_one":
    case "one_to_many":
    case "many_to_many":
    case "many_to_one":
      return value;
    default:
      return "one_to_many";
  }
}

export function erCardinalityLabel(
  t: WorkspaceTranslate,
  value?: string | null,
): string {
  switch (normalizeCardinality(value)) {
    case "one_to_one":
      return t("brief.env.data.card.one_to_one");
    case "many_to_many":
      return t("brief.env.data.card.many_to_many");
    case "many_to_one":
      return t("brief.env.data.card.many_to_one");
    default:
      return t("brief.env.data.card.one_to_many");
  }
}

export function erCardinalityShortLabel(
  t: WorkspaceTranslate,
  value?: string | null,
): string {
  switch (normalizeCardinality(value)) {
    case "one_to_one":
      return t("brief.env.data.cardShort.one_to_one");
    case "many_to_many":
      return t("brief.env.data.cardShort.many_to_many");
    case "many_to_one":
      return t("brief.env.data.cardShort.many_to_one");
    default:
      return t("brief.env.data.cardShort.one_to_many");
  }
}

export interface ErCardinalityMarks {
  source: string;
  target: string;
}

/** Endpoint marks in the same `from : to` order as the catalog cardinality labels. */
export function erCardinalityMarks(value?: string | null): ErCardinalityMarks {
  switch (normalizeCardinality(value)) {
    case "one_to_one":
      return { source: "1", target: "1" };
    case "many_to_many":
      return { source: "N", target: "M" };
    case "many_to_one":
      return { source: "N", target: "1" };
    default:
      return { source: "1", target: "N" };
  }
}

export function erHandleId(
  type: "source" | "target",
  columnId?: string | null,
): string {
  return `er-${type === "source" ? "src" : "tgt"}-${columnId ?? "default"}`;
}

export function erForeignKeyColumnIds(
  entity: BriefWorkspaceEntity,
  relations: readonly BriefWorkspaceRelation[],
): Set<string> {
  const referenced = new Set<string>();
  for (const relation of relations) {
    if (relation.from_entity !== entity.id) continue;
    for (const columnRef of relation.from_columns ?? []) {
      referenced.add(columnRef);
    }
  }
  const result = new Set<string>();
  for (const column of entity.columns ?? []) {
    if (referenced.has(column.id) || referenced.has(column.name)) result.add(column.id);
  }
  return result;
}

export function erRelationCount(
  entityId: string,
  relations: readonly BriefWorkspaceRelation[],
): number {
  let count = 0;
  for (const relation of relations) {
    if (relation.from_entity === entityId || relation.to_entity === entityId) count += 1;
  }
  return count;
}

export interface ErVisibleEntity {
  entity: BriefWorkspaceEntity;
  /** Columns shown on the card for the current search query. */
  columns: BriefWorkspaceColumn[];
  /** Matching column ids, highlighted even when the entity name matched. */
  matchedColumnIds: Set<string>;
  matchesByName: boolean;
}

/**
 * Filters entities by entity name/description and columns by column name/type/notes.
 * A matching entity name keeps all columns visible; a column-only match keeps the matching
 * columns so the canvas stays focused.
 */
export function filterErEntities(
  entities: readonly BriefWorkspaceEntity[],
  query?: string | null,
): ErVisibleEntity[] {
  const needle = (query ?? "").trim().toLowerCase();
  if (!needle) {
    return entities.map((entity) => ({
      entity,
      columns: entity.columns ?? [],
      matchedColumnIds: new Set<string>(),
      matchesByName: true,
    }));
  }
  const result: ErVisibleEntity[] = [];
  for (const entity of entities) {
    const columns = entity.columns ?? [];
    const matchesByName = [entity.name, entity.description ?? ""].some((value) =>
      value.toLowerCase().includes(needle),
    );
    const matchingColumns = columns.filter((column) =>
      [column.name, column.data_type ?? "", column.notes ?? ""].some((value) =>
        value.toLowerCase().includes(needle),
      ),
    );
    if (matchesByName) {
      result.push({
        entity,
        columns,
        matchedColumnIds: new Set(matchingColumns.map((column) => column.id)),
        matchesByName: true,
      });
    } else if (matchingColumns.length > 0) {
      result.push({
        entity,
        columns: matchingColumns,
        matchedColumnIds: new Set(matchingColumns.map((column) => column.id)),
        matchesByName: false,
      });
    }
  }
  return result;
}

export function erEntityHeight(
  columnCount: number,
  collapsed: boolean,
): number {
  if (collapsed) return ER_HEADER_HEIGHT;
  return (
    ER_HEADER_HEIGHT +
    columnCount * ER_ROW_HEIGHT +
    (columnCount > 0 ? ER_BODY_PADDING : 0)
  );
}

export function erColumnRowCenterY(columnIndex: number): number {
  return ER_HEADER_HEIGHT + columnIndex * ER_ROW_HEIGHT + ER_ROW_HEIGHT / 2;
}

export interface ErNodeHandle {
  id: string;
  type: "source" | "target";
  position: "left" | "right";
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Explicit handle metadata so dagre/React Flow can route edges before DOM measurement. */
export function erEntityHandles(
  columns: readonly BriefWorkspaceColumn[],
  collapsed: boolean,
): ErNodeHandle[] {
  const centerY = ER_HEADER_HEIGHT / 2;
  const handles: ErNodeHandle[] = [
    {
      id: erHandleId("target"),
      type: "target",
      position: "left",
      x: 0,
      y: centerY,
      width: ER_HANDLE_SIZE,
      height: ER_HANDLE_SIZE,
    },
    {
      id: erHandleId("source"),
      type: "source",
      position: "right",
      x: ER_ENTITY_WIDTH,
      y: centerY,
      width: ER_HANDLE_SIZE,
      height: ER_HANDLE_SIZE,
    },
  ];
  if (collapsed) return handles;
  columns.forEach((column, index) => {
    const y = erColumnRowCenterY(index);
    handles.push({
      id: erHandleId("target", column.id),
      type: "target",
      position: "left",
      x: 0,
      y,
      width: ER_HANDLE_SIZE,
      height: ER_HANDLE_SIZE,
    });
    handles.push({
      id: erHandleId("source", column.id),
      type: "source",
      position: "right",
      x: ER_ENTITY_WIDTH,
      y,
      width: ER_HANDLE_SIZE,
      height: ER_HANDLE_SIZE,
    });
  });
  return handles;
}

export function erRelationHandleIds(
  relation: BriefWorkspaceRelation,
  fromColumns: readonly BriefWorkspaceColumn[] | undefined,
  toColumns: readonly BriefWorkspaceColumn[] | undefined,
  fromCollapsed: boolean,
  toCollapsed: boolean,
): { sourceHandle: string; targetHandle: string } {
  const pick = (
    references: readonly string[] | undefined,
    columns: readonly BriefWorkspaceColumn[] | undefined,
    collapsed: boolean,
    type: "source" | "target",
  ): string => {
    if (collapsed || !references || !columns) return erHandleId(type);
    for (const reference of references) {
      const column = columns.find(
        (candidate) => candidate.id === reference || candidate.name === reference,
      );
      if (column) return erHandleId(type, column.id);
    }
    return erHandleId(type);
  };
  return {
    sourceHandle: pick(relation.from_columns, fromColumns, fromCollapsed, "source"),
    targetHandle: pick(relation.to_columns, toColumns, toCollapsed, "target"),
  };
}

export interface ErLayoutNode {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ErLayoutResult {
  nodes: Map<string, ErLayoutNode>;
  width: number;
  height: number;
}

export interface ErLayoutEntity {
  id: string;
  columns?: readonly BriefWorkspaceColumn[];
}

/**
 * Deterministic dagre layout. Node/edge insertion is sorted by id, sizes are explicit and
 * positions are rounded so repeated calls (and tests) are byte-for-byte stable.
 */
export function layoutErGraph(
  entities: readonly ErLayoutEntity[],
  relations: readonly BriefWorkspaceRelation[],
  collapsedIds: ReadonlySet<string> = new Set<string>(),
  direction: ErLayoutDirection = ER_LAYOUT_DIRECTION,
): ErLayoutResult {
  if (entities.length === 0) {
    return { nodes: new Map<string, ErLayoutNode>(), width: 0, height: 0 };
  }
  const sortedEntities = [...entities].sort((left, right) =>
    left.id.localeCompare(right.id),
  );
  const graph = new dagre.graphlib.Graph({ multigraph: true });
  graph.setGraph({
    rankdir: direction,
    nodesep: 48,
    ranksep: 88,
    marginx: 24,
    marginy: 24,
  });
  graph.setDefaultEdgeLabel(() => ({}));

  const sizes = new Map<string, { width: number; height: number }>();
  for (const entity of sortedEntities) {
    const columns = entity.columns ?? [];
    const collapsed = collapsedIds.has(entity.id);
    const width = ER_ENTITY_WIDTH;
    const height = erEntityHeight(columns.length, collapsed);
    sizes.set(entity.id, { width, height });
    graph.setNode(entity.id, { width, height });
  }

  const entityIds = new Set(sortedEntities.map((entity) => entity.id));
  const sortedRelations = [...relations].sort((left, right) =>
    left.id.localeCompare(right.id),
  );
  for (const relation of sortedRelations) {
    if (!entityIds.has(relation.from_entity) || !entityIds.has(relation.to_entity)) continue;
    if (relation.from_entity === relation.to_entity) continue;
    graph.setEdge(
      relation.from_entity,
      relation.to_entity,
      { width: 0, height: 0 },
      relation.id,
    );
  }

  dagre.layout(graph);

  const nodes = new Map<string, ErLayoutNode>();
  let maxRight = 0;
  let maxBottom = 0;
  for (const entity of sortedEntities) {
    const size = sizes.get(entity.id);
    if (!size) continue;
    const label = graph.node(entity.id) as { x?: number; y?: number } | undefined;
    const centerX =
      typeof label?.x === "number" && Number.isFinite(label.x) ? label.x : 0;
    const centerY =
      typeof label?.y === "number" && Number.isFinite(label.y) ? label.y : 0;
    const x = Math.round(centerX - size.width / 2);
    const y = Math.round(centerY - size.height / 2);
    nodes.set(entity.id, { id: entity.id, x, y, width: size.width, height: size.height });
    maxRight = Math.max(maxRight, x + size.width);
    maxBottom = Math.max(maxBottom, y + size.height);
  }
  return {
    nodes,
    width: Math.round(maxRight + 24),
    height: Math.round(maxBottom + 24),
  };
}
