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
} from "@atrium/ui";

import type {
  BriefWorkspaceDiagram,
  BriefWorkspaceDiagramEdge,
  BriefWorkspaceDiagramNode,
} from "./types";
import { useSectionDrafts } from "./BriefEnvironmentDrafts";
import { BriefDiagramCanvas } from "./diagramFlow";
import { diagramActiveStepEdgeIds } from "./diagramLayout";
import {
  diagramKindLabel,
  diagramStepOrder,
  isStepThroughDiagram,
  mutateWorkspace,
  nextWorkspaceId,
  type WorkspaceSectionProps,
} from "./workspace";

function updateDiagram(
  workspace: WorkspaceSectionProps["workspace"],
  diagramId: string,
  mutator: (diagram: BriefWorkspaceDiagram) => void,
) {
  return mutateWorkspace(workspace, (draft) => {
    const diagram = (draft.diagrams ?? []).find((candidate) => candidate.id === diagramId);
    if (diagram) mutator(diagram);
  });
}

export function BriefEnvironmentDiagrams({
  workspace,
  t,
  disabled,
  onChange,
}: WorkspaceSectionProps) {
  const diagrams = workspace.diagrams ?? [];
  const [selectedDiagramId, setSelectedDiagramId] = React.useState<string | null>(
    diagrams[0]?.id ?? null,
  );
  const [selectedNodeId, setSelectedNodeId] = React.useState<string | null>(null);
  const [stepIndex, setStepIndex] = React.useState(0);
  const { edges: edgeDrafts, setEdges } = useSectionDrafts();

  const diagram =
    diagrams.find((candidate) => candidate.id === selectedDiagramId) ??
    diagrams[0] ??
    null;
  const diagramId = diagram?.id ?? null;
  const edgeDraft = diagramId ? edgeDrafts.get(diagramId) : undefined;
  const { from: edgeFrom = "", to: edgeTo = "", label: edgeLabel = "" } = edgeDraft ?? {};
  const editEdge = (field: "from" | "to" | "label", value: string) => {
    if (!diagramId) return;
    setEdges(current => new Map(current).set(diagramId, {
      from: edgeFrom, to: edgeTo, label: edgeLabel, [field]: value,
    }));
  };
  const nodes = diagram?.nodes ?? [];
  const edges = diagram?.edges ?? [];
  const stepOrder = diagram ? diagramStepOrder(diagram) : [];
  const stepThrough = isStepThroughDiagram(diagram);
  const clampedStepIndex =
    stepOrder.length > 0 ? Math.min(stepIndex, stepOrder.length - 1) : -1;
  const activeStepId =
    stepThrough && clampedStepIndex >= 0 ? stepOrder[clampedStepIndex] ?? null : null;
  const previousStepId =
    stepThrough && clampedStepIndex > 0 ? stepOrder[clampedStepIndex - 1] ?? null : null;
  const activeEdgeIds = React.useMemo(
    () =>
      diagram
        ? diagramActiveStepEdgeIds(diagram, activeStepId, previousStepId)
        : new Set<string>(),
    [diagram, activeStepId, previousStepId],
  );
  const selectNode = React.useCallback((nodeId: string) => {
    setSelectedNodeId(nodeId);
  }, []);

  React.useEffect(() => {
    setSelectedNodeId(null);
    setStepIndex(0);
  }, [diagramId]);

  const selectedNode = nodes.find((node) => node.id === selectedNodeId) ?? null;

  const changeDiagram = (mutator: (draft: BriefWorkspaceDiagram) => void) => {
    if (!diagram) return;
    onChange(updateDiagram(workspace, diagram.id, mutator));
  };

  const addNode = () => {
    if (!diagram) return;
    const id = nextWorkspaceId(
      "node",
      nodes.map((node) => node.id),
    );
    const existingNormalized =
      nodes.length === 0 ||
      nodes.every(
        (node) =>
          typeof node.x !== "number" ||
          typeof node.y !== "number" ||
          (node.x >= 0 && node.x <= 1 && node.y >= 0 && node.y <= 1),
      );
    const index = nodes.length;
    const x = existingNormalized
      ? 0.15 + (index % 3) * 0.3
      : 150 + (index % 3) * 280;
    const y = existingNormalized
      ? 0.2 + (Math.floor(index / 3) % 3) * 0.3
      : 90 + Math.floor(index / 3) * 140;
    const node: BriefWorkspaceDiagramNode = {
      id,
      kind: "step",
      title: t("brief.env.diagrams.newNodeTitle"),
      text: "",
      x,
      y,
    };
    changeDiagram((draft) => {
      draft.nodes = [...(draft.nodes ?? []), node];
    });
    setSelectedNodeId(id);
  };

  const deleteNode = (nodeId: string) => {
    changeDiagram((draft) => {
      draft.nodes = (draft.nodes ?? []).filter((node) => node.id !== nodeId);
      draft.edges = (draft.edges ?? []).filter(
        (edge) => edge.from !== nodeId && edge.to !== nodeId,
      );
    });
    if (selectedNodeId === nodeId) setSelectedNodeId(null);
  };

  const updateNode = (
    nodeId: string,
    mutator: (draft: BriefWorkspaceDiagramNode) => void,
  ) => {
    changeDiagram((draft) => {
      const node = (draft.nodes ?? []).find((candidate) => candidate.id === nodeId);
      if (node) mutator(node);
    });
  };

  const edgeFromValue = nodes.some((node) => node.id === edgeFrom)
    ? edgeFrom
    : nodes[0]?.id ?? "";
  const edgeToValue = nodes.some((node) => node.id === edgeTo)
    ? edgeTo
    : nodes.find((node) => node.id !== edgeFromValue)?.id ?? nodes[0]?.id ?? "";

  const addEdge = () => {
    if (!diagram || !edgeFromValue || !edgeToValue || edgeFromValue === edgeToValue) return;
    const id = nextWorkspaceId(
      "edge",
      edges.map((edge) => edge.id),
    );
    const edge: BriefWorkspaceDiagramEdge = {
      id,
      from: edgeFromValue,
      to: edgeToValue,
      kind: "flow",
      label: edgeLabel.trim(),
    };
    changeDiagram((draft) => {
      draft.edges = [...(draft.edges ?? []), edge];
    });
    editEdge("label", "");
  };

  const deleteEdge = (edgeId: string) => {
    changeDiagram((draft) => {
      draft.edges = (draft.edges ?? []).filter((edge) => edge.id !== edgeId);
    });
  };

  if (!diagram) {
    return (
      <Panel bordered data-brief-diagrams-empty="true">
        <PanelBody className="p-4 text-xs text-secondary">
          {t("brief.env.diagrams.empty")}
        </PanelBody>
      </Panel>
    );
  }

  const activeStepNode = activeStepId
    ? nodes.find((node) => node.id === activeStepId) ?? null
    : null;

  return (
    <div className="space-y-3" data-brief-diagrams={diagram.id}>
      <div className="flex flex-wrap items-end gap-2">
        <label className="block min-w-56 flex-1 space-y-1 text-[11px] text-secondary">
          <span>{t("brief.env.diagrams.select")}</span>
          <Select
            aria-label={t("brief.env.diagrams.select")}
            value={diagram.id}
            data-brief-diagram-select="true"
            onChange={(event) => setSelectedDiagramId(event.target.value)}
          >
            {diagrams.map((candidate) => (
              <option key={candidate.id} value={candidate.id}>
                {candidate.title || candidate.id}
              </option>
            ))}
          </Select>
        </label>
        <div className="flex items-center gap-1.5 pb-1">
          <h2 className="text-sm font-semibold text-primary">
            {t("brief.env.diagrams.title")}
          </h2>
          {diagram.kind ? (
            <Badge variant="outline" data-brief-diagram-kind={diagram.kind}>
              {diagramKindLabel(t, diagram.kind)}
            </Badge>
          ) : null}
        </div>
      </div>
      {diagram.description ? (
        <p className="text-xs leading-relaxed text-secondary">{diagram.description}</p>
      ) : null}

      <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_330px]">
        <div className="space-y-2">
          <Panel bordered>
            <PanelHeader
              title={diagram.title || diagram.id}
              actions={
                <Button
                  size="xs"
                  variant="secondary"
                  disabled={disabled}
                  onClick={addNode}
                  data-brief-add-node="true"
                >
                  <Plus className="size-3" aria-hidden="true" />
                  {t("brief.env.diagrams.addNode")}
                </Button>
              }
            />
            <PanelBody className="p-2">
              <BriefDiagramCanvas
                diagram={diagram}
                selectedNodeId={selectedNodeId}
                activeStepId={activeStepId}
                activeEdgeIds={activeEdgeIds}
                canvasLabel={t("brief.env.diagrams.canvas")}
                onSelectNode={selectNode}
              />
            </PanelBody>
          </Panel>

          {stepThrough ? (
            <Panel bordered data-brief-step-through="true">
              <PanelHeader
                title={t("brief.env.diagrams.stepThrough")}
                actions={
                  stepOrder.length > 0 ? (
                    <span className="font-mono text-[11px] text-muted" data-step-counter="true">
                      {t("brief.env.diagrams.stepCounter", {
                        current: Math.min(stepIndex, stepOrder.length - 1) + 1,
                        total: stepOrder.length,
                      })}
                    </span>
                  ) : null
                }
              />
              <PanelBody className="flex flex-wrap items-center gap-2 p-2">
                <Button
                  size="xs"
                  variant="secondary"
                  disabled={stepIndex <= 0}
                  onClick={() => setStepIndex((value) => Math.max(0, value - 1))}
                  data-brief-step-prev="true"
                >
                  {t("brief.env.diagrams.prevStep")}
                </Button>
                <Button
                  size="xs"
                  variant="secondary"
                  disabled={stepOrder.length === 0 || stepIndex >= stepOrder.length - 1}
                  onClick={() =>
                    setStepIndex((value) => Math.min(stepOrder.length - 1, value + 1))
                  }
                  data-brief-step-next="true"
                >
                  {t("brief.env.diagrams.nextStep")}
                </Button>
                <span
                  className="text-xs font-medium text-primary"
                  data-step-active-node={activeStepId ?? ""}
                >
                  {activeStepNode?.title ?? ""}
                </span>
              </PanelBody>
            </Panel>
          ) : null}
        </div>

        <div className="space-y-3">
          <Panel bordered data-brief-node-inspector="true">
            <PanelHeader title={t("brief.env.diagrams.inspector")} />
            <PanelBody className="space-y-2 p-3">
              {!selectedNode ? (
                <p className="text-[11px] text-secondary">
                  {t("brief.env.diagrams.noNode")}
                </p>
              ) : (
                <div className="space-y-2" data-brief-node-editor={selectedNode.id}>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.diagrams.nodeTitle")}</span>
                    <Input
                      aria-label={t("brief.env.diagrams.nodeTitle")}
                      value={selectedNode.title}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateNode(selectedNode.id, (draft) => {
                          draft.title = value;
                        });
                      }}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.diagrams.nodeText")}</span>
                    <Textarea
                      aria-label={t("brief.env.diagrams.nodeText")}
                      rows={3}
                      value={selectedNode.text ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateNode(selectedNode.id, (draft) => {
                          draft.text = value;
                        });
                      }}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.diagrams.nodeGroup")}</span>
                    <Input
                      aria-label={t("brief.env.diagrams.nodeGroup")}
                      value={selectedNode.group ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateNode(selectedNode.id, (draft) => {
                          if (value) draft.group = value;
                          else delete draft.group;
                        });
                      }}
                    />
                  </label>
                  <div className="grid grid-cols-2 gap-2">
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.env.diagrams.nodeX")}</span>
                      <Input
                        aria-label={t("brief.env.diagrams.nodeX")}
                        type="number"
                        value={selectedNode.x ?? ""}
                        disabled={disabled}
                        onChange={(event) => {
                          const raw = event.target.value;
                          if (raw.trim() === "") return;
                          const value = Number(raw);
                          if (!Number.isFinite(value)) return;
                          updateNode(selectedNode.id, (draft) => {
                            draft.x = value;
                          });
                        }}
                      />
                    </label>
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.env.diagrams.nodeY")}</span>
                      <Input
                        aria-label={t("brief.env.diagrams.nodeY")}
                        type="number"
                        value={selectedNode.y ?? ""}
                        disabled={disabled}
                        onChange={(event) => {
                          const raw = event.target.value;
                          if (raw.trim() === "") return;
                          const value = Number(raw);
                          if (!Number.isFinite(value)) return;
                          updateNode(selectedNode.id, (draft) => {
                            draft.y = value;
                          });
                        }}
                      />
                    </label>
                  </div>
                  <Button
                    variant="danger"
                    size="xs"
                    disabled={disabled}
                    onClick={() => deleteNode(selectedNode.id)}
                    data-brief-delete-node="true"
                  >
                    {t("brief.env.diagrams.deleteNode")}
                  </Button>
                </div>
              )}
            </PanelBody>
          </Panel>

          <Panel bordered data-brief-edge-editor="true">
            <PanelHeader
              title={t("brief.env.diagrams.edges")}
              actions={<Badge variant="outline">{edges.length}</Badge>}
            />
            <PanelBody className="space-y-2 p-3">
              {edges.length === 0 ? (
                <p className="text-[11px] text-muted">{t("brief.env.diagrams.noEdges")}</p>
              ) : (
                <ul role="list" className="space-y-1">
                  {edges.map((edge) => (
                    <li
                      key={edge.id}
                      data-brief-edge-row={edge.id}
                      className="flex items-center gap-1.5 rounded-sm border border-subtle bg-panel-raised px-2 py-1 text-[11px]"
                    >
                      <span className="min-w-0 flex-1 truncate text-secondary">
                        {edge.from} → {edge.to}
                        {edge.label ? ` · ${edge.label}` : ""}
                      </span>
                      <Button
                        variant="ghost"
                        size="xs"
                        disabled={disabled}
                        aria-label={`${t("brief.env.diagrams.deleteEdge")} ${edge.id}`}
                        onClick={() => deleteEdge(edge.id)}
                      >
                        ×
                      </Button>
                    </li>
                  ))}
                </ul>
              )}
              <div className="grid grid-cols-2 gap-1.5">
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.diagrams.from")}</span>
                  <Select
                    aria-label={t("brief.env.diagrams.from")}
                    value={edgeFromValue}
                    disabled={disabled || nodes.length < 2}
                    onChange={(event) => editEdge("from", event.target.value)}
                  >
                    {nodes.map((node) => (
                      <option key={node.id} value={node.id}>
                        {node.title || node.id}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.diagrams.to")}</span>
                  <Select
                    aria-label={t("brief.env.diagrams.to")}
                    value={edgeToValue}
                    disabled={disabled || nodes.length < 2}
                    onChange={(event) => editEdge("to", event.target.value)}
                  >
                    {nodes.map((node) => (
                      <option key={node.id} value={node.id}>
                        {node.title || node.id}
                      </option>
                    ))}
                  </Select>
                </label>
              </div>
              <label className="block space-y-1 text-[11px] text-secondary">
                <span>{t("brief.env.diagrams.edgeLabel")}</span>
                <Input
                  aria-label={t("brief.env.diagrams.edgeLabel")}
                  value={edgeLabel}
                  disabled={disabled}
                  onChange={(event) => editEdge("label", event.target.value)}
                />
              </label>
              <Button
                size="xs"
                variant="secondary"
                disabled={
                  disabled ||
                  nodes.length < 2 ||
                  !edgeFromValue ||
                  !edgeToValue ||
                  edgeFromValue === edgeToValue
                }
                onClick={addEdge}
                data-brief-add-edge="true"
              >
                {t("brief.env.diagrams.addEdge")}
              </Button>
            </PanelBody>
          </Panel>
        </div>
      </div>
    </div>
  );
}
