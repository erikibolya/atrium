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
  ER_CARDINALITIES,
  erCardinalityLabel,
  erCardinalityShortLabel,
  erForeignKeyColumnIds,
  normalizeCardinality,
} from "./er";
import { ErCanvas } from "./erCanvas";
import {
  mutateWorkspace,
  nextWorkspaceId,
  type WorkspaceSectionProps,
} from "./workspace";

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value && typeof value === "object");
}

/** Defensive view model: malformed agent drafts must not crash the ER/graph renderer. */
function normalizeDataModels(value: unknown): BriefWorkspaceDataModel[] {
  if (!Array.isArray(value)) return [];
  const seenModels = new Set<string>();
  const models: BriefWorkspaceDataModel[] = [];
  for (const rawModel of value) {
    if (!isRecord(rawModel) || typeof rawModel.id !== "string" || seenModels.has(rawModel.id)) continue;
    seenModels.add(rawModel.id);
    const entities: BriefWorkspaceEntity[] = [];
    const seenEntities = new Set<string>();
    if (Array.isArray(rawModel.entities)) {
      for (const rawEntity of rawModel.entities) {
        if (!isRecord(rawEntity) || typeof rawEntity.id !== "string" || seenEntities.has(rawEntity.id)) continue;
        seenEntities.add(rawEntity.id);
        const columns: BriefWorkspaceColumn[] = [];
        const seenColumns = new Set<string>();
        if (Array.isArray(rawEntity.columns)) {
          for (const rawColumn of rawEntity.columns) {
            if (!isRecord(rawColumn) || typeof rawColumn.id !== "string" || seenColumns.has(rawColumn.id)) continue;
            seenColumns.add(rawColumn.id);
            columns.push({
              ...(rawColumn as unknown as BriefWorkspaceColumn),
              name: typeof rawColumn.name === "string" ? rawColumn.name : "",
            });
          }
        }
        entities.push({
          ...(rawEntity as unknown as BriefWorkspaceEntity),
          name: typeof rawEntity.name === "string" ? rawEntity.name : rawEntity.id,
          columns,
        });
      }
    }
    const relations: BriefWorkspaceRelation[] = [];
    const seenRelations = new Set<string>();
    if (Array.isArray(rawModel.relations)) {
      for (const rawRelation of rawModel.relations) {
        if (
          !isRecord(rawRelation) ||
          typeof rawRelation.id !== "string" ||
          typeof rawRelation.from_entity !== "string" ||
          typeof rawRelation.to_entity !== "string" ||
          seenRelations.has(rawRelation.id)
        ) {
          continue;
        }
        seenRelations.add(rawRelation.id);
        relations.push({
          ...(rawRelation as unknown as BriefWorkspaceRelation),
          from_columns: Array.isArray(rawRelation.from_columns)
            ? rawRelation.from_columns.filter((item): item is string => typeof item === "string")
            : undefined,
          to_columns: Array.isArray(rawRelation.to_columns)
            ? rawRelation.to_columns.filter((item): item is string => typeof item === "string")
            : undefined,
        });
      }
    }
    models.push({ ...(rawModel as unknown as BriefWorkspaceDataModel), entities, relations });
  }
  return models;
}

