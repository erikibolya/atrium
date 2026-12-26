/**
 * TanStack Query reconciliation bridge for realtime events.
 *
 * REST snapshots remain authoritative; events patch detail caches idempotently (by event id and
 * resource revision) and invalidate board/list queries so they refetch from the server. Unknown
 * event types/fields are ignored; revocation clears cached data; membership loss removes that
 * project's caches. Notifications are reconciled by `NotificationsStore` plus snapshot refetch.
 */

import type { QueryClient } from "@tanstack/react-query";

import { isStudioEvent, KNOWN_EVENT_TYPES, type EventEnvelope } from "./types";

export const queryKeys = {
  projects: ["projects"] as const,
  board: (projectId: string) => ["board", projectId] as const,
  task: (taskId: string) => ["task", taskId] as const,
  taskFeedback: (taskId: string) => ["task-feedback", taskId] as const,
  taskComments: (taskId: string) => ["task-comments", taskId] as const,
  taskChildren: (taskId: string) => ["task-children", taskId] as const,
  taskRuns: (taskId: string) => ["task-runs", taskId] as const,
  projectRuns: (projectId: string) => ["project-runs", projectId] as const,
  roster: (projectId: string) => ["roster", projectId] as const,
  run: (runId: string) => ["run", runId] as const,
  runEvidence: (runId: string) => ["run-evidence", runId] as const,
  runEvents: (runId: string) => ["run-events", runId] as const,
  notifications: ["notifications"] as const,
  needsAttention: (projectId?: string) =>
    projectId ? (["needs-attention", projectId] as const) : (["needs-attention"] as const),
  design: (projectId: string) => ["design", projectId] as const,
  designActivity: (projectId: string) => ["design-activity", projectId] as const,
  knowledge: (projectId: string) => ["knowledge", projectId] as const,
  metrics: (projectId: string) => ["metrics", projectId] as const,
  budgetStatus: (projectId: string, taskId?: string | null) =>
    ["hub", "budget-status", projectId, taskId ?? null] as const,
  budgetStatusProject: (projectId: string) =>
    ["hub", "budget-status", projectId] as const,
  environments: (projectId: string) => ["environments", projectId] as const,
  taskDeployments: (taskId: string) => ["task-deployments", taskId] as const,
  taskDeploymentsAll: ["task-deployments"] as const,
  readyWait: (projectId: string) => ["ready-wait", projectId] as const,
};

