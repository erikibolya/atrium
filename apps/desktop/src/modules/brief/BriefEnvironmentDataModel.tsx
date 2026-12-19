import * as React from "react";
import { Plus } from "lucide-react";
import {
  Badge,
  Button,
  Input,
  Panel,
  PanelBody,
  PanelHeader,
  Select,
  Textarea,
  cn,
} from "@atrium/ui";

import type {
  BriefWorkspaceCardinality,
  BriefWorkspaceColumn,
  BriefWorkspaceDataModel,
  BriefWorkspaceEntity,
  BriefWorkspaceRelation,
} from "./types";
import {
  cardinalityLabel,
  cardinalityShort,
  mutateWorkspace,
  nextWorkspaceId,
  type WorkspaceSectionProps,
} from "./workspace";

const CARDINALITIES: BriefWorkspaceCardinality[] = [
  "one_to_one",
  "one_to_many",
  "many_to_many",
];

const CARD_WIDTH = 340;
const CARD_HEADER = 34;
const ROW_HEIGHT = 22;
const CARD_PADDING = 10;
const COL_GAP = 70;
const ROW_GAP = 40;
const MARGIN = 30;

interface EntityBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

function layoutEntities(entities: BriefWorkspaceEntity[]): {
  boxes: Map<string, EntityBox>;
  width: number;
  height: number;
} {
  const boxes = new Map<string, EntityBox>();
  const perRow = 2;
  const rowHeights: number[] = [];
  let cursorY = MARGIN;
  entities.forEach((entity, index) => {
    const row = Math.floor(index / perRow);
    const column = index % perRow;
    if (rowHeights[row] === undefined) {
      rowHeights[row] = CARD_HEADER + Math.max(entity.columns?.length ?? 0, 1) * ROW_HEIGHT + CARD_PADDING;
    } else {
      rowHeights[row] = Math.max(
        rowHeights[row]!,
        CARD_HEADER + Math.max(entity.columns?.length ?? 0, 1) * ROW_HEIGHT + CARD_PADDING,
      );
    }
    if (column === 0 && row > 0) {
      cursorY += rowHeights[row - 1]! + ROW_GAP;
    }
    const height =
      CARD_HEADER + Math.max(entity.columns?.length ?? 0, 1) * ROW_HEIGHT + CARD_PADDING;
    boxes.set(entity.id, {
      x: MARGIN + column * (CARD_WIDTH + COL_GAP),
      y: cursorY,
      width: CARD_WIDTH,
      height,
    });
  });
  const lastRow = Math.max(0, Math.ceil(entities.length / perRow) - 1);
  const totalHeight =
    entities.length === 0 ? 260 : cursorY + (rowHeights[lastRow] ?? 100) + MARGIN;
  const width = Math.max(820, MARGIN * 2 + perRow * CARD_WIDTH + COL_GAP);
  return { boxes, width, height: Math.max(240, totalHeight) };
}