export function BriefEnvironmentDataModel({
  workspace,
  t,
  disabled,
  onChange,
}: WorkspaceSectionProps) {
  const models = React.useMemo(
    () => normalizeDataModels(workspace.data_models),
    [workspace.data_models],
  );
  const [selectedModelId, setSelectedModelId] = React.useState<string | null>(
    models[0]?.id ?? null,
  );
  const [view, setView] = React.useState<"visual" | "table">("visual");
  const [selectedEntityId, setSelectedEntityId] = React.useState<string | null>(
    models[0]?.entities?.[0]?.id ?? null,
  );
  const [selectedColumnId, setSelectedColumnId] = React.useState<string | null>(null);
  const [selectedRelationId, setSelectedRelationId] = React.useState<string | null>(null);
  const [collapsedIds, setCollapsedIds] = React.useState<ReadonlySet<string>>(
    () =>
      new Set<string>(
        (models[0]?.entities ?? []).length > 12
          ? (models[0]?.entities ?? []).slice(1).map((entity) => entity.id)
          : [],
      ),
  );
  const [focusNeighborhood, setFocusNeighborhood] = React.useState(true);

  const model =
    models.find((candidate) => candidate.id === selectedModelId) ?? models[0] ?? null;
  const entities = Array.isArray(model?.entities) ? model!.entities : [];
  const relations = Array.isArray(model?.relations) ? model!.relations : [];
  const selectedEntity =
    entities.find((entity) => entity.id === selectedEntityId) ?? entities[0] ?? null;
  const selectedRelation =
    relations.find((relation) => relation.id === selectedRelationId) ?? null;
  const selectedColumn = selectedEntity
    ? (selectedEntity.columns ?? []).find((column) => column.id === selectedColumnId) ?? null
    : null;
  const modelId = model?.id ?? null;
  const focusActive = focusNeighborhood && entities.length > 16 && Boolean(selectedEntity);
  const graphEntities = React.useMemo(() => {
    if (!focusActive || !selectedEntity) return entities;
    const keep = new Set<string>([selectedEntity.id]);
    for (const relation of relations) {
      if (relation.from_entity === selectedEntity.id) keep.add(relation.to_entity);
      if (relation.to_entity === selectedEntity.id) keep.add(relation.from_entity);
    }
    return entities.filter((entity) => keep.has(entity.id));
  }, [entities, relations, focusActive, selectedEntity]);
  const graphEntityIds = React.useMemo(() => new Set(graphEntities.map((entity) => entity.id)), [graphEntities]);
  const graphRelations = React.useMemo(
    () => relations.filter((relation) => graphEntityIds.has(relation.from_entity) && graphEntityIds.has(relation.to_entity)),
    [relations, graphEntityIds],
  );

  React.useEffect(() => {
    const initialEntities = models.find((candidate) => candidate.id === modelId)?.entities ?? [];
    setSelectedEntityId(null);
    setSelectedColumnId(null);
    setSelectedRelationId(null);
    setCollapsedIds(new Set<string>(initialEntities.length > 12 ? initialEntities.slice(1).map((entity) => entity.id) : []));
    setFocusNeighborhood(true);
    setView("visual");
    // Only reset selection when switching models, never on ordinary workspace edits.
    // eslint-disable-next-line react-hooks/exhaustive-deps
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

  const selectEntity = React.useCallback(
    (entityId: string) => {
      setSelectedEntityId(entityId);
      setSelectedColumnId(null);
      setSelectedRelationId(null);
      // Expand the inspected entity but never collapse the user's other expanded entities.
      setCollapsedIds((previous) => {
        if (!previous.has(entityId)) return previous;
        const next = new Set(previous);
        next.delete(entityId);
        return next;
      });
    },
    [],
  );

  const selectColumn = React.useCallback((entityId: string, columnId: string) => {
    setSelectedEntityId(entityId);
    setSelectedColumnId(columnId);
    setSelectedRelationId(null);
  }, []);

  const selectRelation = React.useCallback((relationId: string) => {
    setSelectedRelationId(relationId);
    setSelectedColumnId(null);
  }, []);

  const toggleCollapse = React.useCallback((entityId: string) => {
    setCollapsedIds((previous) => {
      const next = new Set(previous);
      if (next.has(entityId)) next.delete(entityId);
      else next.add(entityId);
      return next;
    });
  }, []);

  const collapseAll = React.useCallback(() => {
    setCollapsedIds(new Set(entities.map((entity) => entity.id)));
  }, [entities]);

  const expandAll = React.useCallback(() => {
    setCollapsedIds(new Set<string>());
  }, []);

  const clearTransientSelection = React.useCallback(() => {
    setSelectedColumnId(null);
    setSelectedRelationId(null);
  }, []);

  const addEntity = () => {
    const existingEntityIds = models.flatMap((candidate) =>
      (candidate.entities ?? []).map((entity) => entity.id),
    );
    const allColumnIds = models.flatMap((candidate) =>
      (candidate.entities ?? []).flatMap((entity) =>
        (entity.columns ?? []).map((column) => column.id),
      ),
    );
    const id = nextWorkspaceId("entity", existingEntityIds);
    const idColumnId = nextWorkspaceId("column", allColumnIds);
    const entity: BriefWorkspaceEntity = {
      id,
      name: t("brief.env.data.newEntity"),
      description: "",
      columns: [
        {
          id: idColumnId,
          name: "id",
          data_type: "uuid",
          primary_key: true,
          nullable: false,
        },
      ],
    };
    if (!model) {
      const newModelId = nextWorkspaceId("model", models.map((candidate) => candidate.id));
      const newModel: BriefWorkspaceDataModel = {
        id: newModelId,
        title: t("brief.env.data.title"),
        description: "",
        entities: [entity],
        relations: [],
      };
      onChange(
        mutateWorkspace(workspace, (draft) => {
          draft.data_models = [...(draft.data_models ?? []), newModel];
        }),
      );
      setSelectedModelId(newModelId);
    } else {
      changeModel((draft) => {
        draft.entities = [...(draft.entities ?? []), entity];
      });
    }
    setSelectedEntityId(id);
    setSelectedColumnId(null);
    setSelectedRelationId(null);
    setView("visual");
  };

  const deleteEntity = (entityId: string) => {
    const removedRelationIds = new Set(
      relations
        .filter(
          (relation) =>
            relation.from_entity === entityId || relation.to_entity === entityId,
        )
        .map((relation) => relation.id),
    );
    changeModel((draft) => {
      draft.entities = (draft.entities ?? []).filter((entity) => entity.id !== entityId);
      draft.relations = (draft.relations ?? []).filter(
        (relation) =>
          relation.from_entity !== entityId && relation.to_entity !== entityId,
      );
    });
    setCollapsedIds((previous) => {
      if (!previous.has(entityId)) return previous;
      const next = new Set(previous);
      next.delete(entityId);
      return next;
    });
    if (selectedEntity?.id === entityId) {
      setSelectedEntityId(entities.find((entity) => entity.id !== entityId)?.id ?? null);
    }
    setSelectedColumnId(null);
    if (selectedRelationId && removedRelationIds.has(selectedRelationId)) {
      setSelectedRelationId(null);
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
    setSelectedColumnId(id);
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

  const renameColumn = (entityId: string, columnId: string, nextName: string) => {
    const entity = entities.find((candidate) => candidate.id === entityId);
    const column = entity?.columns?.find((candidate) => candidate.id === columnId);
    const previousName = column?.name;
    changeModel((draft) => {
      const targetEntity = (draft.entities ?? []).find((candidate) => candidate.id === entityId);
      const targetColumn = (targetEntity?.columns ?? []).find((candidate) => candidate.id === columnId);
      if (targetColumn) targetColumn.name = nextName;
      if (previousName === nextName) return;
      // Keep relation column references in sync so FK markers/handles survive a rename.
      draft.relations = (draft.relations ?? []).map((relation) => {
        if (relation.from_entity !== entityId && relation.to_entity !== entityId) return relation;
        return {
          ...relation,
          ...(relation.from_columns && relation.from_entity === entityId
            ? { from_columns: relation.from_columns.map((value) => (value === previousName ? nextName : value)) }
            : {}),
          ...(relation.to_columns && relation.to_entity === entityId
            ? { to_columns: relation.to_columns.map((value) => (value === previousName ? nextName : value)) }
            : {}),
        };
      });
    });
  };

  const deleteColumn = (entityId: string, columnId: string) => {
    const entity = entities.find((candidate) => candidate.id === entityId);
    const column = entity?.columns?.find((candidate) => candidate.id === columnId);
    const refs = new Set([columnId, column?.name].filter(Boolean) as string[]);
    changeModel((draft) => {
      const target = (draft.entities ?? []).find((candidate) => candidate.id === entityId);
      if (target) {
        target.columns = (target.columns ?? []).filter(
          (candidate) => candidate.id !== columnId,
        );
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
    if (selectedColumnId === columnId) setSelectedColumnId(null);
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
    setSelectedRelationId(id);
    setSelectedColumnId(null);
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
    if (selectedRelationId === relationId) setSelectedRelationId(null);
  };

  if (!model) {
    return (
      <Panel bordered data-brief-data-model-empty="true">
        <PanelBody className="flex flex-col items-start gap-2 p-4 text-xs text-secondary">
          <p>{t("brief.env.data.empty")}</p>
          <Button
            size="xs"
            variant="secondary"
            disabled={disabled}
            onClick={addEntity}
            data-brief-add-entity="true"
            data-brief-add-model="true"
          >
            <Plus className="size-3" aria-hidden="true" />
            {t("brief.env.data.addEntity")}
          </Button>
        </PanelBody>
      </Panel>
    );
  }

  const entityName = (id: string) =>
    entities.find((entity) => entity.id === id)?.name ?? id;
  const hasDataModelName = Boolean(model.title);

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
              {hasDataModelName ? model.title : t("brief.env.data.title")}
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
              title={t("brief.env.data.showGraph")}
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
              title={t("brief.env.data.showTable")}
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
        <div className="min-w-0 space-y-3">
          {view === "visual" ? (
            <Panel bordered data-brief-er-panel="true">
              <PanelHeader
                title={t("brief.env.data.showGraph")}
                actions={
                  <div className="flex items-center gap-1.5">
                    {entities.length > 16 ? (
                      <Button
                        size="xs"
                        variant={focusNeighborhood ? "primary" : "secondary"}
                        onClick={() => setFocusNeighborhood((value) => !value)}
                        data-brief-er-focus-toggle="true"
                        data-focus-active={focusNeighborhood ? "true" : "false"}
                      >
                        {focusNeighborhood
                          ? t("brief.env.data.focusNeighborhood", { count: graphEntities.length })
                          : t("brief.env.data.showAllEntities", { count: entities.length })}
                      </Button>
                    ) : null}
                    <Badge variant="outline">{graphEntities.length}</Badge>
                  </div>
                }
              />
              <PanelBody className="p-2">
                {entities.length === 0 ? (
                  <p className="p-2 text-xs text-secondary">
                    {t("brief.env.data.entitiesEmpty")}
                  </p>
                ) : (
                  <ErCanvas
                    entities={graphEntities}
                    relations={graphRelations}
                    allRelations={relations}
                    selectedEntityId={selectedEntity?.id ?? null}
                    selectedColumnId={selectedColumn?.id ?? null}
                    selectedRelationId={selectedRelation?.id ?? null}
                    collapsedIds={collapsedIds}
                    disabled={disabled}
                    t={t}
                    onSelectEntity={selectEntity}
                    onSelectColumn={selectColumn}
                    onSelectRelation={selectRelation}
                    onToggleCollapse={toggleCollapse}
                    onCollapseAll={collapseAll}
                    onExpandAll={expandAll}
                    onPaneClick={clearTransientSelection}
                  />
                )}
              </PanelBody>
            </Panel>
          ) : (
            <Panel bordered data-brief-er-table="true">
              <PanelHeader
                title={t("brief.env.data.showTable")}
                actions={<Badge variant="outline">{entities.length}</Badge>}
              />
              <PanelBody className="space-y-3 p-3">
                {entities.length === 0 ? (
                  <p className="text-xs text-secondary">
                    {t("brief.env.data.entitiesEmpty")}
                  </p>
                ) : (
                  entities.map((entity) => {
                    const fkIds = erForeignKeyColumnIds(entity, relations);
                    const isSelectedEntity = selectedEntity?.id === entity.id;
                    return (
                      <div
                        key={entity.id}
                        data-brief-table-entity={entity.id}
                        className={cn(
                          "overflow-hidden rounded-sm border",
                          isSelectedEntity ? "border-brand" : "border-subtle",
                        )}
                      >
                        <button
                          type="button"
                          onClick={() => selectEntity(entity.id)}
                          className={cn(
                            "block w-full px-2 py-1 text-left text-xs font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                            isSelectedEntity
                              ? "bg-selected text-primary"
                              : "bg-panel-raised text-primary hover:bg-hover",
                          )}
                        >
                          {entity.name || entity.id}
                        </button>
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
                            {(entity.columns ?? []).map((column) => {
                              const isSelectedColumn = selectedColumnId === column.id;
                              return (
                                <tr
                                  key={column.id}
                                  data-brief-table-column={column.id}
                                  data-column-pk={column.primary_key ? "true" : "false"}
                                  data-column-fk={fkIds.has(column.id) ? "true" : "false"}
                                  data-column-selected={isSelectedColumn ? "true" : "false"}
                                  className={cn(
                                    "cursor-pointer border-t border-subtle",
                                    isSelectedColumn
                                      ? "bg-selected text-primary"
                                      : "text-secondary hover:bg-hover",
                                  )}
                                  onClick={() => selectColumn(entity.id, column.id)}
                                >
                                  <td className="px-2 py-1 font-medium text-primary">
                                    {column.name}
                                  </td>
                                  <td className="px-2 py-1 font-mono">
                                    {column.data_type ?? ""}
                                  </td>
                                  <td className="px-2 py-1">
                                    {column.nullable ? "NULL" : "NOT NULL"}
                                  </td>
                                  <td className="px-2 py-1">
                                    {column.primary_key ? "PK" : ""}
                                  </td>
                                  <td className="px-2 py-1">
                                    {fkIds.has(column.id) ? "FK" : ""}
                                  </td>
                                </tr>
                              );
                            })}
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
                  {relations.map((relation) => {
                    const isSelectedRelation = selectedRelation?.id === relation.id;
                    return (
                      <li
                        key={relation.id}
                        data-brief-relation-row={relation.id}
                        data-relation-cardinality={relation.cardinality ?? "one_to_many"}
                        data-relation-selected={isSelectedRelation ? "true" : "false"}
                        onClick={() => selectRelation(relation.id)}
                        className={cn(
                          "space-y-1.5 rounded-sm border p-2",
                          isSelectedRelation
                            ? "border-brand bg-selected"
                            : "border-subtle bg-panel-raised",
                        )}
                      >
                        <div className="flex flex-wrap items-center gap-1.5">
                          <Badge variant="info">
                            {erCardinalityLabel(t, relation.cardinality)}
                          </Badge>
                          <span
                            data-brief-relation-id={relation.id}
                            className="font-mono text-[10px] text-muted"
                          >
                            {erCardinalityShortLabel(t, relation.cardinality)}
                          </span>
                          <span className="text-[11px] text-secondary">
                            {entityName(relation.from_entity)} → {entityName(relation.to_entity)}
                          </span>
                          <Button
                            variant="ghost"
                            size="xs"
                            className="ml-auto"
                            disabled={disabled}
                            aria-label={`${t("brief.env.data.deleteRelation")} ${relation.id}`}
                            onClick={(event) => {
                              event.stopPropagation();
                              deleteRelation(relation.id);
                            }}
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
                              value={normalizeCardinality(relation.cardinality)}
                              disabled={disabled}
                              onChange={(event) => {
                                const value = event.target.value;
                                updateRelation(relation.id, (draft) => {
                                  draft.cardinality = value as BriefWorkspaceCardinality;
                                });
                              }}
                            >
                              {ER_CARDINALITIES.map((cardinality) => (
                                <option key={cardinality} value={cardinality}>
                                  {erCardinalityLabel(t, cardinality)}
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
                    );
                  })}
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
            {selectedRelation ? (
              <div
                data-brief-selected-relation={selectedRelation.id}
                className="space-y-1 rounded-sm border border-brand bg-selected p-2 text-[11px]"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge variant="info">
                    {erCardinalityLabel(t, selectedRelation.cardinality)}
                  </Badge>
                  <span className="font-medium text-primary">
                    {entityName(selectedRelation.from_entity)} →{" "}
                    {entityName(selectedRelation.to_entity)}
                  </span>
                </div>
                {selectedRelation.label ? (
                  <p className="text-secondary">{selectedRelation.label}</p>
                ) : null}
              </div>
            ) : null}
            {!selectedEntity ? (
              <p className="text-[11px] text-secondary">{t("brief.env.data.entitiesEmpty")}</p>
            ) : (
              <div className="space-y-2" data-brief-entity-form={selectedEntity.id}>
                <div className="text-[11px] font-semibold uppercase tracking-wide text-secondary">
                  {t("brief.env.data.selectedEntity")}
                </div>
                <div className="flex flex-wrap gap-1">
                  {entities.map((entity) => (
                    <button
                      key={entity.id}
                      type="button"
                      onClick={() => selectEntity(entity.id)}
                      aria-pressed={selectedEntity.id === entity.id}
                      data-er-inspector-entity={entity.id}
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
                    {(selectedEntity.columns ?? []).map((column) => {
                      const isSelectedColumn = selectedColumnId === column.id;
                      return (
                        <li
                          key={column.id}
                          data-brief-column-row={column.id}
                          data-brief-column-selected={isSelectedColumn ? "true" : "false"}
                          onClick={() => setSelectedColumnId(column.id)}
                          className={cn(
                            "space-y-1 rounded-sm border p-1.5",
                            isSelectedColumn
                              ? "border-brand bg-selected"
                              : "border-subtle bg-panel-raised",
                          )}
                        >
                          <div className="grid grid-cols-2 gap-1">
                            <Input
                              aria-label={`${t("brief.env.data.columnName")} ${column.id}`}
                              value={column.name}
                              disabled={disabled}
                              onChange={(event) => {
                                renameColumn(selectedEntity.id, column.id, event.target.value);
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
                              onClick={(event) => {
                                event.stopPropagation();
                                deleteColumn(selectedEntity.id, column.id);
                              }}
                            >
                              ×
                            </Button>
                          </div>
                        </li>
                      );
                    })}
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