export interface ReconcileOptions {
  onMembershipRemoved?: (projectId: string, event: EventEnvelope) => void;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export class RealtimeQueryBridge {
  private readonly queryClient: QueryClient;
  private readonly options: ReconcileOptions;
  private readonly appliedRevisions = new Map<string, number>();
  private readonly appliedEventIds = new Set<string>();
  private readonly maxEventIds: number;

  constructor(queryClient: QueryClient, options: ReconcileOptions = {}, maxEventIds = 2048) {
    this.queryClient = queryClient;
    this.options = options;
    this.maxEventIds = maxEventIds;
  }

  /** Applies one envelope idempotently; unknown events/fields are ignored. */
  apply(event: EventEnvelope): void {
    if (this.appliedEventIds.has(event.id)) return;
    this.rememberEvent(event.id);

    // Several push observations can share one environment revision. Deployment
    // revisions are also independent of environment settings. These events
    // only refetch authoritative snapshots, so deduplicate them by event ID.
    const delivery = event.type.startsWith("environment.") || event.type.startsWith("checkout.sync_");
    const key = !delivery && event.resource ? `${event.resource.kind}:${event.resource.id}` : null;
    const revision = event.resource?.revision;
    if (key && typeof revision === "number") {
      const previous = this.appliedRevisions.get(key);
      if (previous !== undefined && revision <= previous) {
        // Stale/duplicate resource revision: ignore state patch, but lists still refetch safely.
        return;
      }
      this.appliedRevisions.set(key, revision);
    }

    const projectId = event.project_id ?? null;
    const payloadProjectId =
      typeof event.payload.project_id === "string" ? event.payload.project_id : null;
    const readyWaitProjectId = projectId ?? payloadProjectId;
    const resource = event.resource;
    // Ready-wait diagnostics depend on task/run/budget/review/schedule/worker state, and most of
    // that state changes emit no ready-incident event. Refresh the diagnostics for any
    // project-scoped event; incident events are handled once in their dedicated case below.
    if (
      readyWaitProjectId &&
      KNOWN_EVENT_TYPES.has(event.type) &&
      event.type !== "supervisor.ready_incident_opened" &&
      event.type !== "supervisor.ready_incident_resolved"
    ) {
      this.invalidate(queryKeys.readyWait(readyWaitProjectId));
    }
    // AT-S16: environment/deployment/candidate events reconcile the Environment Management
    // queries and task deployment summaries (SSE live updates).
    if (delivery) {
      if (projectId) {
        this.invalidate(queryKeys.environments(projectId));
        this.invalidate(queryKeys.needsAttention(projectId));
        this.invalidate(queryKeys.needsAttention());
      }
      // Server payloads carry `task_id` for direct task deployments/checkout sync and `task_ids`
      // for candidate/rollback deployments. Always invalidate the task-deployment summary prefix
      // as well so summaries reconcile from actual server events even when a deployment touches
      // multiple tasks or linked snapshots.
      const taskIds = new Set<string>();
      if (typeof event.payload.task_id === "string" && event.payload.task_id.length > 0) {
        taskIds.add(event.payload.task_id);
      }
      if (Array.isArray(event.payload.task_ids)) {
        for (const taskId of event.payload.task_ids) {
          if (typeof taskId === "string" && taskId.length > 0) taskIds.add(taskId);
        }
      }
      for (const taskId of taskIds) {
        this.invalidate(queryKeys.taskDeployments(taskId));
        this.invalidate(queryKeys.task(taskId));
      }
      this.invalidate(queryKeys.taskDeploymentsAll);
      if (event.type === "checkout.sync_completed" || event.type === "checkout.sync_failed") {
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
        }
      }
      return;
    }
    // Design lifecycle/generation/render events all reconcile the design caches and the
    // authoritative activity rail projection; new additive `design.*` event types stay covered.
    if (isStudioEvent(event.type)) {
      if (projectId) {
        this.invalidate(queryKeys.design(projectId));
        this.invalidate(queryKeys.designActivity(projectId));
      }
      if (event.type === "design.handoff_created" || event.type === "design.handoff_pending_rebuild" ||
          event.type === "design.handoff_restored") {
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
          this.invalidate(queryKeys.needsAttention());
        }
        const implementationTaskId =
          typeof event.payload.implementation_task_id === "string"
            ? event.payload.implementation_task_id
            : null;
        if (implementationTaskId) {
          this.invalidate(queryKeys.task(implementationTaskId));
          this.invalidate(queryKeys.taskChildren(implementationTaskId));
        }
      }
      return;
    }
    switch (event.type) {
      case "task.deleted": {
        const taskId =
          resource?.kind === "task"
            ? resource.id
            : typeof event.payload.task_id === "string"
              ? event.payload.task_id
              : null;
        if (taskId) {
          this.queryClient.removeQueries({ queryKey: queryKeys.task(taskId) });
          this.queryClient.removeQueries({ queryKey: queryKeys.taskFeedback(taskId) });
          this.queryClient.removeQueries({ queryKey: queryKeys.taskComments(taskId) });
          this.queryClient.removeQueries({ queryKey: queryKeys.taskRuns(taskId) });
          this.queryClient.removeQueries({ queryKey: queryKeys.taskChildren(taskId) });
        }
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
        }
        break;
      }
      case "task.created":
      case "task.updated":
      case "task.status_changed":
      case "task.feedback_updated":
      case "task.unblocked":
      case "task.split": {
        if (resource && resource.kind === "task") {
          this.patchTask(resource.id, event);
          this.invalidate(queryKeys.taskFeedback(resource.id));
          this.invalidate(queryKeys.taskChildren(resource.id));
          this.invalidate(queryKeys.taskRuns(resource.id));
        }
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
          this.invalidate(queryKeys.needsAttention());
        }
        break;
      }
      case "run.created":
      case "run.status_changed":
      case "run.event": {
        if (resource && resource.kind === "run") {
          this.patchRun(resource.id, event);
          this.invalidate(queryKeys.runEvidence(resource.id));
          this.invalidate(queryKeys.runEvents(resource.id));
        }
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.projectRuns(projectId));
          if (event.type !== "run.event") this.invalidate(queryKeys.roster(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
        }
        break;
      }
      case "review.decision": {
        const taskId = typeof event.payload.task_id === "string" ? event.payload.task_id : null;
        if (taskId) {
          this.invalidate(queryKeys.task(taskId));
          this.invalidate(queryKeys.taskFeedback(taskId));
          this.invalidate(queryKeys.taskRuns(taskId));
        }
        if (resource?.kind === "task") this.invalidate(queryKeys.task(resource.id));
        if (resource?.kind === "run") this.invalidate(queryKeys.run(resource.id));
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.projectRuns(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
        }
        break;
      }
      case "round.created":
      case "capture.created":
      case "capture.updated": {
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.design(projectId));
          this.invalidate(queryKeys.designActivity(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
        }
        if (resource && (resource.kind === "task" || resource.kind === "round")) {
          this.invalidate(queryKeys.task(resource.id));
        }
        break;
      }
      case "knowledge.proposed":
      case "knowledge.activated":
      case "knowledge.superseded":
      case "knowledge.approved":
      case "knowledge.rejected":
      case "knowledge.curated": {
        if (projectId) this.invalidate(queryKeys.knowledge(projectId));
        break;
      }
      case "budget.updated":
      case "budget.exhausted":
      case "budget.wait_started":
      case "budget.wait_cleared":
      case "budget.boost_granted":
      case "budget.boost_revoked":
      case "budget.boost_expired":
      case "budget.spend_recorded": {
        if (projectId) {
          this.invalidate(queryKeys.metrics(projectId));
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.budgetStatusProject(projectId));
        }
        break;
      }
      case "supervisor.ready_incident_opened":
      case "supervisor.ready_incident_resolved": {
        if (readyWaitProjectId) {
          this.invalidate(queryKeys.readyWait(readyWaitProjectId));
        }
        break;
      }
      case "project.created":
      case "project.updated":
      case "project.archived": {
        this.invalidate(queryKeys.projects);
        break;
      }
      case "membership.removed": {
        if (projectId) this.clearProject(projectId);
        this.queryClient.removeQueries({ queryKey: queryKeys.projects });
        if (projectId) this.options.onMembershipRemoved?.(projectId, event);
        break;
      }
      case "token.revoked":
      case "token.rotated": {
        // Account stream listeners/runtime react to 401/stream close; clear auth-owned caches.
        this.invalidate(queryKeys.projects);
        break;
      }
      default:
        // Unknown event types are ignored safely (server-side additions are additive).
        break;
    }
  }

  /** Clears caches after logout/revocation/profile switch. */
  clearAll(): void {
    this.appliedRevisions.clear();
    this.appliedEventIds.clear();
    this.queryClient.clear();
  }

  /** Removes cached data for one project (membership loss). */
  clearProject(projectId: string): void {
    const projectScopedKeys = new Set([
      "board",
      "task",
      "task-children",
      "task-runs",
      "project-runs",
      "roster",
      "run",
      "run-evidence",
      "run-events",
      "design",
      "design-activity",
      "knowledge",
      "metrics",
      "environments",
      "task-deployments",
      "ready-wait",
      "needs-attention",
    ]);
    this.queryClient.removeQueries({
      predicate: (query) =>
        query.queryKey.some((part) => part === projectId) ||
        (typeof query.queryKey[0] === "string" && projectScopedKeys.has(query.queryKey[0])),
    });
  }

  private rememberEvent(id: string): void {
    this.appliedEventIds.add(id);
    if (this.appliedEventIds.size > this.maxEventIds) {
      const first = this.appliedEventIds.values().next().value;
      if (first !== undefined) this.appliedEventIds.delete(first);
    }
  }

  private invalidate(queryKey: readonly unknown[]): void {
    void this.queryClient.invalidateQueries({ queryKey });
  }

  private patchTask(taskId: string, event: EventEnvelope): void {
    const key = queryKeys.task(taskId);
    setPatchData(this.queryClient, key, event, { mapPayload: taskPatchFromEvent });
  }

  private patchRun(runId: string, event: EventEnvelope): void {
    const key = queryKeys.run(runId);
    setPatchData(this.queryClient, key, event);
  }
}

