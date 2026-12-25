import * as React from "react";
import {
  ArrowLeft,
  Ban,
  CheckCircle2,
  ExternalLink,
  ListTree,
  Pencil,
  Play,
  RefreshCw,
  ShieldCheck,
  Square,
  Trash2,
  Unlock,
  XCircle,
} from "lucide-react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Textarea,
  cn,
} from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import type { HubMessageKey, TranslateParams } from "./catalog";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubPermissions } from "./permissions";
import { AcceptancePanel, acceptanceReason } from "./AcceptancePanel";
import { Submission } from "./Submission";
import { PermanentDeleteDialog } from "./PermanentDeleteDialog";
import { RemediationChatPanel } from "./RemediationChatPanel";
import { RunCitations } from "./RunCitations";
import {
  RunEscalationBadge,
  RunEscalationNotice,
  RunEscalationSkipNotice,
} from "./RunEscalationNotice";
import { RunFailureNotice } from "./RunFailureNotice";
import { TaskComments } from "./TaskComments";
import {
  HubApiError,
  type ArtifactView,
  type HubApi,
  type ReviewSummaryView,
  type ReviewVerdict,
  type RunDetailView,
  type RunEventView,
  type RunView,
  type TaskFeedbackView,
  type TaskStatus,
  type TaskView,
  type UpdateTaskInput,
} from "./types";

export interface TaskDetailProps {
  api: HubApi;
  projectId: string;
  taskId: string;
  permissions: HubPermissions;
  currentAccountId?: string;
  onBack: () => void;
  onDeleted?: () => void;
  onOpenModule?: (
    module: "design" | "capture" | "brief" | "ops" | "hub",
    context?: { taskId?: string; projectId?: string },
  ) => void;
}

interface Notice {
  key: HubMessageKey;
  params?: TranslateParams;
}

const taskStatusTone: Record<TaskStatus, "neutral" | "info" | "warning" | "success" | "danger"> = {
  backlog: "neutral",
  ready: "info",
  running: "info",
  review: "warning",
  done: "success",
  blocked: "danger",
  cancelled: "neutral",
};

function formatDuration(startedAt?: string, finishedAt?: string): number | null {
  if (!startedAt || !finishedAt) return null;
  const start = Date.parse(startedAt);
  const end = Date.parse(finishedAt);
  if (Number.isNaN(start) || Number.isNaN(end) || end < start) return null;
  return end - start;
}

function truncateText(value: string, max = 2000): string {
  if (value.length <= max) return value;
  return `${value.slice(0, max)}…`;
}

function attentionNextStepKey(reason: string): HubMessageKey {
  if (acceptanceReason(reason)) return reason === "goal_external_dependency" ? "acceptance.restore" : "acceptance.next";
  switch (reason) {
    case "run_stopped":
      return "task.attentionNextStep.run_stopped";
    case "infrastructure_exhausted":
      return "task.attentionNextStep.infrastructure_exhausted";
    case "merge_conflict":
      return "task.attentionNextStep.merge_conflict";
    case "provider_auth_required":
    case "provider_auth_expired":
    case "provider_auth_revoked":
      return "task.attentionNextStep.provider_auth_required";
    case "configuration_failure":
    case "configuration_failed":
    case "review_configuration_failure":
    case "reviewer_config_failed":
      return "task.attentionNextStep.configuration_failure";
    case "max_attempts":
      return "task.attentionNextStep.max_attempts";
    case "budget_exhausted":
      return "task.attentionNextStep.budget_exhausted";
    default:
      return "task.attentionNextStep.default";
  }
}

