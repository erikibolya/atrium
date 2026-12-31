import * as React from "react";
import {
  ArrowLeft,
  Ban,
  CheckCircle2,
  Ellipsis,
  ExternalLink,
  Images,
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
import type { AtriumApiClient } from "../../lib/api/client";
import { TaskProof } from "../proof/TaskProof";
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
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  Input,
  Textarea,
  VisualDecisionBar,
  cn,
} from "@atrium/ui";
import {
  forgetTask, observedTaskRevision, queryKeys, reconcileTaskSnapshot, taskRemoved, taskSnapshotPending,
} from "../../lib/events/reconcile";
import type { HubMessageKey, TranslateParams } from "./catalog";
import { checkPermanentDeletion, checkTaskDeletion } from "./deletion";
import { blocksResubmission, isNetworkError, isRevokedError, localizedError, requireResponseMatch } from "./errors";
import { useHubI18n } from "./i18n";
import { PushProgress } from "./PushProgress";
import { safeExternalLink } from "./deployments";
import type { HubPermissions } from "./permissions";
import { AcceptancePanel, acceptanceReason } from "./AcceptancePanel";
import { attentionLabel } from "./attention";
import { localizedRoleName } from "./model-display";
import { TaskRecoveryDialog, recoveryOptions, type RecoveryTarget } from "./TaskRecovery";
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
import { checkRunList, useRunEvidence } from "./useRunEvidence";
import { checkProjectTasks, useTaskDeployments } from "./taskData";
import { TaskComments } from "./TaskComments";
import { useVisualDecisions } from "./useVisualDecisions";
import {
  HubApiError,
  type ArtifactView,
  type HubApi,
  type ReviewSummaryView,
  type ReviewVerdict,
  type RunDetailView,
  type RunEventView,
  type RunView,
  type SplitTaskRequest,
  type TaskFeedbackView,
  type TaskStatus,
  type TaskView,
  type UnblockRequest,
  type UpdateTaskInput,
} from "./types";