function taskPatchFromEvent(event: EventEnvelope): Record<string, unknown> {
  const patch: Record<string, unknown> = { ...event.payload };
  // Wire payloads use `to_status`/`reason` for status transitions while TaskView uses
  // `status`/`needs_attention_reason`; map the server fields onto the task view shape.
  if (event.type === "task.status_changed") {
    if (typeof event.payload.to_status === "string") {
      patch.status = event.payload.to_status;
    }
    if (typeof event.payload.reason === "string" && event.payload.reason.length > 0) {
      patch.needs_attention_reason = event.payload.reason;
    } else if (event.payload.to_status === "running" || event.payload.to_status === "ready") {
      patch.needs_attention_reason = undefined;
    }
    delete patch.from_status;
    delete patch.to_status;
    delete patch.reason;
  }
  if (event.type === "task.feedback_updated") {
    if (typeof event.payload.same_signature_streak === "number") {
      patch.same_signature_streak = event.payload.same_signature_streak;
    }
  }
  return patch;
}

function setPatchData(
  queryClient: QueryClient,
  key: readonly unknown[],
  event: EventEnvelope,
  options: { mapPayload?: (event: EventEnvelope) => Record<string, unknown> } = {},
): void {
  const existing = queryClient.getQueryData<unknown>(key);
  if (!isRecord(existing)) return;
  const patch = options.mapPayload ? options.mapPayload(event) : event.payload;
  const next: Record<string, unknown> = { ...existing, ...patch };
  if (event.resource?.revision !== undefined) {
    const currentRevision =
      typeof existing.revision === "number" ? existing.revision : undefined;
    if (currentRevision !== undefined && event.resource.revision < currentRevision) return;
    next.revision = event.resource.revision;
  }
  next.updated_at = typeof event.occurred_at === "string" ? event.occurred_at : existing.updated_at;
  queryClient.setQueryData(key, next);
}

/** Convenience wrapper for tests/runtime: applies an event to the query cache. */
export function createRealtimeQueryBridge(
  queryClient: QueryClient,
  options: ReconcileOptions = {},
): RealtimeQueryBridge {
  return new RealtimeQueryBridge(queryClient, options);
}