export function TaskDetail({
  api,
  projectId,
  taskId,
  permissions,
  currentAccountId,
  onBack,
  onDeleted,
  onOpenModule,
}: TaskDetailProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const taskQuery = useQuery({
    queryKey: queryKeys.task(taskId),
    queryFn: () => api.getTask(taskId),
  });
  const feedbackQuery = useQuery({
    queryKey: queryKeys.taskFeedback(taskId),
    queryFn: () => api.getTaskFeedback(taskId),
  });
  const runsQuery = useQuery({
    queryKey: queryKeys.taskRuns(taskId),
    queryFn: () => api.listTaskRuns(taskId),
  });
  const artifactsQuery = useQuery({
    queryKey: ["hub", "task-artifacts", projectId, taskId] as const,
    queryFn: () => api.listProjectArtifacts(projectId, { task_id: taskId, limit: 100 }),
  });
  const projectTasksQuery = useQuery({
    queryKey: ["hub", "project-tasks", projectId] as const,
    queryFn: () => api.listProjectTasks(projectId),
  });
  const taskArtifacts = artifactsQuery.data?.items ?? [];
  const projectTasks = projectTasksQuery.data ?? [];
  const deploymentsQuery = useQuery({
    queryKey: queryKeys.taskDeployments(taskId),
    queryFn: () => api.getTaskDeployments(taskId),
  });
  const task: TaskView | null = taskQuery.data ?? null;
  const feedback: TaskFeedbackView | null = feedbackQuery.data ?? null;
  const runs: RunView[] = runsQuery.data ?? [];
  const deploymentSummary = deploymentsQuery.data ?? null;
  const loading = taskQuery.isPending || feedbackQuery.isPending || runsQuery.isPending;
  const error = taskQuery.error ?? feedbackQuery.error ?? runsQuery.error ?? null;

  const [pendingAction, setPendingAction] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const [selectedRunId, setSelectedRunId] = React.useState<string | undefined>(undefined);
  const [runEventsByRunId, setRunEventsByRunId] = React.useState<
    Record<string, RunEventView[]>
  >({});
  const runDetailQuery = useQuery({
    queryKey: queryKeys.runEvidence(selectedRunId ?? ""),
    queryFn: () => api.getRunDetail(selectedRunId as string),
    enabled: Boolean(selectedRunId),
  });
  const runEventsQuery = useQuery({
    queryKey: queryKeys.runEvents(selectedRunId ?? ""),
    queryFn: () => api.listRunEvents(selectedRunId as string),
    enabled: Boolean(selectedRunId),
  });
  const runDetail: RunDetailView | null = runDetailQuery.data ?? null;
  const runEvents: RunEventView[] = runEventsQuery.data ?? [];
  const runLoading =
    Boolean(selectedRunId) && (runDetailQuery.isPending || runDetailQuery.isFetching);
  const runError = runDetailQuery.error ?? runEventsQuery.error ?? null;

  const [cancelTarget, setCancelTarget] = React.useState<{
    kind: "task" | "run"; id: string; revision: number;
  } | null>(null);
  const [unblockOpen, setUnblockOpen] = React.useState(false);
  const [unblockReason, setUnblockReason] = React.useState("");
  const [unblockExtra, setUnblockExtra] = React.useState("0");
  const [unblockResetStreak, setUnblockResetStreak] = React.useState(false);
  const [splitOpen, setSplitOpen] = React.useState(false);
  const [splitTitles, setSplitTitles] = React.useState("");
  const [reviewDecision, setReviewDecision] = React.useState<ReviewVerdict | null>(null);
  const [reviewFeedback, setReviewFeedback] = React.useState("");
  const [stopReason, setStopReason] = React.useState("");
  const [editOpen, setEditOpen] = React.useState(false);
  const [editTitle, setEditTitle] = React.useState("");
  const [editDescription, setEditDescription] = React.useState("");
  const [editAcceptance, setEditAcceptance] = React.useState("");
  const [editPriority, setEditPriority] = React.useState("0");
  const [editRoleKey, setEditRoleKey] = React.useState("");
  const [editDependencies, setEditDependencies] = React.useState<string[]>([]);
  const [editError, setEditError] = React.useState<unknown>(null);
  const [retryOpen, setRetryOpen] = React.useState(false);
  const [retryInput, setRetryInput] = React.useState("");
  const [retryError, setRetryError] = React.useState<unknown>(null);
  const [deleteOpen, setDeleteOpen] = React.useState(false);
  const [deleteError, setDeleteError] = React.useState<unknown>(null);
  const [permanentDeleteOpen, setPermanentDeleteOpen] = React.useState(false);
  const [permanentDeleteError, setPermanentDeleteError] = React.useState<unknown>(null);

  React.useEffect(() => {
    setSelectedRunId(undefined);
    setRunEventsByRunId({});
    setCancelTarget(null);
    setStopReason("");
    setNotice(null);
    setActionError(null);
  }, [taskId]);

  React.useEffect(() => {
    const list = runsQuery.data ?? [];
    setSelectedRunId((previous) => {
      if (previous && list.some((run) => run.id === previous)) return previous;
      return list[0]?.id;
    });
  }, [runsQuery.data]);

  React.useEffect(() => {
    const loaded = runEventsQuery.data;
    if (!selectedRunId || !loaded) return;
    setRunEventsByRunId((previous) =>
      previous[selectedRunId] === loaded
        ? previous
        : { ...previous, [selectedRunId]: loaded },
    );
  }, [selectedRunId, runEventsQuery.data]);

  const runAction = async (
    key: string,
    action: () => Promise<void>,
  ): Promise<boolean> => {
    setPendingAction(key);
    setActionError(null);
    try {
      await action();
      return true;
    } catch (caught) {
      setActionError(caught);
      return false;
    } finally {
      setPendingAction(null);
    }
  };

  const setTaskCache = (updated: TaskView) => {
    queryClient.setQueryData(queryKeys.task(taskId), updated);
  };

  const invalidateTaskData = () => {
    void queryClient.invalidateQueries({ queryKey: queryKeys.task(taskId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.taskFeedback(taskId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.taskRuns(taskId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
  };

  const reloadAfterMutation = () => {
    invalidateTaskData();
    if (selectedRunId) {
      void queryClient.invalidateQueries({ queryKey: queryKeys.runEvidence(selectedRunId) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.runEvents(selectedRunId) });
    }
  };

  const retryTaskLoad = () => {
    void taskQuery.refetch();
    void feedbackQuery.refetch();
    void runsQuery.refetch();
  };

  if (loading && !task) {
    return (
      <section data-hub-view="task" aria-label={t("task.section.overview")} className="flex flex-1 flex-col gap-2 bg-canvas p-3">
        <div role="status" className="rounded-md border border-subtle bg-panel p-4 text-sm text-secondary">
          {t("task.loading")}
        </div>
      </section>
    );
  }

  if (error || !task) {
    return (
      <section data-hub-view="task" className="flex flex-1 flex-col gap-2 bg-canvas p-3">
        <Button variant="ghost" size="sm" onClick={onBack} className="self-start motion-reduce:transition-none">
          <ArrowLeft className="size-3.5" aria-hidden="true" />
          {t("task.back")}
        </Button>
        <div
          role="alert"
          data-hub-state={isRevokedError(error) ? "revoked" : isNetworkError(error) ? "offline" : "error"}
          className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
        >
          <span>
            {t("task.error")} {localizedError(i18n, error)}
          </span>
          <Button
            variant="secondary"
            size="xs"
            onClick={retryTaskLoad}
            className="motion-reduce:transition-none"
          >
            <RefreshCw className="size-3" aria-hidden="true" />
            {t("common.retry")}
          </Button>
        </div>
      </section>
    );
  }

  const readOnlyNotice = permissions.readOnlyProject;
  const stopped = task.status === "blocked" && task.needs_attention_reason === "run_stopped";
  const canQueue = !readOnlyNotice && permissions.canQueueTask && (task.status === "backlog" || stopped) &&
    (!task.pending_approver_id || task.pending_approver_id === currentAccountId);
  const canCancel =
    !readOnlyNotice &&
    permissions.canWriteTask &&
    task.status !== "done" &&
    task.status !== "cancelled";
  const goalReason = acceptanceReason(task.needs_attention_reason);
  const canUnblock = !readOnlyNotice && permissions.canWriteTask && task.status === "blocked" && !stopped && !goalReason;
  const canSplit =
    !readOnlyNotice && permissions.canWriteTask && task.status !== "cancelled" && task.status !== "done";
  const canEdit = !readOnlyNotice && permissions.canWriteTask;
  const canDelete = canEdit;
  const canEditRetry = canEdit;
  const canComment = canEdit;
  const canModerateComments = canComment && permissions.canManageProject;
  const decisions = feedback?.decisions.items ?? [];
  const activeRun = runDetail?.run;
  const review = runDetail?.evidence.review;
  const reviewAwaiting = review?.awaiting_human ?? false;
  const normalizedAttentionReason = (task.needs_attention_reason ?? "").trim().toLowerCase();
  const blockedAgentBudget =
    task.status === "blocked" &&
    ["agent_budget", "max_attempts", "attempts_exhausted"].includes(normalizedAttentionReason);
  const suggestedContinueAttempts = blockedAgentBudget ? 2 : 0;
  const latestDecision = decisions[0];
  const latestFeedbackText =
    latestDecision &&
    latestDecision.verdict !== "approve" &&
    (latestDecision.feedback?.trim() || latestDecision.findings[0]?.message?.trim());
  const latestReviewerFeedback = latestFeedbackText
    ? latestFeedbackText.length > 500
      ? `${latestFeedbackText.slice(0, 500)}…`
      : latestFeedbackText
    : undefined;
  const continueAttempts = Number.parseInt(unblockExtra, 10);
  const continueAttemptsCount = Number.isFinite(continueAttempts)
    ? Math.min(25, Math.max(0, continueAttempts))
    : suggestedContinueAttempts;
  const canStopRun =
    !readOnlyNotice &&
    permissions.canStopRun &&
    activeRun &&
    ["starting", "running", "waiting_for_approval"].includes(activeRun.status);
  const working = pendingAction !== null;
  // A refresh while confirming must never redirect a destructive action to a newer run.
  const currentTarget = cancelTarget?.kind === "run" ? activeRun : task;
  const targetChanged = cancelTarget !== null && (cancelTarget.id !== currentTarget?.id ||
    cancelTarget.revision !== currentTarget.revision);
  const cancelConflict = targetChanged || (actionError instanceof HubApiError && actionError.status === 409);
  const cancelAlert = actionError || targetChanged ? (
    <span role="alert" className="block text-xs text-danger">
      {actionError ? localizedError(i18n, actionError) : t("common.error.conflict")}
    </span>
  ) : null;
  const closeCancellation = () => {
    if (working) return;
    setCancelTarget(null);
    setStopReason("");
    setActionError(null);
    if (cancelConflict) reloadAfterMutation();
  };
  const taskDependencies = task.depends_on_task_ids ?? [];
  const dependencyCandidates = projectTasks.filter(
    (candidate) => candidate.id !== task.id,
  );

  const toggleEditDependency = (id: string) => {
    setEditDependencies((previous) =>
      previous.includes(id)
        ? previous.filter((item) => item !== id)
        : [...previous, id],
    );
  };

  const handleQueue = () => {
    void runAction("queue", async () => {
      const result = await api.queueTask(task.id, task.revision);
      setTaskCache(result.task);
      setNotice({ key: "task.action.queueDone" });
      reloadAfterMutation();
    });
  };

  const handleCancel = () => {
    if (!canCancel || cancelTarget?.kind !== "task" || cancelConflict || working) return;
    void runAction("cancel", async () => {
      const result = await api.cancelTask(cancelTarget.id, {
        expected_revision: cancelTarget.revision,
      });
      setTaskCache(result.task);
      setCancelTarget(null);
      setNotice({ key: "task.action.cancelDone" });
      reloadAfterMutation();
    });
  };

  const handleUnblock = () => {
    void runAction("unblock", async () => {
      const parsed = Number.parseInt(unblockExtra, 10);
      const extra = Number.isFinite(parsed) ? Math.min(25, Math.max(0, parsed)) : 0;
      const reason = unblockReason.trim();
      const result = await api.unblockTask(task.id, {
        reset_signature_streak: unblockResetStreak,
        grant_extra_attempts: extra,
        ...(reason ? { reason } : {}),
        expected_revision: task.revision,
      });
      setTaskCache(result.task);
      setUnblockOpen(false);
      setUnblockReason("");
      setUnblockExtra("0");
      setUnblockResetStreak(false);
      setNotice({ key: "task.action.unblockDone" });
      reloadAfterMutation();
    });
  };

  const splitLines = splitTitles
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);

  const handleSplit = () => {
    if (splitLines.length === 0) return;
    void runAction("split", async () => {
      const result = await api.splitTask(task.id, {
        children: splitLines.map((title) => ({ title })),
        expected_revision: task.revision,
      });
      setTaskCache(result.parent);
      setSplitOpen(false);
      setSplitTitles("");
      setNotice({ key: "task.action.splitDone", params: { count: result.children.length } });
      reloadAfterMutation();
    });
  };

  const handleReviewSubmit = () => {
    if (!reviewDecision || !activeRun) return;
    const feedbackText = reviewFeedback.trim();
    if (reviewDecision !== "approve" && !feedbackText) return;
    void runAction("review", async () => {
      const result = await api.submitReview(activeRun.id, {
        decision: reviewDecision,
        ...(feedbackText ? { feedback: feedbackText } : {}),
      });
      setReviewDecision(null);
      setReviewFeedback("");
      setNotice({
        key: "review.done",
        params: {
          runStatus: t(`status.${result.run_status}`),
          taskStatus: t(`status.${result.task_status}`),
        },
      });
      reloadAfterMutation();
    });
  };

  const handleStopRun = () => {
    if (!canStopRun || cancelTarget?.kind !== "run" || cancelConflict || working) return;
    const reason = stopReason.trim();
    void runAction("stop", async () => {
      await api.cancelRun(cancelTarget.id, reason || undefined, cancelTarget.revision);
      setCancelTarget(null);
      setStopReason("");
      setNotice({ key: "review.stopDone" });
      reloadAfterMutation();
    });
  };

  const openEdit = () => {
    setEditError(null);
    setEditTitle(task.title);
    setEditDescription(task.description ?? "");
    setEditAcceptance(task.acceptance_criteria ?? "");
    setEditPriority(String(task.priority));
    setEditRoleKey(task.role_key ?? "");
    setEditDependencies(task.depends_on_task_ids ?? []);
    setEditOpen(true);
  };

  const handleEditTask = () => {
    if (pendingAction || editOpen === false) return;
    if (!editTitle.trim()) {
      setEditError(
        new HubApiError(422, { code: "validation_failed", message: "Title is required." }),
      );
      return;
    }
    const parsedPriority = /^-?\d+$/.test(editPriority.trim())
      ? Number.parseInt(editPriority.trim(), 10)
      : Number.NaN;
    if (!Number.isFinite(parsedPriority)) {
      setEditError(
        new HubApiError(422, { code: "validation_failed", message: "Priority must be an integer." }),
      );
      return;
    }
    void runAction("edit", async () => {
      setEditError(null);
      const payload: UpdateTaskInput = {
        title: editTitle.trim(),
        description: editDescription.trim() ? editDescription : null,
        acceptance_criteria: editAcceptance.trim() ? editAcceptance : null,
        priority: parsedPriority,
        role_key: editRoleKey.trim() ? editRoleKey.trim() : null,
        expected_revision: task.revision,
      };
      const currentDependencies = [...(task.depends_on_task_ids ?? [])].sort();
      const nextDependencies = [...editDependencies].sort();
      const dependenciesChanged =
        currentDependencies.length !== nextDependencies.length ||
        currentDependencies.some((id, index) => id !== nextDependencies[index]);
      if (dependenciesChanged) {
        payload.depends_on_task_ids = [...editDependencies];
      }
      const updated = await api.updateTask(task.id, payload);
      setTaskCache(updated);
      setEditOpen(false);
      setNotice({ key: "task.editDone" });
      void queryClient.invalidateQueries({ queryKey: ["hub", "project-tasks", projectId] });
      invalidateTaskData();
    });
  };

  const openRetry = () => {
    setRetryError(null);
    setRetryInput(feedback?.retry_guidance ?? task.retry_guidance ?? "");
    setRetryOpen(true);
  };

  const handleSaveRetry = () => {
    if (pendingAction) return;
    void runAction("retry", async () => {
      setRetryError(null);
      const trimmed = retryInput.trim();
      const updated = await api.updateRetryGuidance(task.id, {
        retry_guidance: trimmed ? trimmed : null,
        expected_revision: task.revision,
      });
      setTaskCache(updated);
      setRetryOpen(false);
      setNotice({ key: "task.editRetryDone" });
      invalidateTaskData();
    });
  };

  const handleDeleteTask = () => {
    if (pendingAction) return;
    void runAction("delete", async () => {
      await api.deleteTask(task.id);
      setDeleteOpen(false);
      queryClient.removeQueries({ queryKey: queryKeys.task(taskId) });
      queryClient.removeQueries({ queryKey: queryKeys.taskFeedback(taskId) });
      queryClient.removeQueries({ queryKey: queryKeys.taskComments(taskId) });
      queryClient.removeQueries({ queryKey: queryKeys.taskRuns(taskId) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
      if (onDeleted) onDeleted();
      else onBack();
    }).then((ok) => {
      if (!ok) setDeleteOpen(false);
    });
  };

  const handlePermanentDeleteTask = (confirmation: string) => {
    if (pendingAction) return;
    setPendingAction("permanent-delete");
    setPermanentDeleteError(null);
    setActionError(null);
    api
      .permanentlyDeleteTask(task.id, {
        confirmation,
        expected_revision: task.revision,
      })
      .then(() => {
        setPermanentDeleteOpen(false);
        queryClient.removeQueries({ queryKey: queryKeys.task(taskId) });
        queryClient.removeQueries({ queryKey: queryKeys.taskFeedback(taskId) });
        queryClient.removeQueries({ queryKey: queryKeys.taskComments(taskId) });
        queryClient.removeQueries({ queryKey: queryKeys.taskRuns(taskId) });
        void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
        void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
        if (onDeleted) onDeleted();
        else onBack();
      })
      .catch((caught: unknown) => {
        setPermanentDeleteError(caught);
      })
      .finally(() => setPendingAction(null));
  };

  return (
    <section
      data-hub-view="task"
      data-task-id={task.id}
      aria-label={t("task.section.overview")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <Button variant="ghost" size="sm" onClick={onBack} className="motion-reduce:transition-none">
          <ArrowLeft className="size-3.5" aria-hidden="true" />
          {t("task.back")}
        </Button>
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-sm font-semibold text-primary">{task.title}</h2>
          <Submission task={task} account={currentAccountId} />
          <p className="truncate text-xs text-muted">{task.id}</p>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          <Badge variant={taskStatusTone[task.status]} data-task-status={task.status}>
            {t(`status.${task.status}`)}
          </Badge>
          <Badge variant="outline">{t(`kind.${task.kind}`)}</Badge>
          <Badge variant={task.priority >= 5 ? "warning" : "neutral"}>
            {t("board.priorityValue", { priority: task.priority })}
          </Badge>
          {task.needs_attention_reason ? (
            <Badge variant="warning" title={goalReason ? t(goalReason) : stopped ? t("task.runStopped") : task.needs_attention_reason}>
              {t("task.field.needsAttention")}
            </Badge>
          ) : null}
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-3">
        <div className="mx-auto grid max-w-5xl gap-3">
          {notice ? (
            <div
              role="status"
              aria-live="polite"
              data-task-notice={notice.key}
              className="rounded-md border border-success-border bg-success-bg px-3 py-2 text-xs text-success"
            >
              {t(notice.key, notice.params)}
            </div>
          ) : null}
          {actionError && !cancelTarget ? (
            <div
              role="alert"
              data-hub-state={isRevokedError(actionError) ? "revoked" : "error"}
              className="rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
            >
              {t("task.action.error")} {localizedError(i18n, actionError)}
            </div>
          ) : null}
          {readOnlyNotice ? (
            <div className="rounded-md border border-default bg-panel px-3 py-2 text-xs text-secondary">
              {t("task.action.disabledArchived")}
            </div>
          ) : null}

          <PanelSection title={t("task.section.overview")}>
            <dl className="grid gap-2 text-xs sm:grid-cols-2 lg:grid-cols-3">
              <MetaItem label={t("task.field.status")} value={t(`status.${task.status}`)} />
              <MetaItem label={t("task.field.priority")} value={String(task.priority)} />
              <MetaItem label={t("task.field.kind")} value={t(`kind.${task.kind}`)} />
              <MetaItem label={t("task.field.role")} value={task.role_key ?? "—"} />
              <MetaItem label={t("task.field.branch")} value={task.branch_name ?? "—"} />
              <MetaItem label={t("task.field.parent")} value={task.parent_id ?? "—"} />
              <MetaItem
                label={t("task.field.attempts")}
                value={t("task.field.attemptsValue", {
                  used: task.attempts_used,
                  max: task.max_attempts,
                })}
              />
              <MetaItem
                label={t("task.field.infraAttempts")}
                value={`${task.infrastructure_attempts} / ${feedback?.max_infrastructure_attempts ?? "—"}`}
              />
              <MetaItem
                label={t("task.field.streak")}
                value={String(feedback?.same_signature_streak ?? task.same_signature_streak)}
              />
              <MetaItem label={t("task.field.revision")} value={String(task.revision)} />
            </dl>
            {(goalReason || task.role_key === "orchestrator" || task.status === "done") && (
              <AcceptancePanel api={api} projectId={projectId} taskId={taskId} canReview={permissions.canReviewHuman} />
            )}
            {task.needs_attention_reason ? (
              <div className="mt-2 rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-xs text-warning">
                <p data-task-attention-reason="true">
                  <span className="font-semibold">{t("task.field.reason")}:</span>{" "}
                  {goalReason ? t(goalReason) : stopped ? t("task.runStopped") : task.needs_attention_reason}
                </p>
                <p data-task-attention-next-step="true">
                  <span className="font-semibold">{t("task.attentionNextStep")}:</span>{" "}
                  {t(attentionNextStepKey(task.needs_attention_reason))}
                </p>
              </div>
            ) : null}
            <div className="mt-3 flex flex-wrap items-center gap-2" role="toolbar" aria-label={t("common.actions", {})}>
              {canQueue ? (
                <Button
                  variant="primary"
                  size="sm"
                  onClick={handleQueue}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <Play className="size-3.5" aria-hidden="true" />
                  {pendingAction === "queue" ? t("task.action.working") :
                    t(task.pending_approver_id ? "task.action.approveQueue" : "task.action.queue")}
                </Button>
              ) : null}
              {canUnblock ? (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    setUnblockExtra(String(suggestedContinueAttempts));
                    setUnblockReason("");
                    setUnblockResetStreak(false);
                    setUnblockOpen(true);
                  }}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <Unlock className="size-3.5" aria-hidden="true" />
                  {blockedAgentBudget
                    ? t("task.action.continueWithAttempts", {
                        count: suggestedContinueAttempts,
                      })
                    : t("task.action.unblock")}
                </Button>
              ) : null}
              {canSplit ? (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => setSplitOpen(true)}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <ListTree className="size-3.5" aria-hidden="true" />
                  {t("task.action.split")}
                </Button>
              ) : null}
              {canCancel ? (
                <Button
                  variant="danger"
                  size="sm"
                  onClick={() => {
                    setActionError(null);
                    setCancelTarget({ kind: "task", id: task.id, revision: task.revision });
                  }}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <Ban className="size-3.5" aria-hidden="true" />
                  {t("task.action.cancel")}
                </Button>
              ) : null}
              {canEdit ? (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={openEdit}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <Pencil className="size-3.5" aria-hidden="true" />
                  {t("task.edit")}
                </Button>
              ) : null}
              {canDelete ? (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setDeleteError(null);
                    setDeleteOpen(true);
                  }}
                  disabled={working}
                  className="text-danger motion-reduce:transition-none"
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                  {t("task.delete")}
                </Button>
              ) : null}
              {canDelete ? (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setPermanentDeleteError(null);
                    setPermanentDeleteOpen(true);
                  }}
                  disabled={working}
                  className="text-danger motion-reduce:transition-none"
                  data-testid="task-permanent-delete"
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                  {t("task.permanentDelete")}
                </Button>
              ) : null}
              {onOpenModule ? (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => onOpenModule("design", { taskId: task.id, projectId })}
                  className="motion-reduce:transition-none"
                >
                  <ExternalLink className="size-3.5" aria-hidden="true" />
                  {t("task.openDesign")}
                </Button>
              ) : null}
            </div>
          </PanelSection>

          <PanelSection title={t("task.section.dependencies")}>
            {taskDependencies.length === 0 ? (
              <p className="text-xs text-muted">{t("task.noDependencies")}</p>
            ) : (
              <ul className="grid gap-1.5" data-task-dependencies="true">
                {taskDependencies.map((dependencyId) => {
                  const dependency = projectTasks.find(
                    (candidate) => candidate.id === dependencyId,
                  );
                  const done = dependency?.status === "done";
                  return (
                    <li
                      key={dependencyId}
                      data-task-dependency={dependencyId}
                      data-dependency-state={done ? "done" : "pending"}
                      className="flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs"
                    >
                      <span className="min-w-0 break-all text-primary">
                        {dependency?.title ?? t("task.dependency.unknown", { id: dependencyId })}
                      </span>
                      <span className="font-mono text-xs text-muted">{dependencyId}</span>
                      {dependency ? (
                        <Badge variant={taskStatusTone[dependency.status]}>
                          {t(`status.${dependency.status}`)}
                        </Badge>
                      ) : null}
                      <span
                        className={cn(
                          "ml-auto text-xs",
                          done ? "text-success" : "text-warning",
                        )}
                      >
                        {done ? t("task.dependency.done") : t("task.dependency.pending")}
                      </span>
                    </li>
                  );
                })}
              </ul>
            )}
          </PanelSection>

          <div className="grid gap-3 lg:grid-cols-2">
            <PanelSection title={t("task.section.description")}>
              <p className="whitespace-pre-wrap break-words text-xs text-primary">
                {task.description ?? t("task.noDescription")}
              </p>
            </PanelSection>
            <PanelSection title={t("task.section.acceptance")}>
              <p className="whitespace-pre-wrap break-words text-xs text-primary">
                {task.acceptance_criteria ?? t("task.noAcceptance")}
              </p>
            </PanelSection>
          </div>

          <PanelSection title={t("task.section.attachments")}>
            {artifactsQuery.isPending ? (
              <p className="text-xs text-muted">{t("common.loading")}</p>
            ) : taskArtifacts.length === 0 ? (
              <p className="text-xs text-muted">{t("task.noAttachments")}</p>
            ) : (
              <ul className="grid gap-1.5" data-task-attachments="true">
                {taskArtifacts.map((artifact) => (
                  <li
                    key={artifact.id}
                    data-task-attachment={artifact.id}
                    className="flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs"
                  >
                    <span className="min-w-0 break-all text-primary">{artifact.filename}</span>
                    <span className="text-muted">
                      {artifact.mime} · {i18n.formatNumber(artifact.size_bytes)} B
                    </span>
                    {artifact.kind ? <Badge variant="outline">{artifact.kind}</Badge> : null}
                  </li>
                ))}
              </ul>
            )}
          </PanelSection>

          <PanelSection title={t("task.section.retry")}>
            <p className="whitespace-pre-wrap break-words text-xs text-primary">
              {feedback?.retry_guidance ?? task.retry_guidance ?? t("task.noRetry")}
            </p>
            {canEditRetry ? (
              <div className="mt-2">
                <Button
                  variant="secondary"
                  size="xs"
                  onClick={openRetry}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <Pencil className="size-3" aria-hidden="true" />
                  {t("task.editRetry")}
                </Button>
              </div>
            ) : null}
          </PanelSection>

          <PanelSection title={t("task.section.feedback")}>
            {decisions.length === 0 ? (
              <p className="text-xs text-muted">{t("task.noFeedback")}</p>
            ) : (
              <ul className="grid gap-2" data-feedback-list="">
                {decisions.map((decision) => (
                  <li
                    key={decision.id}
                    data-feedback-decision={decision.id}
                    className="rounded-sm border border-subtle bg-panel-raised p-2 text-xs"
                  >
                    <div className="flex flex-wrap items-center gap-1.5">
                      <Badge
                        variant={
                          decision.verdict === "approve"
                            ? "success"
                            : decision.verdict === "reject"
                              ? "danger"
                              : "warning"
                        }
                      >
                        {t(`feedback.verdict.${decision.verdict}`)}
                      </Badge>
                      <Badge variant="outline">{t(`feedback.source.${decision.source}`)}</Badge>
                      <span className="text-muted">{i18n.formatDate(decision.created_at)}</span>
                      {decision.feedback_signature ? (
                        <span className="font-mono text-xs text-muted" title={decision.feedback_signature}>
                          {t("feedback.signature", { signature: decision.feedback_signature.slice(0, 12) })}
                        </span>
                      ) : null}
                    </div>
                    {decision.feedback ? (
                      <p className="mt-1 whitespace-pre-wrap break-words text-primary">{decision.feedback}</p>
                    ) : null}
                    {decision.findings.length > 0 ? (
                      <div className="mt-1">
                        <p className="text-secondary">{t("feedback.findings")}</p>
                        <ul className="list-disc pl-4 text-primary">
                          {decision.findings.map((finding, index) => (
                            <li key={`${decision.id}-${index}`} className="break-words">
                              <span className="font-mono text-xs text-muted">
                                {finding.file}
                                {finding.line ? `:${finding.line}` : ""} ({finding.severity})
                              </span>{" "}
                              {finding.message}
                            </li>
                          ))}
                        </ul>
                      </div>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </PanelSection>

          <RemediationChatPanel
            api={api}
            projectId={projectId}
            taskId={taskId}
            canWrite={canEditRetry}
            onUseGuidance={
              canEditRetry
                ? (text) => {
                    setRetryError(null);
                    setRetryInput(text.slice(0, 1000));
                    setRetryOpen(true);
                  }
                : undefined
            }
          />
          <PanelSection title={t("environments.task.title")}>
            <div data-task-deployments="true" data-task-deployed={deploymentSummary?.deployed ?? false}>
              {deploymentsQuery.isPending ? (
                <p className="text-xs text-secondary">{t("common.loading")}</p>
              ) : deploymentsQuery.error ? (
                <p role="alert" className="text-xs text-danger">
                  {localizedError(i18n, deploymentsQuery.error)}
                </p>
              ) : deploymentSummary ? (
                <div className="grid gap-1.5 text-xs">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge variant={deploymentSummary.deployed ? "success" : "outline"}>
                      {deploymentSummary.deployed
                        ? t("environments.task.deployed")
                        : t("environments.task.notDeployed")}
                    </Badge>
                    {deploymentSummary.checkout_sync_status ? (
                      <span className="text-muted">
                        {deploymentSummary.checkout_sync_status}
                      </span>
                    ) : null}
                  </div>
                  {deploymentSummary.checkout_sync_needs_attention ? (
                    <p
                      role="alert"
                      data-task-checkout-sync-attention="true"
                      className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-warning"
                    >
                      {t("environments.task.needsAttention")}
                      {deploymentSummary.checkout_sync_message
                        ? ` ${deploymentSummary.checkout_sync_message}`
                        : ""}
                    </p>
                  ) : null}
                  {deploymentSummary.deployments.length === 0 ? (
                    <p className="text-muted">{t("environments.task.empty")}</p>
                  ) : (
                    <ul role="list" className="grid gap-1">
                      {deploymentSummary.deployments.map((deployment) => (
                        <li
                          key={deployment.deployment_id}
                          data-task-deployment-environment={deployment.environment_id}
                          data-task-deployment-deployed={deployment.deployed}
                          className="flex flex-wrap items-center gap-2 rounded-sm border border-subtle bg-panel-raised px-2 py-1"
                        >
                          <span className="font-semibold text-primary">
                            {deployment.environment_name}
                          </span>
                          <Badge variant={deployment.deployed ? "success" : "outline"}>
                            {deployment.deployed
                              ? t("environments.task.deployed")
                              : t(`environments.status.${deployment.status}`)}
                          </Badge>
                          <span className="font-mono text-[10px] text-secondary">
                            {deployment.commit_sha.slice(0, 12)}
                          </span>
                          {deployment.version_tag ? (
                            <span className="text-secondary">{deployment.version_tag}</span>
                          ) : null}
                          {deployment.environment_url ? (
                            <a
                              href={deployment.environment_url}
                              target="_blank"
                              rel="noreferrer"
                              className="ml-auto text-brand underline underline-offset-2"
                            >
                              {deployment.environment_url}
                            </a>
                          ) : null}
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              ) : (
                <p className="text-xs text-muted">{t("environments.task.empty")}</p>
              )}
            </div>
          </PanelSection>

          <TaskComments
            api={api}
            taskId={taskId}
            canComment={canComment}
            canModerate={canModerateComments}
            currentAccountId={currentAccountId}
          />

          <PanelSection title={t("task.section.runs")}>
            {runs.length === 0 ? (
              <p className="text-xs text-muted">{t("task.noRuns")}</p>
            ) : (
              <ul className="grid gap-1.5" role="list" aria-label={t("task.section.runs")}>
                {runs.map((run) => (
                  <li key={run.id} data-run-id={run.id}>
                    <button
                      type="button"
                      onClick={() => setSelectedRunId(run.id)}
                      aria-pressed={selectedRunId === run.id}
                      className={cn(
                        "flex w-full flex-wrap items-center gap-2 rounded-sm border px-2 py-1.5 text-left text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none",
                        selectedRunId === run.id
                          ? "border-brand bg-selected"
                          : "border-subtle bg-panel hover:bg-hover",
                      )}
                    >
                      <span className="font-medium text-primary">
                        {t("runs.attempt", { number: run.attempt_number })}
                      </span>
                      <Badge
                        variant={
                          run.status === "succeeded"
                            ? "success"
                            : run.status === "failed"
                              ? "danger"
                              : run.status === "cancelled"
                                ? "neutral"
                                : "info"
                        }
                      >
                        {t(`status.${run.status}`)}
                      </Badge>
                      <RunEscalationBadge
                        escalation={run.escalation}
                        runId={run.id}
                        events={runEventsByRunId[run.id]}
                      />
                      <span className="text-muted">{i18n.formatDate(run.created_at)}</span>
                      <span className="ml-auto font-mono text-xs text-muted">
                        {run.worker_id ?? t("runs.unassigned")}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
            {onOpenModule ? (
              <div className="mt-3 rounded-sm border border-dashed border-default p-2 text-xs text-secondary">
                <p>{t("task.proof.note")}</p>
                <Button
                  variant="secondary"
                  size="xs"
                  className="mt-2 motion-reduce:transition-none"
                  onClick={() => onOpenModule("design", { taskId: task.id, projectId })}
                >
                  {t("task.openDesign")}
                </Button>
              </div>
            ) : null}
          </PanelSection>

          {runError ? (
            <div
              role="alert"
              data-hub-state={isRevokedError(runError) ? "revoked" : "error"}
              className="rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
            >
              {t("runs.error")} {localizedError(i18n, runError)}
            </div>
          ) : null}
          {selectedRunId && runLoading && !runDetail ? (
            <div role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
              {t("runs.loading")}
            </div>
          ) : null}
          {!selectedRunId && runs.length === 0 ? null : !runDetail ? (
            <p className="text-xs text-muted">{t("runs.noRunSelected")}</p>
          ) : (
            <RunEvidencePanel
              api={api}
              detail={runDetail}
              events={runEvents}
              i18n={i18n}
              canReviewHuman={permissions.canReviewHuman && !readOnlyNotice}
              autonomyLinked={Boolean(task.autonomy_session_id)}
              reviewAwaiting={reviewAwaiting}
              currentAccountId={currentAccountId}
              onApprove={() => {
                setActionError(null);
                setReviewDecision("approve");
                setReviewFeedback("");
              }}
              onReject={() => {
                setActionError(null);
                setReviewDecision("reject");
                setReviewFeedback("");
              }}
              onRequestChanges={() => {
                setActionError(null);
                setReviewDecision("request_changes");
                setReviewFeedback("");
              }}
              canStopRun={Boolean(canStopRun)}
              onStopRun={() => {
                if (!activeRun) return;
                setActionError(null);
                setCancelTarget({ kind: "run", id: activeRun.id, revision: activeRun.revision });
              }}
            />
          )}
        </div>
      </div>

      <ConfirmDialog
        open={cancelTarget?.kind === "task"}
        onOpenChange={(open) => { if (!open) closeCancellation(); }}
        title={t("task.action.cancelTitle")}
        description={<>{t("task.action.cancelDesc")}{cancelAlert}</>}
        confirmDisabled={!canCancel || cancelConflict}
        consequences={[
          t("task.action.cancelConsequence1"),
          t("task.action.cancelConsequence2"),
          t("task.action.cancelConsequence3"),
        ]}
        confirmLabel={pendingAction === "cancel" ? t("task.action.working") : t("task.action.cancel")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pendingAction === "cancel"}
        onConfirm={handleCancel}
      />

      <Dialog open={unblockOpen} onOpenChange={setUnblockOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("task.action.unblockTitle")}</DialogTitle>
            <DialogDescription>{t("task.action.unblockDesc")}</DialogDescription>
          </DialogHeader>
          {blockedAgentBudget ? (
            <div
              data-unblock-agent-budget="true"
              className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1.5 text-xs text-warning"
            >
              <p>{t("task.action.continueWithAttemptsHint")}</p>
              {latestReviewerFeedback ? (
                <p className="mt-1 whitespace-pre-wrap break-words" data-unblock-reviewer-feedback="true">
                  {t("task.action.lastReviewerFeedback", {
                    feedback: latestReviewerFeedback,
                  })}
                </p>
              ) : null}
            </div>
          ) : null}
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-unblock-reason">
              {t("task.action.unblockReason")}
              <Textarea
                id="hub-unblock-reason"
                value={unblockReason}
                onChange={(event) => setUnblockReason(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-unblock-extra">
              {t("task.action.unblockExtraAttempts")}
              <Input
                id="hub-unblock-extra"
                type="number"
                min={0}
                max={25}
                value={unblockExtra}
                onChange={(event) => setUnblockExtra(event.target.value)}
              />
            </label>
            <label className="flex items-center gap-1.5 text-xs text-secondary">
              <input
                type="checkbox"
                checked={unblockResetStreak}
                onChange={(event) => setUnblockResetStreak(event.target.checked)}
                className="size-3.5 accent-[var(--atrium-brand)]"
              />
              {t("task.action.unblockResetStreak")}
            </label>
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setUnblockOpen(false)} disabled={working}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleUnblock} disabled={working}>
              {pendingAction === "unblock"
                ? t("task.action.working")
                : blockedAgentBudget
                  ? t("task.action.continueWithAttempts", {
                      count: continueAttemptsCount,
                    })
                  : t("task.action.unblock")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={splitOpen} onOpenChange={setSplitOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("task.action.splitTitle")}</DialogTitle>
            <DialogDescription>{t("task.action.splitDesc")}</DialogDescription>
          </DialogHeader>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-split-titles">
            {t("task.action.splitChildren")}
            <Textarea
              id="hub-split-titles"
              rows={4}
              value={splitTitles}
              onChange={(event) => setSplitTitles(event.target.value)}
              aria-describedby={splitLines.length === 0 ? "hub-split-required" : undefined}
            />
          </label>
          {splitTitles.length > 0 && splitLines.length === 0 ? (
            <p id="hub-split-required" className="text-xs text-danger">
              {t("task.action.splitRequired")}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="secondary" onClick={() => setSplitOpen(false)} disabled={working}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleSplit}
              disabled={working || splitLines.length === 0}
            >
              {pendingAction === "split" ? t("task.action.working") : t("task.action.split")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={reviewDecision !== null}
        onOpenChange={(open) => {
          if (!open) {
            setReviewDecision(null);
            setReviewFeedback("");
          }
        }}
      >
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>
              {reviewDecision === "approve"
                ? t("review.approveTitle")
                : reviewDecision === "reject"
                  ? t("review.rejectTitle")
                  : t("review.requestTitle")}
            </DialogTitle>
            {reviewDecision === "approve" ? (
              <DialogDescription>
                {t("review.approveConsequence1")} {t("review.approveConsequence2")}
              </DialogDescription>
            ) : null}
          </DialogHeader>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-review-feedback">
            {t("review.feedback")}
            <Textarea
              id="hub-review-feedback"
              rows={4}
              value={reviewFeedback}
              onChange={(event) => setReviewFeedback(event.target.value)}
              aria-required={reviewDecision !== "approve"}
            />
          </label>
          {reviewDecision !== "approve" && reviewFeedback.trim().length === 0 ? (
            <p className="text-xs text-muted">{t("review.feedbackRequired")}</p>
          ) : null}
          {actionError ? (
            <p role="alert" className="text-xs text-danger">
              {t("review.actionError")} {localizedError(i18n, actionError)}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => {
                setReviewDecision(null);
                setReviewFeedback("");
              }}
              disabled={working}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={reviewDecision === "approve" ? "primary" : reviewDecision === "reject" ? "danger" : "secondary"}
              onClick={handleReviewSubmit}
              disabled={
                working ||
                (reviewDecision !== "approve" && reviewFeedback.trim().length === 0)
              }
            >
              {pendingAction === "review" ? t("task.action.working") : t("review.submit")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={cancelTarget?.kind === "run"} onOpenChange={(open) => { if (!open) closeCancellation(); }}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("review.stopTitle")}</DialogTitle>
            <DialogDescription>{t("review.stopDesc")}</DialogDescription>
          </DialogHeader>
          <ul className="list-disc pl-4 text-xs text-secondary">
            <li>{t("review.stopConsequence1")}</li>
            <li>{t("review.stopConsequence2")}</li>
          </ul>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-stop-reason">
            {t("review.stopReason")}
            <Textarea
              id="hub-stop-reason"
              value={stopReason}
              onChange={(event) => setStopReason(event.target.value)}
            />
          </label>
          {cancelAlert}
          <DialogFooter>
            <Button variant="secondary" onClick={closeCancellation} disabled={working}>
              {t("common.cancel")}
            </Button>
            <Button variant="danger" onClick={handleStopRun} disabled={working || !canStopRun || cancelConflict}>
              {pendingAction === "stop" ? t("task.action.working") : t("review.stop")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={editOpen} onOpenChange={setEditOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>{t("task.editTitle")}</DialogTitle>
            <DialogDescription>{task.id}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-edit-task-title">
              {t("task.field.title")}
              <Input
                id="hub-edit-task-title"
                value={editTitle}
                onChange={(event) => setEditTitle(event.target.value)}
                required
              />
            </label>
            <label
              className="grid gap-1 text-xs text-secondary"
              htmlFor="hub-edit-task-description"
            >
              {t("task.field.description")}
              <Textarea
                id="hub-edit-task-description"
                value={editDescription}
                onChange={(event) => setEditDescription(event.target.value)}
              />
            </label>
            <label
              className="grid gap-1 text-xs text-secondary"
              htmlFor="hub-edit-task-acceptance"
            >
              {t("task.field.acceptance")}
              <Textarea
                id="hub-edit-task-acceptance"
                value={editAcceptance}
                onChange={(event) => setEditAcceptance(event.target.value)}
              />
            </label>
            <div className="grid gap-2 sm:grid-cols-2">
              <label
                className="grid gap-1 text-xs text-secondary"
                htmlFor="hub-edit-task-priority"
              >
                {t("task.field.priority")}
                <Input
                  id="hub-edit-task-priority"
                  inputMode="numeric"
                  value={editPriority}
                  onChange={(event) => setEditPriority(event.target.value)}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-edit-task-role">
                {t("task.field.role")}
                <Input
                  id="hub-edit-task-role"
                  value={editRoleKey}
                  onChange={(event) => setEditRoleKey(event.target.value)}
                />
              </label>
            </div>
            <fieldset
              className="grid gap-1 rounded-sm border border-subtle p-2"
              data-edit-task-dependencies="true"
            >
              <legend className="px-1 text-xs font-semibold text-secondary">
                {t("task.editDependencies")}
              </legend>
              <p className="text-xs text-muted">{t("task.editDependenciesHint")}</p>
              {dependencyCandidates.length === 0 ? (
                <p className="text-xs text-muted">{t("task.editDependenciesEmpty")}</p>
              ) : (
                <div className="max-h-40 overflow-auto">
                  <div className="grid gap-1">
                    {dependencyCandidates.map((candidate) => (
                      <label
                        key={candidate.id}
                        data-task-dependency-option={candidate.id}
                        className="flex items-center gap-1.5 text-xs text-primary"
                      >
                        <input
                          type="checkbox"
                          checked={editDependencies.includes(candidate.id)}
                          onChange={() => toggleEditDependency(candidate.id)}
                          className="size-3.5 accent-[var(--atrium-brand)]"
                        />
                        <span className="min-w-0 flex-1 break-words">{candidate.title}</span>
                        <Badge variant={taskStatusTone[candidate.status]}>
                          {t(`status.${candidate.status}`)}
                        </Badge>
                      </label>
                    ))}
                  </div>
                </div>
              )}
            </fieldset>
            {editError ?? actionError ? (
              <p role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
                {localizedError(i18n, editError ?? actionError)}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setEditOpen(false)} disabled={working}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleEditTask}
              disabled={working || !editTitle.trim()}
            >
              {pendingAction === "edit" ? t("task.action.working") : t("common.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={retryOpen} onOpenChange={setRetryOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>{t("task.editRetryTitle")}</DialogTitle>
            <DialogDescription>{t("task.editRetryHint")}</DialogDescription>
          </DialogHeader>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-edit-retry-guidance">
            {t("task.field.retryGuidance")}
            <Textarea
              id="hub-edit-retry-guidance"
              rows={4}
              value={retryInput}
              onChange={(event) => setRetryInput(event.target.value)}
            />
          </label>
          {retryError ?? actionError ? (
            <p role="alert" className="text-xs text-danger">
              {localizedError(i18n, retryError ?? actionError)}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="secondary" onClick={() => setRetryOpen(false)} disabled={working}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleSaveRetry} disabled={working}>
              {pendingAction === "retry" ? t("task.action.working") : t("common.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={deleteOpen}
        onOpenChange={setDeleteOpen}
        title={t("task.deleteTitle")}
        description={t("task.deleteDesc")}
        consequences={[
          t("task.deleteConsequence1"),
          t("task.deleteConsequence2"),
          t("task.deleteConsequence3"),
        ]}
        confirmLabel={pendingAction === "delete" ? t("task.action.working") : t("task.delete")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pendingAction === "delete"}
        onConfirm={handleDeleteTask}
      />

      <PermanentDeleteDialog
        open={permanentDeleteOpen}
        onOpenChange={(next) => {
          setPermanentDeleteOpen(next);
          if (!next) setPermanentDeleteError(null);
        }}
        title={t("task.permanentDeleteTitle")}
        description={t("task.permanentDeleteDesc")}
        consequences={[
          t("task.permanentDeleteConsequence1"),
          t("task.permanentDeleteConsequence2"),
          t("task.permanentDeleteConsequence3"),
        ]}
        nameLabel={t("permanentDelete.taskNameLabel")}
        nameHint={t("permanentDelete.hint")}
        mismatchLabel={t("permanentDelete.mismatch")}
        expectedName={task.title}
        confirmLabel={t("task.permanentDelete")}
        workingLabel={t("task.action.working")}
        cancelLabel={t("common.cancel")}
        loading={pendingAction === "permanent-delete"}
        error={
          permanentDeleteError ? (
            <p
              role="alert"
              data-testid="permanent-delete-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              {localizedError(i18n, permanentDeleteError)}
            </p>
          ) : null
        }
        onConfirm={handlePermanentDeleteTask}
      />
    </section>
  );
}

function ArtifactEvidenceItem({
  api,
  artifact,
  i18n,
}: {
  api: HubApi;
  artifact: ArtifactView;
  i18n: ReturnType<typeof useHubI18n>;
}) {
  const { t } = i18n;
  const [pending, setPending] = React.useState(false);
  const [error, setError] = React.useState<unknown>(null);
  const [metadata, setMetadata] = React.useState<Awaited<
    ReturnType<HubApi["getArtifactMetadata"]>
  > | null>(null);
  const [previewState, setPreviewState] = React.useState<string | null>(null);

  const loadDetails = () => {
    if (pending) return;
    setPending(true);
    setError(null);
    Promise.all([api.getArtifactMetadata(artifact.id), api.getArtifactPreviewDescriptor(artifact.id)])
      .then(([meta, descriptor]) => {
        setMetadata(meta);
        setPreviewState(typeof descriptor.state === "string" ? descriptor.state : "unknown");
      })
      .catch((caught: unknown) => setError(caught))
      .finally(() => setPending(false));
  };

  return (
    <li data-artifact-id={artifact.id} className="break-all">
      <span className="text-primary">{artifact.filename}</span>{" "}
      <span className="text-muted">
        {artifact.mime} · {i18n.formatNumber(artifact.size_bytes)} B
      </span>
      {artifact.kind ? (
        <>
          {" "}
          <Badge variant="outline" data-artifact-kind={artifact.kind}>
            {artifact.kind}
          </Badge>
        </>
      ) : null}
      <div className="font-mono text-xs text-muted">{artifact.sha256}</div>
      <div className="mt-1">
        <Button
          variant="ghost"
          size="xs"
          data-artifact-details={artifact.id}
          onClick={loadDetails}
          disabled={pending}
          className="motion-reduce:transition-none"
        >
          {pending ? t("runs.artifactDetailsLoading") : t("runs.artifactDetails")}
        </Button>
      </div>
      {error ? (
        <p role="alert" className="mt-1 text-xs text-danger">
          {t("runs.artifactDetailsError")}
        </p>
      ) : null}
      {metadata ? (
        <div
          data-artifact-metadata={artifact.id}
          className="mt-1 rounded-sm border border-subtle bg-panel px-2 py-1 text-xs text-secondary"
        >
          <p>
            {t("runs.artifactKind")}: {metadata.kind ?? artifact.kind ?? "—"} · rev{" "}
            {metadata.revision}
          </p>
          {metadata.source ? <p>source: {metadata.source}</p> : null}
          {metadata.deleted_at ? (
            <p className="text-danger">{t("runs.artifactDeleted")}</p>
          ) : null}
          {metadata.retention_until ? (
            <p>
              {t("runs.artifactRetention", {
                time: i18n.formatDate(metadata.retention_until),
              })}
            </p>
          ) : null}
          {previewState ? (
            <p>{t("runs.artifactPreview", { state: previewState })}</p>
          ) : null}
        </div>
      ) : null}
    </li>
  );
}

function PanelSection({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  return (
    <section className="rounded-md border border-subtle bg-panel p-3">
      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">{title}</h3>
      {children}
    </section>
  );
}

function MetaItem({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-xs uppercase tracking-wide text-muted">{label}</dt>
      <dd className="break-words text-primary">{value}</dd>
    </div>
  );
}

function RunEvidencePanel({
  api,
  detail,
  events,
  i18n,
  canReviewHuman,
  autonomyLinked,
  reviewAwaiting,
  currentAccountId,
  onApprove,
  onReject,
  onRequestChanges,
  canStopRun,
  onStopRun,
}: {
  api: HubApi;
  detail: RunDetailView;
  events: RunEventView[];
  i18n: ReturnType<typeof useHubI18n>;
  canReviewHuman: boolean;
  autonomyLinked: boolean;
  reviewAwaiting: boolean;
  currentAccountId?: string;
  onApprove: () => void;
  onReject: () => void;
  onRequestChanges: () => void;
  canStopRun: boolean;
  onStopRun: () => void;
}) {
  const { t } = i18n;
  const { run, evidence } = detail;
  const usage = evidence.usage ?? run.usage;
  const durationMs = formatDuration(run.started_at, run.finished_at);
  const review = evidence.review;

  return (
    <>
      <PanelSection title={t("task.section.evidence")}>
        <div className="grid gap-2 text-xs sm:grid-cols-2">
          <MetaItem label={t("task.field.status")} value={t(`status.${run.status}`)} />
          <MetaItem label={t("runs.worker")} value={run.worker_id ?? t("runs.unassigned")} />
          <MetaItem label={t("runs.started")} value={i18n.formatDate(run.started_at ?? run.created_at)} />
          <MetaItem label={t("runs.finished")} value={i18n.formatDate(run.finished_at)} />
          {durationMs !== null ? (
            <MetaItem label={t("runs.duration", { ms: durationMs })} value={`${i18n.formatNumber(durationMs)} ms`} />
          ) : null}
          <MetaItem label={t("task.field.branch")} value={evidence.branch_name ?? run.branch_name ?? "—"} />
        </div>

        <RunFailureNotice
          failure={evidence.failure}
          events={events}
          className="mt-2 text-xs"
        />
        {run.escalation ? (
          <div className="mt-2">
            <RunEscalationNotice
              escalation={run.escalation}
              runId={run.id}
              events={events}
              usage={usage}
            />
          </div>
        ) : (
          <div className="mt-2">
            <RunEscalationSkipNotice runId={run.id} events={events} />
          </div>
        )}

        {evidence.summary ? (
          <div className="mt-2" data-run-summary="agent">
            <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.summary")}</h4>
            <p className="whitespace-pre-wrap text-xs text-primary">{evidence.summary}</p>
          </div>
        ) : null}
        {evidence.reviewer_summary ? (
          <div className="mt-2" data-run-summary="reviewer">
            <h4 className="mb-1 text-xs font-semibold text-secondary">
              {t("runs.reviewerSummary")}
            </h4>
            <p className="whitespace-pre-wrap text-xs text-primary">
              {evidence.reviewer_summary}
            </p>
          </div>
        ) : null}
        {evidence.prompt ? (
          <div className="mt-3 grid gap-2" data-run-prompt-evidence="true">
            <h4 className="text-xs font-semibold text-secondary">
              {t("runs.promptEvidence")}
            </h4>
            {evidence.prompt.agent_prompt_excerpt ? (
              <div data-run-prompt="agent">
                <h5 className="text-xs uppercase tracking-wide text-muted">
                  {t("runs.agentPrompt")}
                </h5>
                <pre className="max-h-40 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-xs text-primary">
                  {evidence.prompt.agent_prompt_excerpt}
                </pre>
              </div>
            ) : null}
            {evidence.prompt.reviewer_prompt_excerpt ? (
              <div data-run-prompt="reviewer">
                <h5 className="text-xs uppercase tracking-wide text-muted">
                  {t("runs.reviewerPrompt")}
                </h5>
                <pre className="max-h-40 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-xs text-primary">
                  {evidence.prompt.reviewer_prompt_excerpt}
                </pre>
              </div>
            ) : null}
            <RunCitations prompt={evidence.prompt} />
          </div>
        ) : null}
        {evidence.diff_stat || evidence.changed_files.length > 0 ? (
          <div className="mt-3 grid gap-2">
            {evidence.diff_stat ? (
              <div>
                <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.diffStat")}</h4>
                <pre className="max-h-40 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-xs text-primary">
                  {evidence.diff_stat}
                </pre>
              </div>
            ) : null}
            {evidence.changed_files.length > 0 ? (
              <div>
                <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.changedFiles")}</h4>
                <ul className="list-disc pl-4 font-mono text-xs text-primary">
                  {evidence.changed_files.map((file) => (
                    <li key={file} className="break-all">
                      {file}
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
        ) : null}

        {evidence.verify ? (
          <div className="mt-3" data-verify-result={evidence.verify.passed ? "passed" : "failed"}>
            <div className="mb-1 flex flex-wrap items-center gap-1.5">
              <h4 className="text-xs font-semibold text-secondary">{t("runs.verify")}</h4>
              <Badge variant={evidence.verify.passed ? "success" : "danger"}>
                {evidence.verify.passed ? t("runs.verifyPassed") : t("runs.verifyFailed")}
              </Badge>
              {evidence.verify.exit_code !== undefined ? (
                <Badge variant="outline">
                  {t("runs.exitCode", { code: evidence.verify.exit_code })}
                </Badge>
              ) : null}
            </div>
            {evidence.verify.command ? (
              <p className="font-mono text-xs text-secondary">{evidence.verify.command}</p>
            ) : null}
            <h5 className="mt-1 text-xs uppercase tracking-wide text-muted">{t("runs.verifyOutput")}</h5>
            <pre className="max-h-48 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-xs text-primary">
              {evidence.verify.output ?? "—"}
            </pre>
          </div>
        ) : null}

        <div className="mt-3 grid gap-2 sm:grid-cols-2">
          <div className="rounded-sm border border-subtle bg-panel-raised p-2">
            <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.agentStats")}</h4>
            <dl className="grid grid-cols-2 gap-1 text-xs">
              <dt className="text-muted">{t("runs.tokensIn")}</dt>
              <dd className="text-right text-primary">
                {i18n.formatNumber(usage?.input_tokens ?? 0)}
              </dd>
              <dt className="text-muted">{t("runs.tokensOut")}</dt>
              <dd className="text-right text-primary">
                {i18n.formatNumber(usage?.output_tokens ?? 0)}
              </dd>
              <dt className="text-muted">{t("runs.cost")}</dt>
              <dd className="text-right text-primary">{i18n.formatCost(usage?.cost_micros ?? 0)}</dd>
              <dt className="text-muted">{t("runs.eventsCount", { count: events.length })}</dt>
              <dd className="text-right text-primary">
                {t("task.field.attemptsValue", {
                  used: run.attempt_number,
                  max: "—",
                })}
              </dd>
            </dl>
          </div>
          <div className="rounded-sm border border-subtle bg-panel-raised p-2">
            <h4 className="mb-1 text-xs font-semibold text-secondary">{t("task.section.artifacts")}</h4>
            {evidence.artifacts.length === 0 ? (
              <p className="text-xs text-muted">{t("task.noArtifacts")}</p>
            ) : (
              <ul className="grid gap-1 text-xs">
                {evidence.artifacts.map((artifact) => (
                  <ArtifactEvidenceItem
                    key={artifact.id}
                    api={api}
                    artifact={artifact}
                    i18n={i18n}
                  />
                ))}
              </ul>
            )}
          </div>
        </div>

        {canStopRun ? (
          <div className="mt-3">
            <Button variant="danger" size="sm" onClick={onStopRun} className="motion-reduce:transition-none">
              <Square className="size-3" aria-hidden="true" />
              {t("review.stop")}
            </Button>
          </div>
        ) : null}
      </PanelSection>

      <PanelSection title={t("task.section.review")}>
        {review ? (
          <ReviewSummary
            review={review}
            i18n={i18n}
            currentAccountId={currentAccountId}
          />
        ) : (
          <p className="text-xs text-muted">{t("review.notAwaiting")}</p>
        )}
        {autonomyLinked ? (
          <p
            data-review-autonomy-only="true"
            className="mt-2 rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary"
          >
            {t("review.autonomyOnly")}
          </p>
        ) : null}
        {!canReviewHuman && review && !autonomyLinked ? (
          <p className="mt-2 rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary">
            {t("review.humanOnly")}
          </p>
        ) : null}
        {canReviewHuman && !autonomyLinked && run.status !== "cancelled" ? (
          <div className="mt-3">
            <div className="mb-2 flex flex-wrap items-center gap-1.5">
              <Badge variant={reviewAwaiting ? "warning" : "neutral"}>
                {reviewAwaiting ? t("review.awaiting") : t("review.notAwaiting")}
              </Badge>
            </div>
            <div className="flex flex-wrap gap-2" role="toolbar" aria-label={t("task.section.review")}>
              <Button
                variant="primary"
                size="sm"
                onClick={onApprove}
                disabled={!reviewAwaiting}
                className="motion-reduce:transition-none"
              >
                <CheckCircle2 className="size-3.5" aria-hidden="true" />
                {t("review.approve")}
              </Button>
              <Button
                variant="danger"
                size="sm"
                onClick={onReject}
                disabled={!reviewAwaiting}
                className="motion-reduce:transition-none"
              >
                <XCircle className="size-3.5" aria-hidden="true" />
                {t("review.reject")}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={onRequestChanges}
                disabled={!reviewAwaiting}
                className="motion-reduce:transition-none"
              >
                <ShieldCheck className="size-3.5" aria-hidden="true" />
                {t("review.requestChanges")}
              </Button>
            </div>
          </div>
        ) : null}
      </PanelSection>

      <PanelSection title={t("task.section.events")}>
        {events.length === 0 ? (
          <p className="text-xs text-muted">{t("task.noEvents")}</p>
        ) : (
          <ol className="grid gap-1 text-xs" data-run-events="">
            {events.slice(-50).map((event) => (
              <li
                key={event.id}
                className="rounded-sm border border-subtle bg-panel-raised px-2 py-1"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="font-mono text-xs text-muted">#{event.seq}</span>
                  <span className="font-medium text-primary">{event.type}</span>
                  <span className="text-muted">{i18n.formatDate(event.occurred_at)}</span>
                  <span className="ml-auto text-muted">
                    {event.actor.kind}: {event.actor.id}
                  </span>
                </div>
                <pre className="mt-1 max-h-32 overflow-auto whitespace-pre-wrap break-all font-mono text-xs text-secondary">
                  {truncateText(JSON.stringify(event.payload))}
                </pre>
              </li>
            ))}
          </ol>
        )}
      </PanelSection>
    </>
  );
}

function ReviewSummary({
  review,
  i18n,
  currentAccountId,
}: {
  review: ReviewSummaryView;
  i18n: ReturnType<typeof useHubI18n>;
  currentAccountId?: string;
}) {
  const { t } = i18n;
  return (
    <div className="grid gap-2 text-xs" data-review-summary="">
      <div className="flex flex-wrap items-center gap-1.5">
        <Badge variant={review.awaiting_human ? "warning" : "neutral"}>
          {review.awaiting_human ? t("review.awaiting") : t("review.notAwaiting")}
        </Badge>
        <span className="text-secondary">{t("review.compareSummary")}</span>
      </div>
      {review.reviewer_verdict ? (
        <div className="rounded-sm border border-subtle bg-panel-raised p-2">
          <p className="text-xs uppercase tracking-wide text-muted">{t("review.agentVerdict")}</p>
          <p className="text-primary">
            {t("review.reviewerVerdict")}:{" "}
            <span className="font-semibold">{String(review.reviewer_verdict)}</span>
          </p>
          {review.reviewer_feedback ? (
            <p className="mt-1 whitespace-pre-wrap break-words text-secondary">
              {t("review.reviewerFeedback")}: {review.reviewer_feedback}
            </p>
          ) : null}
          {review.reviewer_findings.length > 0 ? (
            <ul className="mt-1 list-disc pl-4 text-secondary">
              {review.reviewer_findings.map((finding, index) => (
                <li key={index} className="break-words">
                  <span className="font-mono text-xs text-muted">
                    {finding.file}
                    {finding.line ? `:${finding.line}` : ""} ({finding.severity})
                  </span>{" "}
                  {finding.message}
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}
      {review.latest_decision ? (
        <div className="rounded-sm border border-subtle bg-panel-raised p-2" data-latest-decision={review.latest_decision.verdict}>
          <p className="text-xs uppercase tracking-wide text-muted">{t("review.latestDecision")}</p>
          <div className="flex flex-wrap items-center gap-1.5">
            <Badge
              variant={
                review.latest_decision.verdict === "approve"
                  ? "success"
                  : review.latest_decision.verdict === "reject"
                    ? "danger"
                    : "warning"
              }
            >
              {t(`feedback.verdict.${review.latest_decision.verdict}`)}
            </Badge>
            <Badge variant="outline">
              {t(`feedback.source.${review.latest_decision.source}`)}
            </Badge>
            {currentAccountId && review.latest_decision.actor_account_id === currentAccountId ? (
              <span className="text-muted">{currentAccountId}</span>
            ) : null}
            <span className="text-muted">{i18n.formatDate(review.latest_decision.created_at)}</span>
          </div>
          {review.latest_decision.feedback ? (
            <p className="mt-1 whitespace-pre-wrap break-words text-primary">
              {review.latest_decision.feedback}
            </p>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