export interface TaskDetailProps {
  api: HubApi;
  proofClient?: AtriumApiClient;
  projectId: string;
  taskId: string;
  permissions: HubPermissions;
  currentAccountId?: string;
  onBack: () => void;
  onSelectTask?: (taskId: string) => void;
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

type TaskDialog = {
  kind: "edit" | "retry" | "delete" | "permanent-delete";
  id: string;
  title: string;
  revision: number;
};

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
    case "scope_budget_escalation":
    case "multiple_blockers":
    case "distinct_signature_limit":
      return "task.attentionNextStep.scope";
    case "external_dependency":
      return "task.attentionNextStep.external";
    case "same_signature":
    case "repeated_failure_signature":
      return "task.attentionNextStep.repeated";
    case "infrastructure_exhausted":
      return "task.attentionNextStep.infrastructure_exhausted";
    case "merge_conflict":
      return "task.attentionNextStep.merge_conflict";
    case "merge_not_allowed":
      return "task.attentionNextStep.merge_not_allowed";
    case "merge_reconciliation_required":
      return "task.attentionNextStep.merge_reconciliation_required";
    case "provider_auth_required":
    case "provider_auth_expired":
    case "provider_auth_revoked":
      return "task.attentionNextStep.provider_auth_required";
    case "configuration_failure":
    case "configuration_failed":
    case "review_configuration_failure":
    case "reviewer_config_failed":
      return "task.attentionNextStep.configuration_failure";
    case "agent_budget":
    case "attempts_exhausted":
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
  proofClient,
  projectId,
  taskId,
  permissions,
  currentAccountId,
  onBack,
  onSelectTask,
  onDeleted,
  onOpenModule,
}: TaskDetailProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const taskQuery = useQuery({
    queryKey: queryKeys.task(taskId),
    meta: { projectId },
    queryFn: async () => {
      const row = await api.getTask(taskId);
      requireResponseMatch(row?.id === taskId && row.project_id === projectId &&
        Number.isSafeInteger(row.revision) && row.revision > 0 && !taskRemoved(queryClient, projectId, taskId));
      // Reconciliation can preserve a previously verified row while a draft is
      // open. On the first read or after denial, an older row is unusable.
      if (queryClient.getQueryState(queryKeys.task(taskId))?.status !== "success") {
        requireResponseMatch(row.revision >= observedTaskRevision(queryClient, projectId, taskId));
      }
      return row;
    },
    retry: false,
    structuralSharing: reconcileTaskSnapshot,
  });
  const feedbackQuery = useQuery({
    queryKey: queryKeys.taskFeedback(taskId),
    meta: { projectId },
    queryFn: async () => {
      const row = await api.getTaskFeedback(taskId);
      requireResponseMatch(row?.task_id === taskId && row.project_id === projectId &&
        row.decisions.items.every(decision => decision.task_id === taskId));
      return row;
    },
    retry: false,
  });
  const runsQuery = useQuery({
    queryKey: queryKeys.taskRuns(taskId),
    meta: { projectId },
    queryFn: async () => checkRunList(await api.listTaskRuns(taskId), projectId, taskId),
    retry: false,
  });
  const artifactsQuery = useQuery({
    queryKey: queryKeys.taskArtifacts(projectId, taskId),
    queryFn: async () => {
      const page = await api.listProjectArtifacts(projectId, { task_id: taskId, limit: 100 });
      requireResponseMatch(page.items.every(item => item.task_id === taskId && item.project_id === projectId));
      return page;
    },
    retry: false,
  });
  const projectTasksQuery = useQuery({
    queryKey: queryKeys.projectTasks(projectId),
    queryFn: async () => checkProjectTasks(await api.listProjectTasks(projectId), projectId, queryClient, taskId),
    retry: false,
  });
  const taskArtifacts = artifactsQuery.isSuccess ? artifactsQuery.data.items : [];
  const projectTasks = projectTasksQuery.isSuccess ? projectTasksQuery.data : [];
  const deploymentsQuery = useTaskDeployments(api, projectId, taskId, permissions.canReadEnvironments);
  const task = taskQuery.data?.id === taskId && taskQuery.data.project_id === projectId ? taskQuery.data : null;
  const feedback: TaskFeedbackView | null = feedbackQuery.data?.task_id === taskId &&
    feedbackQuery.data.project_id === projectId ? feedbackQuery.data : null;
  const runs = (runsQuery.data ?? []).filter(run => run.task_id === taskId && run.project_id === projectId);
  const visual = useVisualDecisions(api, proofClient, permissions, currentAccountId, projectId, taskId, task, runs);
  const deploymentSummary = deploymentsQuery.isSuccess ? deploymentsQuery.data : null;
  const loading = taskQuery.isPending || feedbackQuery.isPending || runsQuery.isPending;
  const error = taskQuery.error ?? feedbackQuery.error ?? runsQuery.error ?? null;

  const [pendingAction, setPendingAction] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<Notice | null>(null);
  const [proofOpen, setProofOpen] = React.useState(false);
  const proofId = React.useId();
  const [selectedRunId, setSelectedRunId] = React.useState<string | undefined>(undefined);
  const selectedRun = runs.find(run => run.id === selectedRunId);
  const { runDetail, runEvents, runLoading, runError, eventsFor, refreshRun } = useRunEvidence(api, selectedRun);

  const [cancelTarget, setCancelTarget] = React.useState<{
    kind: "task" | "run"; id: string; revision: number;
  } | null>(null);
  const [recovery, setRecovery] = React.useState<RecoveryTarget | null>(null);
  const [reviewTarget, setReviewTarget] = React.useState<{
    decision: ReviewVerdict; taskId: string; taskRevision: number; runId: string; runRevision: number;
  } | null>(null);
  const reviewDecision = reviewTarget?.decision;
  const [reviewFeedback, setReviewFeedback] = React.useState("");
  const [stopReason, setStopReason] = React.useState("");
  const [taskDialog, setTaskDialog] = React.useState<TaskDialog | null>(null);
  const [editTitle, setEditTitle] = React.useState("");
  const [editDescription, setEditDescription] = React.useState("");
  const [editAcceptance, setEditAcceptance] = React.useState("");
  const [editPriority, setEditPriority] = React.useState("0");
  const [editRoleKey, setEditRoleKey] = React.useState("");
  const [editDependencies, setEditDependencies] = React.useState<string[]>([]);
  const [retryInput, setRetryInput] = React.useState("");

  React.useEffect(() => {
    setSelectedRunId(undefined);
    setCancelTarget(null);
    setReviewTarget(null);
    setReviewFeedback("");
    setTaskDialog(null);
    setRecovery(null);
    setStopReason("");
    setNotice(null);
    setActionError(null);
  }, [taskId, projectId, currentAccountId]);

  React.useEffect(() => {
    if (!task) setTaskDialog(null);
  }, [task]);

  React.useEffect(() => {
    const list = runsQuery.data?.filter(run => run.project_id === projectId && run.task_id === taskId) ?? [];
    setSelectedRunId((previous) => {
      if (previous && list.some((run) => run.id === previous)) return previous;
      return list[0]?.id;
    });
  }, [runsQuery.data, projectId, taskId]);

  const runAction = async (
    key: string,
    action: () => Promise<void>,
  ): Promise<void> => {
    setPendingAction(key);
    setActionError(null);
    try {
      await action();
    } catch (caught) {
      setActionError(caught);
    } finally {
      setPendingAction(null);
    }
  };

  const observedTask = queryClient.getQueryCache().find({ queryKey: queryKeys.task(taskId), exact: true });
  const isCurrentTask = () => observedTask?.state.status === "success" &&
    queryClient.getQueryCache().find({ queryKey: queryKeys.task(taskId), exact: true }) === observedTask;
  const setTaskCache = (updated: TaskView) => {
    requireResponseMatch(updated?.id === taskId && updated.project_id === projectId &&
      Number.isSafeInteger(updated.revision) && updated.revision >= (task?.revision ?? 1));
    // A reply may arrive after removal or logout, even after another
    // account has loaded the same task into a fresh observer.
    if (!isCurrentTask()) return;
    queryClient.setQueryData<TaskView>(queryKeys.task(taskId), current =>
      current?.id === taskId && current.project_id === projectId &&
      current.revision <= updated.revision ? updated : undefined);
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
  const pendingSnapshot = taskSnapshotPending(task) || Boolean(feedback && feedback.task_revision > task.revision);
  const stopped = task.status === "blocked" && task.needs_attention_reason === "run_stopped";
  const mergeHeld = Boolean(runDetail?.run.merge_evidence_held_at || runs.some(run => run.merge_evidence_held_at));
  const runUnconfirmed = mergeHeld || Boolean(runError) || runsQuery.isPending ||
    (runs.length > 0 && !runDetail);
  const canQueue = !readOnlyNotice && !pendingSnapshot && permissions.canQueueTask && (task.status === "backlog" || stopped) &&
    (!task.pending_approver_id || task.pending_approver_id === currentAccountId);
  const canCancel =
    !runUnconfirmed &&
    !readOnlyNotice &&
    permissions.canWriteTask &&
    task.status !== "done" &&
    task.status !== "cancelled";
  const goalReason = acceptanceReason(task.needs_attention_reason);
  const related = projectTasks.filter(other => other.project_id === task.project_id && other.id !== task.id);
  const children = related.filter(other => other.parent_id === task.id);
  const parent = related.find(other => other.id === task.parent_id);
  const options = recoveryOptions(task, feedback, children.length);
  // A lost merge at the retry limit retains the infrastructure budget code.
  // The server identifies that case from the last run in current feedback.
  const attentionReason = task.needs_attention_reason === "infrastructure_exhausted" &&
    options.guidance === "evidence" ? "merge_reconciliation_required" : task.needs_attention_reason;
  const reasonLabel = attentionLabel(t, attentionReason) ?? attentionReason;
  const canUnblock = !readOnlyNotice && task.status === "blocked" && !stopped && !goalReason &&
    (permissions.canReviewHuman || (permissions.canUnblockTask && !options.guidance));
  const canSplit =
    projectTasksQuery.isSuccess && !runUnconfirmed && !readOnlyNotice && permissions.canWriteTask && task.kind !== "design_study" &&
    ["backlog", "ready", "review", "blocked"].includes(task.status);
  const canEdit = !readOnlyNotice && permissions.canWriteTask;
  const canDelete = !runUnconfirmed && canEdit && permissions.canDeleteTask;
  const canEditRetry = canEdit;
  const retryGuidance = feedback?.task_revision === task.revision
    ? feedback.retry_guidance ?? task.retry_guidance : task.retry_guidance;
  const canComment = canEdit;
  const canModerateComments = canComment && permissions.canManageProject;
  const decisions = feedback?.decisions.items ?? [];
  const activeRun = runDetail?.run;
  const review = runDetail?.evidence.review;
  const reviewAwaiting = Boolean(!runUnconfirmed && review?.awaiting_human && task.status === "review" &&
    activeRun?.status === "waiting_for_approval" && activeRun.task_id === task.id &&
    activeRun.project_id === projectId && activeRun.id === selectedRunId && !runError &&
    runs.some(run => run.id === activeRun.id && run.revision <= activeRun.revision));
  const canReview = permissions.canReviewHuman && !readOnlyNotice && !task.autonomy_session_id && reviewAwaiting;
  const canStopRun =
    !runUnconfirmed &&
    !readOnlyNotice &&
    permissions.canStopRun &&
    activeRun && selectedRun && selectedRun.revision <= activeRun.revision &&
    ["starting", "running", "waiting_for_approval"].includes(activeRun.status);
  const working = pendingAction !== null || !!visual.result?.pending;
  const decisionReady = !working && !pendingSnapshot && !loading && !taskQuery.isFetching &&
    !feedbackQuery.isFetching && !runsQuery.isFetching && !!feedback &&
    Number.isSafeInteger(task.revision) && task.revision > 0;
  const stopRun = runs.find(row => ["starting", "running", "waiting_for_approval"].includes(row.status));
  const cancelInMenu = !!permissions.visual?.stop && !!proofClient && canCancel;
  const showStop = visual.stop && decisionReady && !runUnconfirmed &&
    ["backlog", "ready", "running", "review", "blocked"].includes(task.status);
  const decisionScope = JSON.stringify([visual.scope, task.revision, task.status, stopRun?.revision, visual.refresh]);
  const actionDenied = blocksResubmission(actionError);
  // A refresh while confirming must never redirect a destructive action to a newer run.
  const currentTarget = cancelTarget?.kind === "run" ? activeRun : task;
  const targetChanged = cancelTarget !== null && (mergeHeld || pendingSnapshot || cancelTarget.id !== currentTarget?.id ||
    cancelTarget.revision !== currentTarget.revision);
  const cancelConflict = actionDenied || targetChanged || (actionError instanceof HubApiError && actionError.status === 409);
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
  const dependencyCandidates = related;
  const linkedTasksError = projectTasksQuery.isError ? (
    <div role="alert" className="flex items-center justify-between gap-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
      <span>{t("task.relatedError")} {localizedError(i18n, projectTasksQuery.error)}</span>
      <Button variant="secondary" size="xs" onClick={() => void projectTasksQuery.refetch()}
        disabled={projectTasksQuery.isFetching}>{t("common.retry")}</Button>
    </div>
  ) : null;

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

  const openCancel = () => {
    setActionError(null);
    setCancelTarget({ kind: "task", id: task.id, revision: task.revision });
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

  const openRecovery = (mode: RecoveryTarget["mode"]) => {
    setActionError(null);
    setRecovery({ ...options, mode });
  };
  const recoveryChanged = recovery !== null && (actionDenied || pendingSnapshot || recovery.taskId !== task.id ||
    recovery.revision !== task.revision || recovery.decisionId !== options.decisionId ||
    recovery.guidance !== options.guidance ||
    (recovery.mode === "split" ? !canSplit || recovery.remaining !== options.remaining : !canUnblock));
  const handleUnblock = (input: UnblockRequest) => {
    if (recoveryChanged || working || !canUnblock) return;
    void runAction("unblock", async () => {
      const result = await api.unblockTask(task.id, input);
      setTaskCache(result.task);
      setRecovery(null);
      setNotice({ key: "task.action.unblockDone" });
      reloadAfterMutation();
    });
  };

  const handleSplit = (input: SplitTaskRequest) => {
    if (recoveryChanged || working || !canSplit) return;
    void runAction("split", async () => {
      const result = await api.splitTask(task.id, input);
      requireResponseMatch(Array.isArray(result?.children) && result.children.length > 0 &&
        result.children.every(child => Boolean(child?.task?.id) && child.task.project_id === projectId &&
          child.task.id !== task.id && child.task.parent_id === task.id) &&
        new Set(result.children.map(child => child.task.id)).size === result.children.length);
      setTaskCache(result.parent);
      setRecovery(null);
      const count = result.children.length;
      setNotice({ key: count === 1 ? "task.action.splitDoneOne" :
        count <= 4 ? "task.action.splitDoneFew" : "task.action.splitDone", params: { count } });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projectTasks(projectId) });
      reloadAfterMutation();
    });
  };

  const reviewChanged = reviewTarget !== null && (actionDenied || pendingSnapshot || !canReview ||
    reviewTarget.taskId !== task.id || reviewTarget.taskRevision !== task.revision ||
    reviewTarget.runId !== activeRun?.id || reviewTarget.runRevision !== activeRun.revision ||
    (actionError instanceof HubApiError && actionError.status === 409));
  const openReview = (decision: ReviewVerdict) => {
    if (!canReview || !activeRun || working) return;
    setActionError(null);
    setReviewFeedback("");
    setReviewTarget({
      decision, taskId: task.id, taskRevision: task.revision,
      runId: activeRun.id, runRevision: activeRun.revision,
    });
  };
  const closeReview = () => {
    if (working) return;
    if (reviewChanged) reloadAfterMutation();
    setReviewTarget(null);
    setReviewFeedback("");
    setActionError(null);
  };
  const handleReviewSubmit = () => {
    if (!reviewTarget || reviewChanged || working) return;
    const feedbackText = reviewFeedback.trim();
    if (reviewTarget.decision !== "approve" && !feedbackText) return;
    void runAction("review", async () => {
      const result = await api.submitReview(reviewTarget.runId, {
        decision: reviewTarget.decision,
        ...(feedbackText ? { feedback: feedbackText } : {}),
      }, reviewTarget.runRevision);
      const decision = result?.decision;
      requireResponseMatch(Boolean(decision?.id) && decision.run_id === reviewTarget.runId &&
        decision.task_id === task.id && decision.source === "human" && decision.verdict === reviewTarget.decision &&
        (!currentAccountId || decision.actor_account_id === currentAccountId));
      setReviewTarget(null);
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
      const result = await api.cancelRun(cancelTarget.id, reason || undefined, cancelTarget.revision);
      const stoppedRun = result?.run;
      requireResponseMatch(stoppedRun?.id === cancelTarget.id && stoppedRun.task_id === task.id &&
        stoppedRun.project_id === projectId && stoppedRun.status === "cancelled" &&
        stoppedRun.revision >= cancelTarget.revision);
      setCancelTarget(null);
      setStopReason("");
      setNotice({ key: "review.stopDone" });
      reloadAfterMutation();
    });
  };

  const allowed = { edit: canEdit, retry: canEditRetry, delete: canDelete, "permanent-delete": canDelete };
  const openTaskDialog = (kind: TaskDialog["kind"]) => {
    if (!allowed[kind] || working) return;
    setActionError(null);
    setTaskDialog({ kind, id: task.id, title: task.title, revision: task.revision });
  };
  const denied = taskDialog && !allowed[taskDialog.kind];
  const changed = taskDialog && (pendingSnapshot || taskDialog.id !== task.id || taskDialog.revision !== task.revision ||
    taskDialog.title !== task.title ||
    (actionError instanceof HubApiError && actionError.code === "revision_conflict"));
  const dialogBlocked = Boolean(denied || changed || actionDenied ||
    (taskDialog?.kind === "edit" && !projectTasksQuery.isSuccess));
  const dialogMessage = denied ? t("common.error.forbidden") : changed ? t("task.changed") :
    actionError ? localizedError(i18n, actionError) : null;
  const closeTaskDialog = () => {
    if (working) return;
    if (dialogBlocked) reloadAfterMutation();
    setTaskDialog(null);
    setActionError(null);
  };
  const onDialogChange = (next: boolean) => { if (!next) closeTaskDialog(); };

  const openEdit = () => {
    openTaskDialog("edit");
    setEditTitle(task.title);
    setEditDescription(task.description ?? "");
    setEditAcceptance(task.acceptance_criteria ?? "");
    setEditPriority(String(task.priority));
    setEditRoleKey(task.role_key ?? "");
    setEditDependencies(task.depends_on_task_ids ?? []);
  };

  const handleEditTask = () => {
    if (working || dialogBlocked || taskDialog?.kind !== "edit") return;
    if (!editTitle.trim()) {
      setActionError(
        new HubApiError(422, { code: "validation_failed", message: "Title is required." }),
      );
      return;
    }
    const parsedPriority = /^-?\d+$/.test(editPriority.trim())
      ? Number.parseInt(editPriority.trim(), 10)
      : Number.NaN;
    if (!Number.isFinite(parsedPriority)) {
      setActionError(
        new HubApiError(422, { code: "validation_failed", message: "Priority must be an integer." }),
      );
      return;
    }
    void runAction("edit", async () => {
      const payload: UpdateTaskInput = {
        title: editTitle.trim(),
        description: editDescription.trim() ? editDescription : null,
        acceptance_criteria: editAcceptance.trim() ? editAcceptance : null,
        priority: parsedPriority,
        role_key: editRoleKey.trim() ? editRoleKey.trim() : null,
        expected_revision: taskDialog.revision,
      };
      const currentDependencies = [...(task.depends_on_task_ids ?? [])].sort();
      const nextDependencies = [...editDependencies].sort();
      const dependenciesChanged =
        currentDependencies.length !== nextDependencies.length ||
        currentDependencies.some((id, index) => id !== nextDependencies[index]);
      if (dependenciesChanged) {
        payload.depends_on_task_ids = [...editDependencies];
      }
      const updated = await api.updateTask(taskDialog.id, payload);
      setTaskCache(updated);
      setTaskDialog(null);
      setNotice({ key: "task.editDone" });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projectTasks(projectId) });
      invalidateTaskData();
    });
  };

  const openRetry = (text = retryGuidance ?? "") => {
    openTaskDialog("retry");
    setRetryInput(text);
  };

  const handleSaveRetry = () => {
    if (working || dialogBlocked || taskDialog?.kind !== "retry") return;
    void runAction("retry", async () => {
      const trimmed = retryInput.trim();
      const updated = await api.updateRetryGuidance(taskDialog.id, {
        retry_guidance: trimmed ? trimmed : null,
        expected_revision: taskDialog.revision,
      });
      setTaskCache(updated);
      setTaskDialog(null);
      setNotice({ key: "task.editRetryDone" });
      invalidateTaskData();
    });
  };

  const handleDeleteTask = (confirmation?: string) => {
    if (working || dialogBlocked || !taskDialog) return;
    const { id, revision, kind } = taskDialog;
    if (kind !== "delete" && kind !== "permanent-delete") return;
    if (kind === "permanent-delete" && confirmation?.trim() !== taskDialog.title) return;
    void runAction(kind, async () => {
      if (kind === "permanent-delete") {
        const receipt = await api.permanentlyDeleteTask(id, { confirmation: taskDialog.title, expected_revision: revision });
        checkPermanentDeletion(receipt, { project: projectId, task: id });
      } else {
        checkTaskDeletion(await api.deleteTask(id, revision), id);
      }
      if (!isCurrentTask()) return;
      setTaskDialog(null);
      forgetTask(queryClient, projectId, id);
      if (onDeleted) onDeleted();
      else onBack();
    });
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
        <div className="min-w-0 flex-1 basis-56">
          <h2 className="text-sm font-semibold text-primary [overflow-wrap:anywhere]">{task.title}</h2>
          <Submission task={task} account={currentAccountId} />
        </div>
        <div className="flex flex-wrap items-center gap-1">
          <Badge variant={taskStatusTone[task.status]} data-task-status={task.status}>
            {t(`status.${task.status}`)}
          </Badge>
          <Badge variant="outline">{t(`kind.${task.kind}`)}</Badge>
          <Badge variant={task.priority >= 5 ? "warning" : "neutral"}>
            {t("board.priorityValue", { priority: task.priority })}
          </Badge>
          {(canDelete || (cancelInMenu && showStop)) && (
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="sm" disabled={working} aria-label={t("task.action.more")}>
                  <Ellipsis aria-hidden="true" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                {cancelInMenu && showStop && (
                  <DropdownMenuItem variant="destructive" onSelect={openCancel}>
                    <Ban aria-hidden="true" />
                    {t("task.action.cancel")}
                  </DropdownMenuItem>
                )}
                {canDelete && <DropdownMenuItem variant="destructive" onSelect={() => openTaskDialog("delete")}>
                  <Trash2 aria-hidden="true" />
                  {t("task.delete")}
                </DropdownMenuItem>}
                {canDelete && <DropdownMenuItem variant="destructive" data-testid="task-permanent-delete"
                  onSelect={() => openTaskDialog("permanent-delete")}>
                  <Trash2 aria-hidden="true" />
                  {t("task.permanentDelete")}
                </DropdownMenuItem>}
              </DropdownMenuContent>
            </DropdownMenu>
          )}
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-auto p-3">
        <div className="mx-auto grid max-w-5xl grid-cols-1 gap-3">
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
          {actionError && !cancelTarget && !recovery && !reviewTarget && !taskDialog ? (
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
          {taskDialog?.kind !== "edit" && linkedTasksError}

          <PanelSection title={t("task.section.overview")}>
            <dl className="flex flex-wrap gap-x-6 gap-y-2 text-xs">
              {task.role_key && <MetaItem label={t("task.field.role")} value={localizedRoleName(t, task.role_key)} />}
              <MetaItem
                label={t("task.field.attempts")}
                value={t("task.field.attemptsValue", {
                  used: task.attempts_used,
                  max: task.max_attempts,
                })}
              />
              {parent && (
                <div className="min-w-0">
                  <dt className="text-muted">{t("task.field.parent")}</dt>
                  <dd>
                    {onSelectTask ? (
                      <button type="button" className="text-left text-primary underline [overflow-wrap:anywhere]"
                        onClick={() => onSelectTask(parent.id)} disabled={working}>{parent.title}</button>
                    ) : parent.title}
                  </dd>
                </div>
              )}
            </dl>
            {(goalReason || task.role_key === "orchestrator" || task.status === "done") && (
              <AcceptancePanel api={api} projectId={projectId} taskId={taskId} canReview={permissions.canReviewHuman} />
            )}
            {attentionReason ? (
              <div className="mt-2 rounded-sm border border-warning-border bg-warning-bg px-3 py-2 text-xs text-warning [overflow-wrap:anywhere]">
                <p data-task-attention-reason="true" data-reason-code={task.needs_attention_reason}>
                  <span className="font-semibold">{t("task.field.reason")}:</span>{" "}
                  {reasonLabel}
                </p>
                <p data-task-attention-next-step="true">
                  <span className="font-semibold">{t("task.attentionNextStep")}:</span>{" "}
                  {t(options.needsScope ? "task.attentionNextStep.scope" : attentionNextStepKey(attentionReason))}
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
                  variant="primary"
                  size="sm"
                  onClick={() => openRecovery("unblock")}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <Unlock className="size-3.5" aria-hidden="true" />
                  {options.guidance === "evidence" ? t("task.action.provideEvidence") :
                    options.needsScope ? t("task.action.reviseScope") :
                     options.suggested ? t(options.suggested === 1 ? "task.action.continueWithOneAttempt"
                       : "task.action.continueWithAttempts", { count: options.suggested }) :
                    t("task.action.unblock")}
                </Button>
              ) : null}
              {canSplit ? (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => openRecovery("split")}
                  disabled={working}
                  className="motion-reduce:transition-none"
                >
                  <ListTree className="size-3.5" aria-hidden="true" />
                  {t("task.action.split")}
                </Button>
              ) : null}
              {canCancel && !cancelInMenu ? (
                <Button
                  variant="danger"
                  size="sm"
                  onClick={openCancel}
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
            <details className="mt-3 border-t border-subtle pt-2 text-xs">
              <summary className="cursor-pointer text-secondary">{t("task.section.technical")}</summary>
              <dl className="mt-2 grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
                <MetaItem label={t("task.field.id")} value={task.id} />
                <MetaItem label={t("task.field.revision")} value={String(task.revision)} />
                <MetaItem label={t("task.field.branch")} value={task.branch_name ?? "—"} />
                {task.parent_id && <MetaItem label={t("task.field.parent")} value={task.parent_id} />}
                <MetaItem label={t("task.field.infraAttempts")}
                  value={`${task.infrastructure_attempts} / ${feedback?.max_infrastructure_attempts ?? "—"}`} />
                <MetaItem label={t("task.field.streak")}
                  value={String(feedback?.same_signature_streak ?? task.same_signature_streak)} />
              </dl>
            </details>
          </PanelSection>

          <div className="grid min-w-0 grid-cols-1 gap-3 lg:grid-cols-2">
            <PanelSection title={t("task.section.description")}>
              <p className="whitespace-pre-wrap text-sm text-primary [overflow-wrap:anywhere]">
                {task.description ?? t("task.noDescription")}
              </p>
            </PanelSection>
            <PanelSection title={t("task.section.acceptance")}>
              <p className="whitespace-pre-wrap text-sm text-primary [overflow-wrap:anywhere]">
                {task.acceptance_criteria ?? t("task.noAcceptance")}
              </p>
            </PanelSection>
          </div>
          {children.length > 0 && (
            <PanelSection title={t("task.section.children")}>
              <ul aria-label={t("task.section.children")} className="grid gap-1">
                {children.map(child => (
                  <li key={child.id} className="flex min-w-0 items-center gap-2 rounded-sm bg-panel-raised px-2 py-1.5 text-xs">
                    <Badge className="shrink-0" variant={taskStatusTone[child.status]}>{t(`status.${child.status}`)}</Badge>
                    {onSelectTask ? (
                      <button type="button" onClick={() => onSelectTask(child.id)} disabled={working}
                        className="min-w-0 text-left text-primary underline [overflow-wrap:anywhere]">{child.title}</button>
                    ) : child.title}
                  </li>
                ))}
              </ul>
            </PanelSection>
          )}
          {taskDependencies.length > 0 && (
            <PanelSection title={t("task.section.dependencies")}>
              <ul aria-label={t("task.section.dependencies")} className="grid gap-1.5" data-task-dependencies="true">
                {taskDependencies.map((dependencyId) => {
                  const dependency = related.find(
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
                      {dependency ? (
                        <Badge variant={taskStatusTone[dependency.status]}>
                          {t(`status.${dependency.status}`)}
                        </Badge>
                      ) : null}
                      {dependency && onSelectTask ? (
                        <button type="button" onClick={() => onSelectTask(dependency.id)} disabled={working}
                          className="min-w-0 text-left text-primary underline [overflow-wrap:anywhere]">
                          {dependency.title}
                        </button>
                      ) : (
                        <span className="min-w-0 text-primary [overflow-wrap:anywhere]">
                          {dependency?.title ?? t("task.dependency.unknown")}
                        </span>
                      )}
                      {!done && (
                        <span className="ml-auto text-xs text-secondary">
                          {dependency?.status === "cancelled"
                            ? t(canEdit ? "task.dependency.replace" : "task.dependency.ask")
                            : t("task.dependency.pending")}
                        </span>
                      )}
                    </li>
                  );
                })}
              </ul>
            </PanelSection>
          )}

          {(showStop || visual.result) && (
            <div className="flex flex-wrap items-center gap-2 text-xs text-secondary">
              {showStop && <>
                <VisualDecisionBar scopeKey={decisionScope} taskId={task.id} projectId={projectId} locale={i18n.locale}
                  stop={{ taskRevision: task.revision, taskStatus: task.status, canStop: true,
                    run: stopRun ? { id: stopRun.id, status: stopRun.status } : null,
                    onStop: ({ reason }) => visual.submit({ kind: "stop", reason }) }} />
                <span>{t("task.visual.stopHint")}</span>
              </>}
              {visual.result?.pending && <span role="status">{t("task.action.working")}</span>}
              {visual.result?.done && <span role="status" className="text-success [overflow-wrap:anywhere]">
                {visual.result.done === "stop" ? t("task.action.cancelDone") :
                  t("task.visual.confirmed", { round: visual.result.roundId ?? "" })}
              </span>}
              {!!visual.result?.error && <span role="alert" className="text-danger">
                {localizedError(i18n, visual.result.error)}
              </span>}
            </div>
          )}
          {proofClient && (
            <section className="grid min-w-0 grid-cols-1 gap-2">
              <Button variant="secondary" size="sm" className="justify-self-start"
                aria-controls={proofId} aria-expanded={proofOpen} onClick={() => setProofOpen(open => !open)}>
                <Images className="size-3.5" aria-hidden="true" />
                {t(proofOpen ? "task.proof.hide" : "task.proof.show")}
              </Button>
              <div id={proofId} hidden={!proofOpen}>
                {proofOpen && <TaskProof key={`${visual.scope}:${visual.refresh}`} client={proofClient}
                  projectId={projectId} taskId={task.id} taskKind={task.kind}
                  renderDecision={(roundId, view) => visual.confirm && decisionReady && roundId !== visual.result?.roundId &&
                    view.revision === task.revision && view.task.status === task.status ? (
                    <VisualDecisionBar scopeKey={decisionScope} taskId={task.id} projectId={projectId} locale={i18n.locale}
                      proof={{ roundId, canConfirm: true, onConfirm: ({ note }) =>
                        visual.submit({ kind: "confirm", roundId, note }) }} />
                  ) : null}
                  minimumRevision={task.revision} locale={i18n.locale} />}
              </div>
            </section>
          )}
          <PanelSection title={t("task.section.attachments")}>
            {artifactsQuery.isPending ? (
              <p className="text-xs text-muted">{t("common.loading")}</p>
            ) : artifactsQuery.isError ? (
              <div role="alert" className="flex items-center justify-between gap-2 text-xs text-danger">
                {localizedError(i18n, artifactsQuery.error)}
                <Button variant="secondary" size="xs" onClick={() => void artifactsQuery.refetch()}>
                  {t("common.retry")}
                </Button>
              </div>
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
              {retryGuidance ?? t("task.noRetry")}
            </p>
            {canEditRetry ? (
              <div className="mt-2">
                <Button
                  variant="secondary"
                  size="xs"
                  onClick={() => openRetry()}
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
            onUseGuidance={canEditRetry ? (text) => openRetry(text.slice(0, 1000)) : undefined}
          />
          {permissions.canReadEnvironments && <PanelSection title={t("environments.task.title")}>
            <div data-task-deployments="true" data-task-deployed={deploymentSummary?.deployed ?? false}>
              {deploymentsQuery.isPending ? (
                <p className="text-xs text-secondary">{t("common.loading")}</p>
              ) : deploymentsQuery.error ? (
                <div role="alert" className="flex items-center justify-between gap-2 text-xs text-danger">
                  {localizedError(i18n, deploymentsQuery.error)}
                  <Button variant="secondary" size="xs" onClick={() => void deploymentsQuery.refetch()}>
                    {t("common.retry")}
                  </Button>
                </div>
              ) : deploymentSummary ? (
                <div className="grid gap-1.5 text-xs">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge variant={deploymentSummary.deployed ? "success" : "outline"}>
                      {deploymentSummary.deployed
                        ? t("environments.task.deployed")
                        : t("environments.task.notDeployed")}
                    </Badge>
                    {deploymentSummary.checkout_sync_status && !deploymentSummary.push_observations?.length ? (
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
                  {deploymentSummary.push_observations?.map((item) => (
                    <PushProgress key={item.environment_id} observation={item} showName />
                  ))}
                  {deploymentSummary.deployments.length === 0 ? (
                    !deploymentSummary.push_observations?.length && <p className="text-muted">{t("environments.task.empty")}</p>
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
                          {safeExternalLink(deployment.environment_url) ? (
                            <a
                              href={safeExternalLink(deployment.environment_url) ?? undefined}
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
          </PanelSection>}

          <TaskComments
            api={api}
            projectId={projectId}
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
                        events={eventsFor(run)}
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
          </PanelSection>

          {runError ? (
            <div
              role="alert"
              data-hub-state={isRevokedError(runError) ? "revoked" : "error"}
              className="rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
            >
              {t("runs.error")} {localizedError(i18n, runError)}
              <Button variant="secondary" size="xs" className="ml-2" onClick={refreshRun} disabled={runLoading}>
                {t("common.retry")}
              </Button>
            </div>
          ) : null}
          {selectedRunId && runLoading && !runDetail ? (
            <div role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
              {t("runs.loading")}
            </div>
          ) : null}
          {runError || (runLoading && !runDetail) || (!selectedRunId && runs.length === 0) ? null : !runDetail ? (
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
              onApprove={() => openReview("approve")}
              onReject={() => openReview("reject")}
              onRequestChanges={() => openReview("request_changes")}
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

      {recovery && recovery.taskId === task.id ? (
        <TaskRecoveryDialog target={recovery} working={working} stale={recoveryChanged}
          error={actionError} onUnblock={handleUnblock} onSplit={handleSplit}
          onClose={() => {
            if (working) return;
            if (recoveryChanged || actionError) reloadAfterMutation();
            setActionError(null);
            setRecovery(null);
          }} />
      ) : null}

      <Dialog
        open={reviewTarget !== null && reviewTarget.taskId === task.id}
        onOpenChange={(open) => { if (!open) closeReview(); }}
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
          {actionError || reviewChanged ? (
            <p role="alert" className="text-xs text-danger">
              {actionError ? `${t("review.actionError")} ${localizedError(i18n, actionError)}` : t("review.changed")}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={closeReview}
              disabled={working}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={reviewDecision === "approve" ? "primary" : reviewDecision === "reject" ? "danger" : "secondary"}
              onClick={handleReviewSubmit}
              disabled={
                working || reviewChanged ||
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

      <Dialog open={taskDialog?.kind === "edit"} onOpenChange={onDialogChange}>
        <DialogContent className="max-h-[90vh] max-w-lg overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{t("task.editTitle")}</DialogTitle>
            <DialogDescription>{taskDialog?.title}</DialogDescription>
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
              {linkedTasksError ?? (projectTasksQuery.isPending ? (
                <p role="status" className="text-xs text-muted">{t("common.loading")}</p>
              ) : dependencyCandidates.length === 0 ? (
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
              ))}
            </fieldset>
            {dialogMessage ? (
              <p role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
                {dialogMessage}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={closeTaskDialog} disabled={working}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleEditTask}
              disabled={working || dialogBlocked || !editTitle.trim()}
            >
              {pendingAction === "edit" ? t("task.action.working") : t("common.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={taskDialog?.kind === "retry"} onOpenChange={onDialogChange}>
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
          {dialogMessage ? (
            <p role="alert" className="text-xs text-danger">
              {dialogMessage}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="secondary" onClick={closeTaskDialog} disabled={working}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleSaveRetry} disabled={working || dialogBlocked}>
              {pendingAction === "retry" ? t("task.action.working") : t("common.save")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={taskDialog?.kind === "delete"}
        onOpenChange={onDialogChange}
        title={t("task.deleteTitle")}
        description={<>
          <strong className="block [overflow-wrap:anywhere]">{taskDialog?.title}</strong>
          {t("task.deleteDesc")}
          {dialogMessage && <span role="alert" className="block text-xs text-danger">{dialogMessage}</span>}
        </>}
        confirmDisabled={dialogBlocked}
        consequences={[
          t("task.deleteConsequence1"),
          t("task.deleteConsequence2"),
          t("task.deleteConsequence3"),
        ]}
        confirmLabel={pendingAction === "delete" ? t("task.action.working") : t("task.delete")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pendingAction === "delete"}
        onConfirm={() => handleDeleteTask()}
      />

      <PermanentDeleteDialog
        open={taskDialog?.kind === "permanent-delete"}
        onOpenChange={onDialogChange}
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
        expectedName={taskDialog?.title ?? task.title}
        confirmDisabled={dialogBlocked}
        confirmLabel={t("task.permanentDelete")}
        workingLabel={t("task.action.working")}
        cancelLabel={t("common.cancel")}
        loading={pendingAction === "permanent-delete"}
        error={
          dialogMessage ? (
            <p
              role="alert"
              data-testid="permanent-delete-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              {dialogMessage}
            </p>
          ) : null
        }
        onConfirm={handleDeleteTask}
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
    <section className="min-w-0 rounded-md border border-subtle bg-panel p-3">
      <h3 className="mb-2 text-sm font-semibold text-primary">{title}</h3>
      {children}
    </section>
  );
}

function MetaItem({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-xs text-muted">{label}</dt>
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
          mergeHeldAt={run.merge_evidence_held_at}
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
