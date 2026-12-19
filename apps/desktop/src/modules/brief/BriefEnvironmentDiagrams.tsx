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
import {
  DIAGRAM_HEIGHT,
  DIAGRAM_WIDTH,
  diagramEdgePoints,
  diagramKindLabel,
  diagramNodeBoxes,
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
  const [edgeFrom, setEdgeFrom] = React.useState("");
  const [edgeTo, setEdgeTo] = React.useState("");
  const [edgeLabel, setEdgeLabel] = React.useState("");

  const diagram =
    diagrams.find((candidate) => candidate.id === selectedDiagramId) ??
    diagrams[0] ??
    null;
  const diagramId = diagram?.id ?? null;
  const nodes = diagram?.nodes ?? [];
  const edges = diagram?.edges ?? [];
  const boxes = diagram ? diagramNodeBoxes(diagram) : new Map();
  const stepOrder = diagram ? diagramStepOrder(diagram) : [];
  const stepThrough = isStepThroughDiagram(diagram);
  const activeStepId =
    stepThrough && stepOrder.length > 0
      ? stepOrder[Math.min(stepIndex, stepOrder.length - 1)] ?? null
      : null;

  React.useEffect(() => {
    setSelectedNodeId(null);
    setStepIndex(0);
    setEdgeFrom("");
    setEdgeTo("");
    setEdgeLabel("");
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
    setEdgeLabel("");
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
              <svg
                role="img"
                aria-label={t("brief.env.diagrams.canvas")}
                data-brief-diagram-canvas={diagram.id}
                data-brief-diagram-kind={diagram.kind ?? ""}
                viewBox={`0 0 ${DIAGRAM_WIDTH} ${DIAGRAM_HEIGHT}`}
                className="h-auto w-full rounded-sm border border-subtle bg-canvas"
              >
                <defs>
                  <marker
                    id="brief-diagram-arrow"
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
                {edges.map((edge) => {
                  const fromBox = boxes.get(edge.from);
                  const toBox = boxes.get(edge.to);
                  if (!fromBox || !toBox) return null;
                  const points = diagramEdgePoints(fromBox, toBox);
                  const midX = (points.x1 + points.x2) / 2;
                  const midY = (points.y1 + points.y2) / 2;
                  return (
                    <g key={edge.id} data-brief-edge={edge.id} data-edge-from={edge.from} data-edge-to={edge.to}>
                      <line
                        x1={points.x1}
                        y1={points.y1}
                        x2={points.x2}
                        y2={points.y2}
                        style={{ stroke: "var(--atrium-node-border)" }}
                        strokeWidth={2}
                        markerEnd="url(#brief-diagram-arrow)"
                      />
                      {edge.label ? (
                        <text
                          x={midX}
                          y={midY - 4}
                          textAnchor="middle"
                          fontSize={10}
                          style={{ fill: "var(--atrium-text-muted)" }}
                        >
                          {edge.label}
                        </text>
                      ) : null}
                    </g>
                  );
                })}
                {nodes.map((node) => {
                  const box = boxes.get(node.id);
                  if (!box) return null;
                  const isSelected = selectedNodeId === node.id;
                  const isActive = activeStepId === node.id;
                  return (
                    <g
                      key={node.id}
                      data-brief-node-id={node.id}
                      data-node-title={node.title}
                      data-node-selected={isSelected ? "true" : "false"}
                      data-node-step-active={isActive ? "true" : "false"}
                      role="button"
                      tabIndex={0}
                      aria-label={node.title || node.id}
                      aria-pressed={isSelected}
                      className="cursor-pointer outline-none"
                      onClick={() => setSelectedNodeId(node.id)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter" || event.key === " ") {
                          event.preventDefault();
                          setSelectedNodeId(node.id);
                        }
                      }}
                    >
                      <rect
                        x={box.x}
                        y={box.y}
                        width={box.width}
                        height={box.height}
                        rx={8}
                        style={{
                          fill: isActive
                            ? "var(--atrium-bg-selected)"
                            : "var(--atrium-node-bg)",
                          stroke:
                            isActive || isSelected
                              ? "var(--atrium-node-selected)"
                              : "var(--atrium-node-border)",
                        }}
                        strokeWidth={isActive ? 4 : isSelected ? 3 : 1.5}
                      />
                      <text
                        x={box.x + box.width / 2}
                        y={box.y + (node.text ? 26 : 36)}
                        textAnchor="middle"
                        fontSize={12}
                        style={{ fill: "var(--atrium-node-text)" }}
                      >
                        {node.title.length > 22 ? `${node.title.slice(0, 21)}…` : node.title}
                      </text>
                      {node.group ? (
                        <text
                          x={box.x + box.width / 2}
                          y={box.y + 42}
                          textAnchor="middle"
                          fontSize={9}
                          style={{ fill: "var(--atrium-text-muted)" }}
                        >
                          {node.group}
                        </text>
                      ) : null}
                      {node.text ? (
                        <text
                          x={box.x + box.width / 2}
                          y={box.y + 54}
                          textAnchor="middle"
                          fontSize={9}
                          style={{ fill: "var(--atrium-text-muted)" }}
                        >
                          {node.text.length > 26 ? `${node.text.slice(0, 25)}…` : node.text}
                        </text>
                      ) : null}
                    </g>
                  );
                })}
              </svg>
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
                    onChange={(event) => setEdgeFrom(event.target.value)}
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
                    onChange={(event) => setEdgeTo(event.target.value)}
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
                  onChange={(event) => setEdgeLabel(event.target.value)}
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
