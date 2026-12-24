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

import type { BriefWorkspaceStep, BriefWorkspaceStepStatus } from "./types";
import {
  linesFromText,
  mutateWorkspace,
  nextWorkspaceId,
  stepStatusLabel,
  stepStatusTone,
  textFromLines,
  type WorkspaceSectionProps,
} from "./workspace";

const STEP_STATUSES: BriefWorkspaceStepStatus[] = [
  "todo",
  "in_progress",
  "done",
  "partial",
  "needs_decision",
];

interface StepRow {
  step: BriefWorkspaceStep;
  depth: number;
}

function flattenSteps(steps: BriefWorkspaceStep[]): StepRow[] {
  const byId = new Map(steps.map((step) => [step.id, step]));
  const children = new Map<string | null, BriefWorkspaceStep[]>();
  for (const step of steps) {
    const parent =
      step.parent_id && byId.has(step.parent_id) && step.parent_id !== step.id
        ? step.parent_id
        : null;
    const list = children.get(parent) ?? [];
    list.push(step);
    children.set(parent, list);
  }
  const rows: StepRow[] = [];
  const visited = new Set<string>();
  const visit = (parent: string | null, depth: number) => {
    if (depth > 16) return;
    for (const step of children.get(parent) ?? []) {
      if (visited.has(step.id)) continue;
      visited.add(step.id);
      rows.push({ step, depth });
      visit(step.id, depth + 1);
    }
  };
  visit(null, 0);
  for (const step of steps) {
    if (visited.has(step.id)) continue;
    visited.add(step.id);
    rows.push({ step, depth: 0 });
    visit(step.id, 1);
  }
  return rows;
}

