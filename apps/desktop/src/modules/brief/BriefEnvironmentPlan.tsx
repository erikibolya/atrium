import * as React from "react";
import { Lock, Plus, Unlock } from "lucide-react";
import {
  Badge,
  Button,
  Input,
  Panel,
  PanelBody,
  PanelHeader,
  Textarea,
  cn,
} from "@atrium/ui";

import type {
  BriefWorkspaceMilestone,
  BriefWorkspacePlanTask,
  BriefWorkspaceWave,
} from "./types";
import {
  linesFromText,
  mutateWorkspace,
  nextWorkspaceId,
  textFromLines,
  workspaceStateLabel,
  workspaceStateTone,
  type WorkspaceSectionProps,
} from "./workspace";

function taskIsDone(task: BriefWorkspacePlanTask): boolean {
  return task.state === "done" || task.state === "closed" || task.state === "completed";
}

function waveIsClosed(wave: BriefWorkspaceWave): boolean {
  return (
    wave.state === "done" ||
    wave.state === "completed" ||
    wave.state === "materialized"
  );
}

export function BriefEnvironmentPlan({
  workspace,
  t,
  disabled,
  onChange,
}: WorkspaceSectionProps) {
  const plan = workspace.plan ?? null;
  const tasks = plan?.tasks ?? [];
  const waves = plan?.waves ?? [];
  const milestones = plan?.milestones ?? [];
  const [selectedTaskId, setSelectedTaskId] = React.useState<string | null>(
    tasks[0]?.id ?? null,
  );
  const [materializeNote, setMaterializeNote] = React.useState<string | null>(null);

  const sortedWaves = React.useMemo(
    () =>
      [...waves].sort(
        (a, b) => (a.sequence ?? Number.MAX_SAFE_INTEGER) - (b.sequence ?? Number.MAX_SAFE_INTEGER),
      ),
    [waves],
  );

  const selectedTask =
    tasks.find((task) => task.id === selectedTaskId) ?? tasks[0] ?? null;
  const doneCount = tasks.filter(taskIsDone).length;
  const progressPercent = tasks.length === 0 ? 0 : Math.round((doneCount / tasks.length) * 100);

  const changePlan = (
    mutator: (draft: NonNullable<typeof workspace.plan>) => void,
  ) => {
    onChange(
      mutateWorkspace(workspace, (draft) => {
        draft.plan = draft.plan ?? {};
        mutator(draft.plan);
      }),
    );
  };

  const updateTask = (
    taskId: string,
    mutator: (draft: BriefWorkspacePlanTask) => void,
  ) => {
    changePlan((draft) => {
      const task = (draft.tasks ?? []).find((candidate) => candidate.id === taskId);
      if (task) mutator(task);
    });
  };

  const addTask = (waveId: string) => {
    const id = nextWorkspaceId(
      "task",
      tasks.map((task) => task.id),
    );
    const task: BriefWorkspacePlanTask = {
      id,
      wave_id: waveId,
      title: t("brief.env.plan.newTask"),
      description: "",
      role_key: "",
      kind: "implementation",
      priority: 0,
      acceptance_criteria: [],
      dependency_ids: [],
      state: "draft",
    };
    changePlan((draft) => {
      draft.tasks = [...(draft.tasks ?? []), task];
    });
    setSelectedTaskId(id);
  };

  const deleteTask = (taskId: string) => {
    changePlan((draft) => {
      draft.tasks = (draft.tasks ?? [])
        .filter((task) => task.id !== taskId)
        .map((task) => ({
          ...task,
          dependency_ids: (task.dependency_ids ?? []).filter((id) => id !== taskId),
        }));
    });
    if (selectedTaskId === taskId) {
      setSelectedTaskId(tasks.find((task) => task.id !== taskId)?.id ?? null);
    }
  };

  const materializeNextWave = () => {
    const candidate = sortedWaves.find((wave) => !waveIsClosed(wave));
    if (!candidate) {
      setMaterializeNote(t("brief.env.plan.allWavesDone"));
      return;
    }
    const title =
      candidate.sequence !== undefined
        ? t("brief.env.plan.wave", { sequence: candidate.sequence })
        : candidate.title || candidate.id;
    setMaterializeNote(
      `${t("brief.env.plan.nextWave", { title })} — ${t("brief.env.plan.materializeNote")}`,
    );
  };

  if (!plan) {
    return (
      <Panel bordered data-brief-plan-empty="true">
        <PanelBody className="p-4 text-xs text-secondary">
          {t("brief.env.plan.empty")}
        </PanelBody>
      </Panel>
    );
  }

  const wavesForMilestone = (milestone: BriefWorkspaceMilestone) => {
    const ids = new Set(milestone.wave_ids ?? []);
    return sortedWaves.filter(
      (wave) => ids.has(wave.id) || wave.milestone_id === milestone.id,
    );
  };
  const assignedWaveIds = new Set<string>();
  for (const milestone of milestones) {
    for (const wave of wavesForMilestone(milestone)) assignedWaveIds.add(wave.id);
  }
  const unassignedWaves = sortedWaves.filter((wave) => !assignedWaveIds.has(wave.id));

  const renderWave = (wave: BriefWorkspaceWave) => {
    const waveTasks = tasks.filter((task) => task.wave_id === wave.id);
    const waveState = wave.state ?? "planned";
    const stateTone = workspaceStateTone(waveState);
    const locked = waveState === "locked" || waveState === "planned" || waveState === "draft";
    return (
      <section
        key={wave.id}
        data-brief-wave-id={wave.id}
        data-wave-state={waveState}
        data-wave-sequence={wave.sequence ?? ""}
        className="rounded-md border border-subtle bg-panel p-2.5"
      >
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-xs font-semibold text-primary">
            {wave.sequence !== undefined
              ? t("brief.env.plan.wave", { sequence: wave.sequence })
              : t("brief.env.plan.waveUnsequenced")}
          </span>
          <span className="text-xs text-secondary">{wave.title}</span>
          <Badge
            variant={stateTone}
            data-wave-state-badge={waveState}
            className="ml-auto gap-1"
          >
            {locked ? (
              <Lock className="size-3" aria-hidden="true" />
            ) : (
              <Unlock className="size-3" aria-hidden="true" />
            )}
            {workspaceStateLabel(t, waveState)}
          </Badge>
        </div>
        <div className="mt-2 space-y-1.5">
          {waveTasks.length === 0 ? (
            <p className="text-[11px] text-muted">{t("brief.env.plan.tasksEmpty")}</p>
          ) : (
            <ul role="list" className="grid gap-1.5 lg:grid-cols-2">
              {waveTasks.map((task) => {
                const taskState = task.state ?? "draft";
                const isSelected = selectedTask?.id === task.id;
                return (
                  <li key={task.id}>
                    <button
                      type="button"
                      data-brief-plan-task={task.id}
                      data-task-state={taskState}
                      data-task-selected={isSelected ? "true" : "false"}
                      data-task-wave={task.wave_id}
                      aria-pressed={isSelected}
                      onClick={() => setSelectedTaskId(task.id)}
                      className={cn(
                        "block w-full rounded-sm border px-2 py-1.5 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring",
                        isSelected
                          ? "border-brand bg-selected"
                          : "border-subtle bg-panel-raised hover:bg-hover",
                      )}
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs font-medium text-primary">
                          {task.title || task.id}
                        </span>
                        <Badge variant={workspaceStateTone(taskState)} data-task-state-badge={taskState}>
                          {workspaceStateLabel(t, taskState)}
                        </Badge>
                      </div>
                      <div className="mt-1 flex flex-wrap items-center gap-1">
                        {task.role_key ? (
                          <Badge variant="outline" className="font-mono">
                            {task.role_key}
                          </Badge>
                        ) : null}
                        {task.kind ? <Badge variant="outline">{task.kind}</Badge> : null}
                        {task.priority !== undefined ? (
                          <Badge variant="neutral">
                            {t("brief.env.plan.priority")} {task.priority}
                          </Badge>
                        ) : null}
                      </div>
                      {task.description ? (
                        <p className="mt-1 text-[11px] leading-snug text-secondary">
                          {task.description}
                        </p>
                      ) : null}
                      {(task.dependency_ids?.length ?? 0) > 0 ? (
                        <p className="mt-1 text-[10px] text-muted">
                          {t("brief.env.plan.dependencies")}:{" "}
                          {(task.dependency_ids ?? []).join(", ")}
                        </p>
                      ) : null}
                      {(task.acceptance_criteria?.length ?? 0) > 0 ? (
                        <ul className="mt-1 space-y-0.5 text-[10px] text-secondary">
                          {(task.acceptance_criteria ?? []).map((criterion, index) => (
                            <li key={index} className="flex gap-1">
                              <span aria-hidden="true" className="text-muted">
                                •
                              </span>
                              <span>{criterion}</span>
                            </li>
                          ))}
                        </ul>
                      ) : null}
                      {task.materialized_task_id ? (
                        <p className="mt-1 font-mono text-[10px] text-success">
                          {t("brief.env.plan.materialized", { id: task.materialized_task_id })}
                        </p>
                      ) : null}
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
          <Button
            size="xs"
            variant="ghost"
            disabled={disabled}
            onClick={() => addTask(wave.id)}
            data-brief-add-task={wave.id}
          >
            <Plus className="size-3" aria-hidden="true" />
            {t("brief.env.plan.addTask")}
          </Button>
        </div>
      </section>
    );
  };

  return (
    <div className="space-y-3" data-brief-plan="true">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div>
          <div className="flex flex-wrap items-center gap-1.5">
            <h2 className="text-sm font-semibold text-primary">{t("brief.env.plan.title")}</h2>
            {plan.status ? (
              <Badge variant={workspaceStateTone(plan.status)} data-plan-status={plan.status}>
                {workspaceStateLabel(t, plan.status)}
              </Badge>
            ) : null}
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-2">
            <span className="text-[11px] text-secondary">
              {t("brief.env.plan.progress")}
            </span>
            <div
              role="progressbar"
              aria-label={t("brief.env.plan.progress")}
              aria-valuemin={0}
              aria-valuemax={tasks.length}
              aria-valuenow={doneCount}
              data-brief-plan-progress={progressPercent}
              className="h-1.5 w-40 overflow-hidden rounded-full bg-panel-raised"
            >
              <div
                className="h-full rounded-full bg-brand"
                style={{ width: `${progressPercent}%` }}
              />
            </div>
            <span className="text-[11px] text-muted" data-plan-progress-label="true">
              {t("brief.env.plan.progressValue", { done: doneCount, total: tasks.length })}
            </span>
          </div>
        </div>
        <div className="flex flex-col items-end gap-1">
          <Button
            size="sm"
            variant="secondary"
            disabled={disabled}
            onClick={materializeNextWave}
            data-brief-approve-wave="true"
          >
            {t("brief.env.plan.approveWave")}
          </Button>
        </div>
      </div>

      {materializeNote ? (
        <p
          role="status"
          data-brief-materialize-note="true"
          className="rounded-sm border border-info-border bg-info-bg px-2.5 py-1.5 text-[11px] text-info"
        >
          {materializeNote}
        </p>
      ) : null}

      <div className="grid gap-3 xl:grid-cols-[minmax(0,1fr)_330px]">
        <div className="space-y-3">
          {milestones.length === 0 && sortedWaves.length === 0 ? (
            <Panel bordered>
              <PanelBody className="p-4 text-xs text-secondary">
                {t("brief.env.plan.milestonesEmpty")}
              </PanelBody>
            </Panel>
          ) : null}

          {milestones.map((milestone) => {
            const milestoneWaves = wavesForMilestone(milestone);
            return (
              <Panel
                key={milestone.id}
                bordered
                data-brief-milestone={milestone.id}
              >
                <PanelHeader
                  title={milestone.title || milestone.id}
                  description={milestone.description}
                  actions={
                    milestone.status ? (
                      <Badge variant={workspaceStateTone(milestone.status)}>
                        {workspaceStateLabel(t, milestone.status)}
                      </Badge>
                    ) : null
                  }
                />
                <PanelBody className="space-y-2 p-2.5">
                  {milestoneWaves.length === 0 ? (
                    <p className="text-[11px] text-muted">{t("brief.env.plan.wavesEmpty")}</p>
                  ) : (
                    milestoneWaves.map(renderWave)
                  )}
                </PanelBody>
              </Panel>
            );
          })}

          {unassignedWaves.length > 0 ? (
            <Panel bordered data-brief-unassigned-waves="true">
              <PanelHeader title={t("brief.env.plan.milestones")} />
              <PanelBody className="space-y-2 p-2.5">
                {unassignedWaves.map(renderWave)}
              </PanelBody>
            </Panel>
          ) : null}
        </div>

        <Panel bordered data-brief-task-editor="true">
          <PanelHeader
            title={t("brief.env.plan.taskDraft")}
            actions={
              selectedTask ? (
                <Badge variant="outline" className="font-mono">
                  {selectedTask.id}
                </Badge>
              ) : null
            }
          />
          <PanelBody className="space-y-2 p-3">
            {!selectedTask ? (
              <p className="text-[11px] text-secondary">
                {t("brief.env.plan.selectTask")}
              </p>
            ) : (
              <div className="space-y-2" data-brief-task-form={selectedTask.id}>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.plan.taskTitle")}</span>
                  <Input
                    aria-label={t("brief.env.plan.taskTitle")}
                    value={selectedTask.title}
                    disabled={disabled}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateTask(selectedTask.id, (draft) => {
                        draft.title = value;
                      });
                    }}
                  />
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.plan.taskState")}</span>
                    <Input
                      aria-label={t("brief.env.plan.taskState")}
                      value={selectedTask.state ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateTask(selectedTask.id, (draft) => {
                          draft.state = value;
                        });
                      }}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.plan.taskRole")}</span>
                    <Input
                      aria-label={t("brief.env.plan.taskRole")}
                      value={selectedTask.role_key ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateTask(selectedTask.id, (draft) => {
                          draft.role_key = value;
                        });
                      }}
                    />
                  </label>
                </div>
                <div className="grid grid-cols-2 gap-2">
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.plan.kind")}</span>
                    <Input
                      aria-label={t("brief.env.plan.kind")}
                      value={selectedTask.kind ?? ""}
                      disabled={disabled}
                      onChange={(event) => {
                        const value = event.target.value;
                        updateTask(selectedTask.id, (draft) => {
                          draft.kind = value;
                        });
                      }}
                    />
                  </label>
                  <label className="block space-y-1 text-[11px] text-secondary">
                    <span>{t("brief.env.plan.priority")}</span>
                    <Input
                      aria-label={t("brief.env.plan.priority")}
                      type="number"
                      value={selectedTask.priority ?? 0}
                      disabled={disabled}
                      onChange={(event) => {
                        const parsed = Number(event.target.value);
                        if (!Number.isFinite(parsed)) return;
                        updateTask(selectedTask.id, (draft) => {
                          draft.priority = parsed;
                        });
                      }}
                    />
                  </label>
                </div>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.plan.taskDescription")}</span>
                  <Textarea
                    aria-label={t("brief.env.plan.taskDescription")}
                    rows={3}
                    value={selectedTask.description ?? ""}
                    disabled={disabled}
                    onChange={(event) => {
                      const value = event.target.value;
                      updateTask(selectedTask.id, (draft) => {
                        draft.description = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.plan.acceptance")}</span>
                  <Textarea
                    aria-label={t("brief.env.plan.acceptance")}
                    rows={3}
                    value={textFromLines(selectedTask.acceptance_criteria)}
                    disabled={disabled}
                    onChange={(event) => {
                      const value = linesFromText(event.target.value);
                      updateTask(selectedTask.id, (draft) => {
                        draft.acceptance_criteria = value;
                      });
                    }}
                  />
                </label>
                <label className="block space-y-1 text-[11px] text-secondary">
                  <span>{t("brief.env.plan.dependencies")}</span>
                  <Input
                    aria-label={t("brief.env.plan.dependencies")}
                    value={(selectedTask.dependency_ids ?? []).join(", ")}
                    disabled={disabled}
                    onChange={(event) => {
                      const value = event.target.value
                        .split(",")
                        .map((id) => id.trim())
                        .filter((id) => id.length > 0);
                      updateTask(selectedTask.id, (draft) => {
                        draft.dependency_ids = value;
                      });
                    }}
                  />
                </label>
                {selectedTask.materialized_task_id ? (
                  <p className="font-mono text-[10px] text-success">
                    {t("brief.env.plan.materialized", {
                      id: selectedTask.materialized_task_id,
                    })}
                  </p>
                ) : null}
                <Button
                  variant="danger"
                  size="xs"
                  disabled={disabled}
                  onClick={() => deleteTask(selectedTask.id)}
                  data-brief-delete-task="true"
                >
                  {t("brief.env.plan.deleteTask")}
                </Button>
              </div>
            )}
          </PanelBody>
        </Panel>
      </div>
    </div>
  );
}