function foreignKeyColumnIds(
  entity: BriefWorkspaceEntity,
  relations: BriefWorkspaceRelation[],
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

function relationEndpoint(
  from: EntityBox,
  to: EntityBox,
): { x1: number; y1: number; x2: number; y2: number } {
  const fromX = from.x + from.width / 2;
  const fromY = from.y + from.height / 2;
  const toX = to.x + to.width / 2;
  const toY = to.y + to.height / 2;
  const dx = toX - fromX;
  const dy = toY - fromY;
  if (dx === 0 && dy === 0) return { x1: fromX, y1: fromY, x2: toX, y2: toY };
  const scaleX = dx !== 0 ? from.width / 2 / Math.abs(dx) : Number.POSITIVE_INFINITY;
  const scaleY = dy !== 0 ? from.height / 2 / Math.abs(dy) : Number.POSITIVE_INFINITY;
  const fromScale = Math.min(scaleX, scaleY);
  const toScaleX = dx !== 0 ? to.width / 2 / Math.abs(dx) : Number.POSITIVE_INFINITY;
  const toScaleY = dy !== 0 ? to.height / 2 / Math.abs(dy) : Number.POSITIVE_INFINITY;
  const toScale = Math.min(toScaleX, toScaleY);
  return {
    x1: fromX + dx * fromScale,
    y1: fromY + dy * fromScale,
    x2: toX - dx * toScale,
    y2: toY - dy * toScale,
  };
}

export function BriefEnvironmentDataModel({
  workspace,
  t,
  disabled,
  onChange,
}: WorkspaceSectionProps) {
  const models = workspace.data_models ?? [];
  const [selectedModelId, setSelectedModelId] = React.useState<string | null>(
    models[0]?.id ?? null,
  );
  const [view, setView] = React.useState<"visual" | "table">("visual");
  const [selectedEntityId, setSelectedEntityId] = React.useState<string | null>(
    models[0]?.entities?.[0]?.id ?? null,
  );

  const model =
    models.find((candidate) => candidate.id === selectedModelId) ?? models[0] ?? null;
  const entities = model?.entities ?? [];
  const relations = model?.relations ?? [];
  const selectedEntity =
    entities.find((entity) => entity.id === selectedEntityId) ?? entities[0] ?? null;
  const modelId = model?.id ?? null;

  React.useEffect(() => {
    setSelectedEntityId(null);
    setView("visual");
  }, [modelId]);

  const changeModel = (mutator: (draft: BriefWorkspaceDataModel) => void) => {
    if (!model) return;
    onChange(
      mutateWorkspace(workspace, (draft) => {
        const target = (draft.data_models ?? []).find(
          (candidate) => candidate.id === model.id,
        );
        if (target) mutator(target);
      }),
    );
  };

  const updateEntity = (
    entityId: string,
    mutator: (draft: BriefWorkspaceEntity) => void,
  ) => {
    changeModel((draft) => {
      const entity = (draft.entities ?? []).find((candidate) => candidate.id === entityId);
      if (entity) mutator(entity);
    });
  };

  const addEntity = () => {
    if (!model) return;
    const existingIds = entities.map((entity) => entity.id);
    const id = nextWorkspaceId("entity", existingIds);
    const entity: BriefWorkspaceEntity = {
      id,
      name: t("brief.env.data.newEntity"),
      description: "",
      columns: [
        {
          id: "column-1",
          name: "id",
          data_type: "uuid",
          primary_key: true,
          nullable: false,
        },
      ],
    };
    changeModel((draft) => {
      draft.entities = [...(draft.entities ?? []), entity];
    });
    setSelectedEntityId(id);
  };

  const deleteEntity = (entityId: string) => {
    changeModel((draft) => {
      draft.entities = (draft.entities ?? []).filter((entity) => entity.id !== entityId);
      draft.relations = (draft.relations ?? []).filter(
        (relation) =>
          relation.from_entity !== entityId && relation.to_entity !== entityId,
      );
    });
    if (selectedEntityId === entityId) {
      setSelectedEntityId(entities.find((entity) => entity.id !== entityId)?.id ?? null);
    }
  };

  const addColumn = (entityId: string) => {
    const entity = entities.find((candidate) => candidate.id === entityId);
    if (!entity) return;
    const allColumnIds = entities.flatMap((candidate) =>
      (candidate.columns ?? []).map((column) => column.id),
    );
    const id = nextWorkspaceId("column", allColumnIds);
    const column: BriefWorkspaceColumn = {
      id,
      name: t("brief.env.data.newColumn").toLowerCase().replace(/\s+/g, "_"),
      data_type: "text",
      nullable: true,
      primary_key: false,
    };
    updateEntity(entityId, (draft) => {
      draft.columns = [...(draft.columns ?? []), column];
    });
  };

  const updateColumn = (
    entityId: string,
    columnId: string,
    mutator: (draft: BriefWorkspaceColumn) => void,
  ) => {
    updateEntity(entityId, (draft) => {
      const column = (draft.columns ?? []).find((candidate) => candidate.id === columnId);
      if (column) mutator(column);
    });
  };

  const deleteColumn = (entityId: string, columnId: string) => {
    const entity = entities.find((candidate) => candidate.id === entityId);
    const column = entity?.columns?.find((candidate) => candidate.id === columnId);
    const refs = new Set([columnId, column?.name].filter(Boolean) as string[]);
    changeModel((draft) => {
      const target = (draft.entities ?? []).find((candidate) => candidate.id === entityId);
      if (target) {
        target.columns = (target.columns ?? []).filter((candidate) => candidate.id !== columnId);
      }
      draft.relations = (draft.relations ?? []).map((relation) => {
        const fromColumns = relation.from_columns
          ? relation.from_columns.filter((value) => !refs.has(value))
          : undefined;
        const toColumns = relation.to_columns
          ? relation.to_columns.filter((value) => !refs.has(value))
          : undefined;
        return {
          ...relation,
          ...(fromColumns ? { from_columns: fromColumns } : {}),
          ...(toColumns ? { to_columns: toColumns } : {}),
        };
      });
    });
  };

  const addRelation = () => {
    if (!model || entities.length < 2) return;
    const id = nextWorkspaceId(
      "relation",
      relations.map((relation) => relation.id),
    );
    const fromEntity = entities[0]?.id ?? "";
    const toEntity = entities[1]?.id ?? "";
    if (!fromEntity || !toEntity) return;
    const relation: BriefWorkspaceRelation = {
      id,
      from_entity: fromEntity,
      to_entity: toEntity,
      from_columns: [],
      to_columns: [],
      cardinality: "one_to_many",
      label: "",
    };
    changeModel((draft) => {
      draft.relations = [...(draft.relations ?? []), relation];
    });
  };

  const updateRelation = (
    relationId: string,
    mutator: (draft: BriefWorkspaceRelation) => void,
  ) => {
    changeModel((draft) => {
      const relation = (draft.relations ?? []).find(
        (candidate) => candidate.id === relationId,
      );
      if (relation) mutator(relation);
    });
  };

  const deleteRelation = (relationId: string) => {
    changeModel((draft) => {
      draft.relations = (draft.relations ?? []).filter(
        (relation) => relation.id !== relationId,
      );
    });
  };

  if (!model) {
    return (
      <Panel bordered data-brief-data-model-empty="true">
        <PanelBody className="p-4 text-xs text-secondary">
          {t("brief.env.data.empty")}
        </PanelBody>
      </Panel>
    );
  }

  const { boxes, width, height } = layoutEntities(entities);
  const entityName = (id: string) =>
    entities.find((entity) => entity.id === id)?.name ?? id;

  return (
    <div className="space-y-3" data-brief-data-model={model.id}>
      <div className="flex flex-wrap items-end justify-between gap-2">
        <div className="flex flex-wrap items-end gap-2">
          {models.length > 1 ? (
            <label className="block min-w-56 space-y-1 text-[11px] text-secondary">
              <span>{t("brief.env.data.modelSelect")}</span>
              <Select
                aria-label={t("brief.env.data.modelSelect")}
                value={model.id}
                onChange={(event) => setSelectedModelId(event.target.value)}
              >
                {models.map((candidate) => (
                  <option key={candidate.id} value={candidate.id}>
                    {candidate.title || candidate.id}
                  </option>
                ))}
              </Select>
            </label>
          ) : (
            <h2 className="text-sm font-semibold text-primary">
              {model.title || t("brief.env.data.title")}
            </h2>
          )}
          {model.description ? (
            <p className="max-w-2xl text-[11px] text-secondary">{model.description}</p>
          ) : null}
        </div>
        <div className="flex items-center gap-1.5">
          <div
            role="group"
            aria-label={t("brief.env.data.viewToggle")}
            className="inline-flex rounded-sm border border-default bg-panel-raised p-0.5"
          >
            <button
              type="button"
              aria-pressed={view === "visual"}
              data-brief-er-view-toggle="visual"
              className={cn(
                "rounded-sm px-2 py-1 text-[11px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                view === "visual" ? "bg-selected text-primary" : "text-secondary hover:bg-hover",
              )}
              onClick={() => setView("visual")}
            >
              {t("brief.env.data.visual")}
            </button>
            <button
              type="button"
              aria-pressed={view === "table"}
              data-brief-er-view-toggle="table"
              className={cn(
                "rounded-sm px-2 py-1 text-[11px] font-medium focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                view === "table" ? "bg-selected text-primary" : "text-secondary hover:bg-hover",
              )}
              onClick={() => setView("table")}
            >
              {t("brief.env.data.table")}
            </button>
          </div>
          <Button
            size="xs"
            variant="secondary"
            disabled={disabled}
            onClick={addEntity}
            data-brief-add-entity="true"
          >
            <Plus className="size-3" aria-hidden="true" />
            {t("brief.env.data.addEntity")}
          </Button>
        </div>
      </div>

      <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_340px]">
        <div className="space-y-3">
          {view === "visual" ? (
            <Panel bordered data-brief-er-panel="true">
              <PanelHeader
                title={t("brief.env.data.entities")}
                actions={<Badge variant="outline">{entities.length}</Badge>}
              />
              <PanelBody className="p-2">
                {entities.length === 0 ? (
                  <p className="p-2 text-xs text-secondary">
                    {t("brief.env.data.entitiesEmpty")}
                  </p>
                ) : (
                  <svg
                    role="img"
                    aria-label={t("brief.env.data.title")}
                    data-brief-er="true"
                    viewBox={`0 0 ${width} ${Math.max(height, 240)}`}
                    className="h-auto w-full rounded-sm border border-subtle bg-canvas"
                  >
                    <defs>
                      <marker
                        id="brief-er-arrow"
                        markerWidth="8"
                        markerHeight="8"
                        refX="7"
                        refY="4"
                        orient="auto"
                      >
                        <path
                          d="M0,0 L8,4 L0,8 z"
                          style={{ fill: "var(--atrium-node-border)" }}
                        />
                      </marker>
                    </defs>
                    {relations.map((relation) => {
                      const fromBox = boxes.get(relation.from_entity);
                      const toBox = boxes.get(relation.to_entity);
                      if (!fromBox || !toBox) return null;
                      const points = relationEndpoint(fromBox, toBox);
                      const midX = (points.x1 + points.x2) / 2;
                      const midY = (points.y1 + points.y2) / 2;
                      return (
                        <g
                          key={relation.id}
                          data-brief-relation-id={relation.id}
                          data-cardinality={relation.cardinality ?? "one_to_many"}
                        >
                          <line
                            x1={points.x1}
                            y1={points.y1}
                            x2={points.x2}
                            y2={points.y2}
                            style={{ stroke: "var(--atrium-node-border)" }}
                            strokeWidth={2}
                            markerEnd="url(#brief-er-arrow)"
                          />
                          <text
                            x={midX}
                            y={midY - 6}
                            textAnchor="middle"
                            fontSize={11}
                            style={{ fill: "var(--atrium-node-text)" }}
                          >
                            {cardinalityShort(relation.cardinality)}
                          </text>
                          {relation.label ? (
                            <text
                              x={midX}
                              y={midY + 12}
                              textAnchor="middle"
                              fontSize={9}
                              style={{ fill: "var(--atrium-text-muted)" }}
                            >
                              {relation.label}
                            </text>
                          ) : null}
                        </g>
                      );
                    })}
                    {entities.map((entity) => {
                      const box = boxes.get(entity.id);
                      if (!box) return null;
                      const columns = entity.columns ?? [];
                      const fkIds = foreignKeyColumnIds(entity, relations);
                      return (
                        <g
                          key={entity.id}
                          data-brief-entity-id={entity.id}
                          data-entity-selected={selectedEntity?.id === entity.id ? "true" : "false"}
                          className="cursor-pointer"
                          onClick={() => setSelectedEntityId(entity.id)}
                        >
                          <rect
                            x={box.x}
                            y={box.y}
                            width={box.width}
                            height={box.height}
                            rx={8}
                            style={{
                              fill: "var(--atrium-node-bg)",
                              stroke:
                                selectedEntity?.id === entity.id
                                  ? "var(--atrium-node-selected)"
                                  : "var(--atrium-node-border)",
                            }}
                            strokeWidth={selectedEntity?.id === entity.id ? 3 : 1.5}
                          />
                          <rect
                            x={box.x}
                            y={box.y}
                            width={box.width}
                            height={CARD_HEADER}
                            rx={8}
                            style={{ fill: "var(--atrium-bg-panel-raised)" }}
                          />
                          <text
                            x={box.x + 12}
                            y={box.y + 22}
                            fontSize={13}
                            fontWeight={600}
                            style={{ fill: "var(--atrium-node-text)" }}
                          >
                            {entity.name || entity.id}
                          </text>
                          {columns.length === 0 ? (
                            <text
                              x={box.x + 12}
                              y={box.y + CARD_HEADER + 16}
                              fontSize={10}
                              style={{ fill: "var(--atrium-text-muted)" }}
                            >
                              {t("brief.env.data.entitiesEmpty")}
                            </text>
                          ) : null}
                          {columns.map((column, index) => {
                            const rowY = box.y + CARD_HEADER + index * ROW_HEIGHT;
                            const isPk = Boolean(column.primary_key);
                            const isFk = fkIds.has(column.id);
                            return (
                              <g
                                key={column.id}
                                data-brief-er-column-id={column.id}
                                data-column-pk={isPk ? "true" : "false"}
                                data-column-fk={isFk ? "true" : "false"}
                              >
                                <text
                                  x={box.x + 12}
                                  y={rowY + 15}
                                  fontSize={10}
                                  style={{ fill: "var(--atrium-node-text)" }}
                                >
                                  {isPk ? "PK " : ""}
                                  {isFk ? "FK " : ""}
                                  {column.name}
                                </text>
                                <text
                                  x={box.x + box.width - 12}
                                  y={rowY + 15}
                                  textAnchor="end"
                                  fontSize={10}
                                  style={{ fill: "var(--atrium-text-muted)" }}
                                >
                                  {column.data_type ?? ""}
                                </text>
                              </g>
                            );
                          })}
                        </g>
                      );
                    })}
                  </svg>
                )}
              </PanelBody>
            </Panel>
          ) : (
            <Panel bordered data-brief-er-table="true">
              <PanelHeader
                title={t("brief.env.data.table")}
                actions={<Badge variant="outline">{entities.length}</Badge>}
              />
              <PanelBody className="space-y-3 p-3">
                {entities.length === 0 ? (
                  <p className="text-xs text-secondary">
                    {t("brief.env.data.entitiesEmpty")}
                  </p>
                ) : (
                  entities.map((entity) => {
                    const fkIds = foreignKeyColumnIds(entity, relations);
                    return (
                      <div
                        key={entity.id}
                        data-brief-table-entity={entity.id}
                        className="overflow-hidden rounded-sm border border-subtle"
                      >
                        <div className="bg-panel-raised px-2 py-1 text-xs font-semibold text-primary">
                          {entity.name || entity.id}
                        </div>
                        <table className="w-full border-collapse text-left text-[11px]">
                          <thead>
                            <tr className="border-t border-subtle text-muted">
                              <th className="px-2 py-1 font-medium">
                                {t("brief.env.data.columnName")}
                              </th>
                              <th className="px-2 py-1 font-medium">
                                {t("brief.env.data.columnType")}
                              </th>
                              <th className="px-2 py-1 font-medium">
                                {t("brief.env.data.nullable")}
                              </th>
                              <th className="px-2 py-1 font-medium">
                                {t("brief.env.data.primaryKey")}
                              </th>
                              <th className="px-2 py-1 font-medium">
                                {t("brief.env.data.foreignKey")}
                              </th>
                            </tr>
                          </thead>
                          <tbody>
                            {(entity.columns ?? []).map((column) => (
                              <tr
                                key={column.id}
                                data-brief-table-column={column.id}
                                className="border-t border-subtle text-secondary"
                              >
                                <td className="px-2 py-1 font-medium text-primary">
                                  {column.name}
                                </td>
                                <td className="px-2 py-1 font-mono">{column.data_type ?? ""}</td>
                                <td className="px-2 py-1">
                                  {column.nullable ? "NULL" : "NOT NULL"}
                                </td>
                                <td className="px-2 py-1">{column.primary_key ? "PK" : ""}</td>
                                <td className="px-2 py-1">{fkIds.has(column.id) ? "FK" : ""}</td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    );
                  })
                )}
              </PanelBody>
            </Panel>
          )}

          <Panel bordered data-brief-relations="true">
            <PanelHeader
              title={t("brief.env.data.relations")}
              actions={<Badge variant="outline">{relations.length}</Badge>}
            />
            <PanelBody className="space-y-2 p-3">
              {relations.length === 0 ? (
                <p className="text-[11px] text-muted">{t("brief.env.data.relationsEmpty")}</p>
              ) : (
                <ul role="list" className="space-y-2">
                  {relations.map((relation) => (
                    <li
                      key={relation.id}
                      data-brief-relation-row={relation.id}
                      data-relation-cardinality={relation.cardinality ?? "one_to_many"}
                      className="space-y-1.5 rounded-sm border border-subtle bg-panel-raised p-2"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Badge variant="info">
                          {cardinalityLabel(t, relation.cardinality)}
                        </Badge>
                        <span className="text-[11px] text-secondary">
                          {entityName(relation.from_entity)} → {entityName(relation.to_entity)}
                        </span>
                        <Button
                          variant="ghost"
                          size="xs"
                          className="ml-auto"
                          disabled={disabled}
                          aria-label={`${t("brief.env.data.deleteRelation")} ${relation.id}`}
                          onClick={() => deleteRelation(relation.id)}
                          data-brief-delete-relation={relation.id}
                        >
                          ×
                        </Button>
                      </div>
                      <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                        <label className="block space-y-1 text-[11px] text-secondary">
                          <span>{t("brief.env.data.fromEntity")}</span>
                          <Select
                            aria-label={`${t("brief.env.data.fromEntity")} ${relation.id}`}
                            value={relation.from_entity}
                            disabled={disabled}
                            onChange={(event) => {
                              const value = event.target.value;
                              updateRelation(relation.id, (draft) => {
                                draft.from_entity = value;
                              });
                            }}
                          >
                            {entities.map((entity) => (
                              <option key={entity.id} value={entity.id}>
                                {entity.name || entity.id}
                              </option>
                            ))}
                          </Select>
                        </label>
                        <label className="block space-y-1 text-[11px] text-secondary">
                          <span>{t("brief.env.data.toEntity")}</span>
                          <Select
                            aria-label={`${t("brief.env.data.toEntity")} ${relation.id}`}
                            value={relation.to_entity}
                            disabled={disabled}
                            onChange={(event) => {
                              const value = event.target.value;
                              updateRelation(relation.id, (draft) => {
                                draft.to_entity = value;
                              });
                            }}
                          >
                            {entities.map((entity) => (
                              <option key={entity.id} value={entity.id}>
                                {entity.name || entity.id}
                              </option>
                            ))}
                          </Select>
                        </label>
                        <label className="block space-y-1 text-[11px] text-secondary">
                          <span>{t("brief.env.data.cardinality")}</span>
                          <Select
                            aria-label={`${t("brief.env.data.cardinality")} ${relation.id}`}
                            value={relation.cardinality ?? "one_to_many"}
                            disabled={disabled}
                            onChange={(event) => {
                              const value = event.target.value as BriefWorkspaceCardinality;
                              updateRelation(relation.id, (draft) => {
                                draft.cardinality = value;
                              });
                            }}
                          >
                            {CARDINALITIES.map((cardinality) => (
                              <option key={cardinality} value={cardinality}>
                                {cardinalityLabel(t, cardinality)}
                              </option>
                            ))}
                          </Select>
                        </label>
                      </div>
                      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-3">
                        <label className="block space-y-1 text-[11px] text-secondary">
                          <span>{t("brief.env.data.relationLabel")}</span>
                          <Input
                            aria-label={`${t("brief.env.data.relationLabel")} ${relation.id}`}
                            value={relation.label ?? ""}
                            disabled={disabled}
                            onChange={(event) => {
                              const value = event.target.value;
                              updateRelation(relation.id, (draft) => {
                                draft.label = value;
                              });
                            }}
                          />
                        </label>
                        <label className="block space-y-1 text-[11px] text-secondary">
                          <span>{t("brief.env.data.fromColumns")}</span>
                          <Input
                            aria-label={`${t("brief.env.data.fromColumns")} ${relation.id}`}
                            value={(relation.from_columns ?? []).join(", ")}
                            disabled={disabled}
                            onChange={(event) => {
                              const values = event.target.value
                                .split(",")
                                .map((value) => value.trim())
                                .filter((value) => value.length > 0);
                              updateRelation(relation.id, (draft) => {
                                draft.from_columns = values;
                              });
                            }}
                          />
                        </label>
                        <label className="block space-y-1 text-[11px] text-secondary">
                          <span>{t("brief.env.data.toColumns")}</span>
                          <Input
                            aria-label={`${t("brief.env.data.toColumns")} ${relation.id}`}
                            value={(relation.to_columns ?? []).join(", ")}
                            disabled={disabled}
                            onChange={(event) => {
                              const values = event.target.value
                                .split(",")
                                .map((value) => value.trim())
                                .filter((value) => value.length > 0);
                              updateRelation(relation.id, (draft) => {
                                draft.to_columns = values;
                              });
                            }}
                          />
                        </label>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
              <Button
                size="xs"
                variant="secondary"
                disabled={disabled || entities.length < 2}
                onClick={addRelation}
                data-brief-add-relation="true"
              >
                {t("brief.env.data.addRelation")}
              </Button>
            </PanelBody>
          </Panel>
        </div>

        <Panel bordered data-brief-entity-editor="true">
          <PanelHeader
            title={t("brief.env.data.entities")}
            actions={
              selectedEntity ? (
                <Badge variant="outline" className="font-mono">
                  {selectedEntity.id}
                </Badge>
              ) : null
            }
          />
          <PanelBody className="space-y-2 p-3">
            {!selectedEntity ? (
              <p className="text-[11px] text-secondary">{t("brief.env.data.entitiesEmpty")}</p>
            ) : (
              <div className="space-y-2" data-brief-entity-form={selectedEntity.id}>
                <div className="flex flex-wrap gap-1">
                  {entities.map((entity) => (
                    <button
                      key={entity.id}
                      type="button"
                      onClick={() => setSelectedEntityId(entity.id)}
                      aria-pressed={selectedEntity.id === entity.id}
                      className={cn(
                        "rounded-sm border px-1.5 py-0.5 text-[10px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                        selectedEntity.id === entity.id
                          ? "border-brand bg-selected text-primary"
                          : "border-subtle bg-panel-raised text-secondary hover:bg-hover",
                      )}
                    >
                      {entity.name || entity.id}
                    </button>
                  ))}
                </div>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.data.entityName")}</span>
                  <Input
                    aria-label={t("brief.env.data.entityName")}
                    value={selectedEntity.name}
                    disabled={disabled}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateEntity(selectedEntity.id, (draft) => {
                        draft.name = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.data.entityDescription")}</span>
                  <Textarea
                    aria-label={t("brief.env.data.entityDescription")}
                    rows={2}
                    value={selectedEntity.description ?? ""}
                    disabled={disabled}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateEntity(selectedEntity.id, (draft) => {
                        draft.description = value;
                      });
                    }}
                  />
                </label>
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-semibold text-secondary">
                      {t("brief.env.data.columns")}
                    </span>
                    <Button
                      variant="secondary"
                      size="xs"
                      disabled={disabled}
                      onClick={() => addColumn(selectedEntity.id)}
                      data-brief-add-column="true"
                    >
                      {t("brief.env.data.addColumn")}
                    </Button>
                  </div>
                  <ul role="list" className="space-y-1.5">
                    {(selectedEntity.columns ?? []).map((column) => (
                      <li
                        key={column.id}
                        data-brief-column-row={column.id}
                        className="space-y-1 rounded-sm border border-subtle bg-panel-raised p-1.5"
                      >
                        <div className="grid grid-cols-2 gap-1">
                          <Input
                            aria-label={`${t("brief.env.data.columnName")} ${column.id}`}
                            value={column.name}
                            disabled={disabled}
                            onChange={(event) => {
                              const value = event.target.value;
                              updateColumn(selectedEntity.id, column.id, (draft) => {
                                draft.name = value;
                              });
                            }}
                          />
                          <Input
                            aria-label={`${t("brief.env.data.columnType")} ${column.id}`}
                            value={column.data_type ?? ""}
                            disabled={disabled}
                            onChange={(event) => {
                              const value = event.target.value;
                              updateColumn(selectedEntity.id, column.id, (draft) => {
                                draft.data_type = value;
                              });
                            }}
                          />
                        </div>
                        <div className="flex flex-wrap items-center gap-2 text-[10px] text-secondary">
                          <label className="inline-flex items-center gap-1">
                            <input
                              type="checkbox"
                              aria-label={`${t("brief.env.data.primaryKey")} ${column.id}`}
                              checked={Boolean(column.primary_key)}
                              disabled={disabled}
                              onChange={(event) => {
                                const checked = event.target.checked;
                                updateColumn(selectedEntity.id, column.id, (draft) => {
                                  draft.primary_key = checked;
                                });
                              }}
                            />
                            <span>{t("brief.env.data.primaryKey")}</span>
                          </label>
                          <label className="inline-flex items-center gap-1">
                            <input
                              type="checkbox"
                              aria-label={`${t("brief.env.data.nullable")} ${column.id}`}
                              checked={Boolean(column.nullable)}
                              disabled={disabled}
                              onChange={(event) => {
                                const checked = event.target.checked;
                                updateColumn(selectedEntity.id, column.id, (draft) => {
                                  draft.nullable = checked;
                                });
                              }}
                            />
                            <span>{t("brief.env.data.nullable")}</span>
                          </label>
                          <label className="inline-flex items-center gap-1">
                            <input
                              type="checkbox"
                              aria-label={`${t("brief.env.data.unique")} ${column.id}`}
                              checked={Boolean(column.unique)}
                              disabled={disabled}
                              onChange={(event) => {
                                const checked = event.target.checked;
                                updateColumn(selectedEntity.id, column.id, (draft) => {
                                  draft.unique = checked;
                                });
                              }}
                            />
                            <span>{t("brief.env.data.unique")}</span>
                          </label>
                          <Button
                            variant="ghost"
                            size="xs"
                            disabled={disabled}
                            aria-label={`${t("brief.env.data.deleteColumn")} ${column.id}`}
                            onClick={() => deleteColumn(selectedEntity.id, column.id)}
                          >
                            ×
                          </Button>
                        </div>
                      </li>
                    ))}
                  </ul>
                </div>
                <Button
                  variant="danger"
                  size="xs"
                  disabled={disabled}
                  onClick={() => deleteEntity(selectedEntity.id)}
                  data-brief-delete-entity={selectedEntity.id}
                >
                  {t("brief.env.data.deleteEntity")}
                </Button>
              </div>
            )}
          </PanelBody>
        </Panel>
      </div>
    </div>
  );
}