export function BriefEnvironmentSteps({
  workspace,
  t,
  disabled,
  onChange, selectedNodeId, designAction,
}: WorkspaceSectionProps) {
  const steps = workspace.steps ?? [];
  const rows = flattenSteps(steps);
  const [selectedId, setSelectedId] = React.useState<string | null>(selectedNodeId ?? steps[0]?.id ?? null);
  const selectedStep =
    steps.find((step) => step.id === selectedId) ?? steps[0] ?? null;

  const updateStep = (
    stepId: string,
    mutator: (draft: BriefWorkspaceStep) => void,
  ) => {
    onChange(
      mutateWorkspace(workspace, (draft) => {
        const step = (draft.steps ?? []).find((candidate) => candidate.id === stepId);
        if (step) mutator(step);
      }),
    );
  };

  const addStep = () => {
    const id = nextWorkspaceId(
      "step",
      steps.map((step) => step.id),
    );
    const next: BriefWorkspaceStep = {
      id,
      title: t("brief.env.steps.newTitle"),
      summary: "",
      detail: "",
      status: "todo",
      open_questions: [],
    };
    onChange(
      mutateWorkspace(workspace, (draft) => {
        draft.steps = [...(draft.steps ?? []), next];
      }),
    );
    setSelectedId(id);
  };

  const deleteStep = (stepId: string) => {
    onChange(
      mutateWorkspace(workspace, (draft) => {
        draft.steps = (draft.steps ?? [])
          .filter((step) => step.id !== stepId)
          .map((step) =>
            step.parent_id === stepId ? { ...step, parent_id: undefined } : step,
          );
      }),
    );
    if (selectedId === stepId) {
      const remaining = steps.filter((step) => step.id !== stepId);
      setSelectedId(remaining[0]?.id ?? null);
    }
  };

  return (
    <div className="space-y-3" data-brief-steps="true">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-sm font-semibold text-primary">{t("brief.env.steps.title")}</h2>
        <Button
          size="sm"
          variant="secondary"
          disabled={disabled}
          onClick={addStep}
          data-brief-add-step="true"
        >
          <Plus className="size-3.5" aria-hidden="true" />
          {t("brief.env.steps.add")}
        </Button>
      </div>

      {steps.length === 0 ? (
        <Panel bordered data-brief-steps-empty="true">
          <PanelBody className="p-4 text-xs text-secondary">
            {t("brief.env.steps.empty")}
          </PanelBody>
        </Panel>
      ) : (
        <div className="grid gap-3 lg:grid-cols-[minmax(0,1fr)_360px]">
          <Panel bordered>
            <PanelHeader
              title={t("brief.env.steps.title")}
              actions={<Badge variant="outline">{steps.length}</Badge>}
            />
            <PanelBody className="p-2">
              <ul role="list" className="space-y-1" data-brief-step-tree="true">
                {rows.map(({ step, depth }) => {
                  const isSelected = selectedStep?.id === step.id;
                  return (
                    <li key={step.id}>
                      <button
                        type="button"
                        data-brief-step-id={step.id}
                        data-step-depth={depth}
                        data-step-status={step.status ?? "todo"}
                        data-step-selected={isSelected ? "true" : "false"}
                        aria-pressed={isSelected}
                        onClick={() => setSelectedId(step.id)}
                        style={{ marginLeft: `${Math.min(depth, 8) * 16}px` }}
                        className={cn(
                          "block w-full rounded-sm border px-2 py-1.5 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                          isSelected
                            ? "border-brand bg-selected"
                            : "border-subtle bg-panel-raised hover:bg-hover",
                        )}
                      >
                        <div className="flex flex-wrap items-center gap-1.5">
                          {depth > 0 ? (
                            <span aria-hidden="true" className="text-[10px] text-muted">
                              ↳
                            </span>
                          ) : null}
                          <span className="text-xs font-medium text-primary">
                            {step.title || step.id}
                          </span>
                          <Badge variant={stepStatusTone(step.status)}>
                            {stepStatusLabel(t, step.status)}
                          </Badge>
                          {step.app_key ? (
                            <Badge variant="outline" className="font-mono">
                              {step.app_key}
                            </Badge>
                          ) : null}
                        </div>
                        {step.summary ? (
                          <p className="mt-0.5 text-[11px] leading-snug text-secondary">
                            {step.summary}
                          </p>
                        ) : null}
                        {step.open_questions && step.open_questions.length > 0 ? (
                          <p className="mt-0.5 text-[10px] text-warning">
                            {step.open_questions.length} · {t("brief.env.steps.questions")}
                          </p>
                        ) : null}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </PanelBody>
          </Panel>

          <Panel bordered data-brief-step-detail="true">
            <PanelHeader
              title={t("brief.env.steps.selected")}
              actions={
                selectedStep ? <Badge variant="outline">{selectedStep.id}</Badge> : null
              }
            />
            <PanelBody className="p-3">
              {!selectedStep ? (
                <p className="text-xs text-secondary">{t("brief.env.steps.noSelection")}</p>
              ) : (
                <div className="space-y-2" data-brief-step-editor={selectedStep.id}>
                  {designAction?.(selectedStep.id, "steps")}
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.steps.titleField")}</span>
                    <Input
                      aria-label={t("brief.env.steps.titleField")}
                      value={selectedStep.title}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateStep(selectedStep.id, (draft) => {
                          draft.title = value;
                        });
                      }}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.steps.summary")}</span>
                    <Textarea
                      aria-label={t("brief.env.steps.summary")}
                      rows={2}
                      value={selectedStep.summary ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateStep(selectedStep.id, (draft) => {
                          draft.summary = value;
                        });
                      }}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.steps.detail")}</span>
                    <Textarea
                      aria-label={t("brief.env.steps.detail")}
                      rows={4}
                      value={selectedStep.detail ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateStep(selectedStep.id, (draft) => {
                          draft.detail = value;
                        });
                      }}
                    />
                  </label>
                  <div className="grid grid-cols-2 gap-2">
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.env.steps.status")}</span>
                      <Select
                        aria-label={t("brief.env.steps.status")}
                        value={selectedStep.status ?? "todo"}
                        disabled={disabled}
                        onChange={(event) => {
                          const value = event.target.value as BriefWorkspaceStepStatus;
                          updateStep(selectedStep.id, (draft) => {
                            draft.status = value;
                          });
                        }}
                      >
                        {STEP_STATUSES.map((status) => (
                          <option key={status} value={status}>
                            {stepStatusLabel(t, status)}
                          </option>
                        ))}
                      </Select>
                    </label>
                    <label className="block space-y-1 text-[11px] text-secondary">
                      <span>{t("brief.env.steps.appKey")}</span>
                      <Input
                        aria-label={t("brief.env.steps.appKey")}
                        value={selectedStep.app_key ?? ""}
                        disabled={disabled}
                        onChange={(event) => {
                          const value = event.target.value;
                          updateStep(selectedStep.id, (draft) => {
                            if (value) draft.app_key = value;
                            else delete draft.app_key;
                          });
                        }}
                      />
                    </label>
                  </div>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.steps.parent")}</span>
                    <Select
                      aria-label={t("brief.env.steps.parent")}
                      value={selectedStep.parent_id ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateStep(selectedStep.id, (draft) => {
                          if (value) draft.parent_id = value;
                          else delete draft.parent_id;
                        });
                      }}
                    >
                      <option value="">{t("brief.editor.none")}</option>
                      {steps
                        .filter((candidate) => candidate.id !== selectedStep.id)
                        .map((candidate) => (
                          <option key={candidate.id} value={candidate.id}>
                            {candidate.title || candidate.id}
                          </option>
                        ))}
                    </Select>
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.steps.questions")}</span>
                    <Textarea
                      aria-label={t("brief.env.steps.questions")}
                      rows={3}
                      value={textFromLines(selectedStep.open_questions)}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = linesFromText(event.target.value);
                        updateStep(selectedStep.id, (draft) => {
                          draft.open_questions = value;
                        });
                      }}
                    />
                  </label>
                  {(selectedStep.diagram_ids?.length ?? 0) > 0 ? (
                    <div className="space-y-1">
                      <span className="block text-[11px] text-secondary">
                        {t("brief.env.steps.diagrams")}
                      </span>
                      <div className="flex flex-wrap gap-1">
                        {(selectedStep.diagram_ids ?? []).map((id) => (
                          <Badge key={id} variant="outline" className="font-mono">
                            {id}
                          </Badge>
                        ))}
                      </div>
                    </div>
                  ) : null}
                  {(selectedStep.screen_ids?.length ?? 0) > 0 ? (
                    <div className="space-y-1">
                      <span className="block text-[11px] text-secondary">
                        {t("brief.env.steps.screens")}
                      </span>
                      <div className="flex flex-wrap gap-1">
                        {(selectedStep.screen_ids ?? []).map((id) => (
                          <Badge key={id} variant="outline" className="font-mono">
                            {id}
                          </Badge>
                        ))}
                      </div>
                    </div>
                  ) : null}
                  <Button
                    variant="danger"
                    size="xs"
                    disabled={disabled}
                    onClick={() => deleteStep(selectedStep.id)}
                    data-brief-delete-step={selectedStep.id}
                  >
                    {t("brief.env.steps.delete")}
                  </Button>
                </div>
              )}
            </PanelBody>
          </Panel>
        </div>
      )}
    </div>
  );
}
