/**
 * TanStack Query reconciliation bridge for realtime events.
 *
 * REST snapshots remain authoritative; events patch detail caches idempotently (by event id and
 * resource revision) and invalidate board/list queries so they refetch from the server. Unknown
 * event types/fields are ignored; revocation clears cached data; membership loss removes that
 * project's caches. Notifications are reconciled by `NotificationsStore` plus snapshot refetch.
 */

import { replaceEqualDeep, type Query, type QueryClient } from "@tanstack/react-query";

import { filterBoard, isBoardPage } from "./board";
import { isStudioEvent, KNOWN_EVENT_TYPES, type EventEnvelope } from "./types";

export const queryKeys = {
  access: ["hub", "access"] as const,
  projects: ["projects"] as const,
  archivedProjects: ["projects", "archived"] as const,
  members: (projectId: string) => ["hub", "members", projectId] as const,
  board: (projectId: string) => ["board", projectId] as const,
  task: (taskId: string) => ["task", taskId] as const,
  taskRevision: (projectId: string, taskId: string) => ["task-revision", projectId, taskId] as const,
  removedTask: (taskId: string) => ["removed-task", taskId] as const,
  projectTasks: (projectId: string) => ["hub", "project-tasks", projectId] as const,
  taskArtifacts: (projectId: string, taskId: string) => ["hub", "task-artifacts", projectId, taskId] as const,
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
  candidateTasks: (projectId: string) => ["environments", projectId, "done-tasks"] as const,
  taskDeployments: (taskId: string) => ["task-deployments", taskId] as const,
  taskDeploymentsAll: ["task-deployments"] as const,
  readyWait: (projectId: string) => ["ready-wait", projectId] as const,
};

export interface ReconcileOptions {
  accountId?: string;
  onMembershipRemoved?: (projectId: string, event: EventEnvelope) => void;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// A partial event supplies a lower bound for the next snapshot. Retain the
// last complete task and its real revision until REST catches up. The marker
// lives only in this query and disappears on a complete response or eviction.
export function taskSnapshotPending(task: unknown): boolean {
  return isRecord(task) && typeof task.pendingTaskRevision === "number";
}

/** A transition can precede even the first REST response. Until a complete
 * snapshot reaches this revision the query contains no usable evidence. */
export interface PendingRun {
  pendingRunRevision: number;
  task_id?: string;
  project_id?: string;
}

export function observedRunRevision(snapshot: unknown): number {
  if (!isRecord(snapshot)) return 0;
  if (typeof snapshot.pendingRunRevision === "number") return snapshot.pendingRunRevision;
  return isRecord(snapshot.run) && typeof snapshot.run.revision === "number" ? snapshot.run.revision : 0;
}

function observedRevision(task: Record<string, unknown>): number {
  return typeof task.pendingTaskRevision === "number" ? task.pendingTaskRevision :
    typeof task.revision === "number" ? task.revision : 0;
}

// An event can precede the first task GET, including when a task is still
// only a candidate in a list. A revision alone must never create a task row.
export function observedTaskRevision(client: QueryClient, projectId: string, taskId: string): number {
  const announced = client.getQueryData<number>(queryKeys.taskRevision(projectId, taskId)) ?? 0;
  const task = client.getQueryData(queryKeys.task(taskId));
  return isRecord(task) && task.project_id === projectId ? Math.max(announced, observedRevision(task)) : announced;
}

export function reconcileTaskSnapshot(previous: unknown, next: unknown): unknown {
  if (isRecord(previous) && isRecord(next) &&
      previous.id === next.id && previous.project_id === next.project_id &&
      observedRevision(previous) > observedRevision(next)) {
    return previous;
  }
  return replaceEqualDeep(previous, next);
}

const runDetails = new Set(["run", "run-evidence", "run-events"]);

// A freshly authorized detail alone cannot make pre-transition history
// current. Clear it without removing the observer or changing its GC timer.
function restartHistory(query: Query) {
  void query.cancel({ silent: true });
  query.setState({ data: undefined, dataUpdatedAt: 0, status: "pending", error: null, fetchStatus: "idle" });
}

// A later list response can cover an older snapshot than the deletion.
// Retain only the ID and project for the query cache's normal lifetime.
export function taskRemoved(client: QueryClient, projectId: string, taskId: string): boolean {
  const marker = client.getQueryData<{ project_id: string | null }>(queryKeys.removedTask(taskId));
  return marker !== undefined && (marker.project_id === null || marker.project_id === projectId);
}

export function visibleTaskRows<T extends { task_id: string }>(
  client: QueryClient, projectId: string, rows: T[],
): T[] {
  return rows.filter(row => !taskRemoved(client, projectId, row.task_id));
}

function withoutTask(data: unknown, taskId: string): unknown {
  if (Array.isArray(data)) {
    return data.filter(row => isRecord(row) && row.id !== taskId && row.task_id !== taskId);
  }
  if (!isRecord(data)) return data;
  if (isBoardPage(data)) return filterBoard(data, id => id === taskId);
  if (Array.isArray(data.pages)) {
    return { ...data, pages: data.pages.map(page => withoutTask(page, taskId)) };
  }
  if (!Array.isArray(data.items)) return data;
  const items = withoutTask(data.items, taskId) as unknown[];
  return { ...data, items, ...(typeof data.count === "number"
    ? { count: Math.max(0, data.count - (data.items.length - items.length)) } : {}) };
}

export function forgetTask(client: QueryClient, projectId: string | null, taskId: string) {
  client.setQueryData(queryKeys.removedTask(taskId), { project_id: projectId });
  const keys = [queryKeys.task(taskId), queryKeys.taskFeedback(taskId), queryKeys.taskComments(taskId),
    queryKeys.taskRuns(taskId), queryKeys.taskChildren(taskId), queryKeys.taskDeployments(taskId)];
  for (const queryKey of keys) client.removeQueries({ queryKey });
  client.removeQueries({
    predicate: ({ queryKey, state, meta }) => {
      if (!runDetails.has(String(queryKey[0]))) return false;
      // The first GET may still be pending. Metadata identifies its owner;
      // old entries without it must prove ownership from the response.
      if (meta?.taskId === taskId) return true;
      const rows = Array.isArray(state.data) ? state.data : [state.data];
      if (!rows.length) return !meta?.taskId;
      return rows.some(row => {
        const run = isRecord(row) && isRecord(row.run) ? row.run : row;
        const owner = (isRecord(run) && run.task_id) || meta?.taskId;
        return !owner || owner === taskId;
      });
    },
  });
  // Both the shell's active list and paged Runs panel can hold prompt or
  // verification output. Remove the row even if the next GET stays offline.
  const lists: (readonly unknown[])[] = [projectId ? queryKeys.projectRuns(projectId) : ["project-runs"]];
  if (projectId) {
    client.removeQueries({ queryKey: queryKeys.taskRevision(projectId, taskId) });
    client.removeQueries({ queryKey: queryKeys.taskArtifacts(projectId, taskId) });
    client.removeQueries({ queryKey: queryKeys.budgetStatus(projectId, taskId) });
    lists.push(queryKeys.projectTasks(projectId), queryKeys.board(projectId), queryKeys.candidateTasks(projectId),
      queryKeys.needsAttention(projectId), [...queryKeys.roster(projectId), "model-availability"]);
  }
  for (const queryKey of lists) {
    void client.cancelQueries({ queryKey });
    // Offline reads can still show the last snapshot. Keep its timestamp
    // and error: setQueryData would turn an access failure into a success.
    for (const query of client.getQueryCache().findAll({ queryKey })) {
      if (query.state.data !== undefined) {
        query.setState({ data: withoutTask(query.state.data, taskId) });
      }
    }
    void client.invalidateQueries({ queryKey });
  }
}

// Most keys include the project. Task/run subqueries can carry private data
// without a project in the key; discard those when the owner cannot be proven.
const indirectProjectKeys = new Set([
  "task", "removed-task", "task-comments", "task-feedback", "task-children", "task-runs",
  "run", "run-evidence", "run-events", "task-deployments",
]);

export function forgetProjectData(client: QueryClient, projectId: string) {
  client.removeQueries({
    predicate: ({ queryKey, state }) => {
      if (queryKey.includes(projectId)) return true;
      if (!indirectProjectKeys.has(String(queryKey[0]))) return false;
      return !isRecord(state.data) || !state.data.project_id || state.data.project_id === projectId;
    },
  });
}

export function forgetProject(client: QueryClient, projectId: string) {
  forgetProjectData(client, projectId);
  const lists = { queryKey: queryKeys.projects };
  void client.cancelQueries(lists);
  client.removeQueries({ ...lists, type: "inactive" });
  // Removing an observed query alone would leave the editor's last result on screen.
  client.setQueriesData<{ id: string }[]>(lists, rows => rows?.filter(row => row.id !== projectId));
  void client.invalidateQueries(lists);
  void client.invalidateQueries({ queryKey: queryKeys.access });
  void client.invalidateQueries({ queryKey: queryKeys.needsAttention() });
}

/** Re-read privileges without allowing a submitted role or an event to grant access. */
export function refreshAccess(client: QueryClient) {
  const queryKey = queryKeys.access;
  void client.cancelQueries({ queryKey });
  client.setQueryData<{ principal: { read_only: boolean } }>(queryKey, previous =>
    previous && { ...previous, principal: { ...previous.principal, read_only: true } });
  void client.invalidateQueries({ queryKey });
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

    const teamEvent = event.type.startsWith("team.");
    if (teamEvent && (!KNOWN_EVENT_TYPES.has(event.type) || !event.project_id ||
        event.resource?.kind !== "team" || !event.resource.id)) return;

    // Several push observations can share one environment revision. Deployment
    // revisions are also independent of environment settings. These events
    // only refetch authoritative snapshots, so deduplicate them by event ID.
    const delivery = event.type.startsWith("environment.") || event.type.startsWith("checkout.sync_");
    // A run can emit several receipts, logs and recovery events at the same
    // revision. Their event IDs are independent of run status transitions.
    // STOP shares the cancellation's task revision; its receipt still requires a refresh.
    const key = !delivery && event.type !== "run.event" && event.type !== "task.stop_requested" && event.resource
      ? `${event.resource.kind}:${event.resource.id}` : null;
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
    if (teamEvent && projectId) {
      // Only a fresh directory can establish the caller's visible teams.
      // Deletion has no revision, and even the first GET can predate it.
      this.invalidate([...queryKeys.roster(projectId), "teams"], true);
      this.invalidate([...queryKeys.knowledge(projectId), "teams"], true);
      return;
    }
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
      case "comment.created":
      case "comment.updated":
      case "comment.deleted": {
        const { target_kind, target_id } = event.payload;
        if (projectId && target_kind === "task" && typeof target_id === "string" && target_id) {
          this.invalidate(queryKeys.taskComments(target_id), true);
        }
        break;
      }
      case "proof.confirmed":
      case "task.stop_requested": {
        const taskId = event.payload.task_id;
        if (!projectId || typeof taskId !== "string" || !taskId) break;
        // These receipts contain no authoritative board state or attention counts.
        // Refresh each active filter using its own query, including the first pending GET.
        if (event.type === "task.stop_requested") {
          if (resource?.kind !== "task" || resource.id !== taskId) break;
          this.patchTask(taskId, event);
          this.invalidate(queryKeys.projectRuns(projectId), true);
          this.invalidate(queryKeys.roster(projectId), true);
        } else {
          this.invalidate(queryKeys.task(taskId), true);
        }
        this.invalidate(queryKeys.taskFeedback(taskId), true);
        this.invalidate(queryKeys.taskRuns(taskId), true);
        this.invalidate(queryKeys.projectTasks(projectId), true);
        this.invalidate(queryKeys.board(projectId), true);
        this.invalidate(queryKeys.needsAttention(projectId), true);
        this.invalidate(queryKeys.metrics(projectId), true);
        break;
      }
      case "task.permanently_deleted":
      case "task.deleted": {
        const taskId =
          resource?.kind === "task"
            ? resource.id
            : typeof event.payload.task_id === "string"
              ? event.payload.task_id
              : null;
        if (taskId) {
          forgetTask(this.queryClient, projectId, taskId);
        } else if (projectId) {
          this.invalidate(queryKeys.projectTasks(projectId));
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
          this.invalidate(queryKeys.candidateTasks(projectId));
          this.invalidate(queryKeys.projectTasks(projectId));
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
          this.invalidate(queryKeys.needsAttention());
        }
        break;
      }
      case "run.created":
      case "run.status_changed":
      case "run.event": {
        const transition = event.type !== "run.event" || (event.actor.kind === "system" &&
          (event.payload.event_type === "merge.evidence_unverified" ||
           event.payload.event_type === "merge.evidence_verified" ||
           event.payload.event_type === "run.agent_released"));
        if (resource && resource.kind === "run") {
          this.patchRun(resource.id, event);
          this.refreshRun(resource.id, transition, event, revision);
        }
        if (transition && typeof event.payload.task_id === "string") {
          this.invalidate(queryKeys.taskRuns(event.payload.task_id), true);
        }
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.projectRuns(projectId), transition);
          if (transition) this.invalidate(queryKeys.roster(projectId), true);
          this.invalidate(queryKeys.needsAttention(projectId));
        }
        break;
      }
      case "review.decision": {
        const taskId = typeof event.payload.task_id === "string" ? event.payload.task_id : null;
        if (taskId) {
          this.invalidate(queryKeys.task(taskId));
          this.invalidate(queryKeys.taskFeedback(taskId));
          this.invalidate(queryKeys.taskRuns(taskId), true);
        }
        if (resource?.kind === "task") this.invalidate(queryKeys.task(resource.id));
        const runId = resource?.kind === "run" ? resource.id : event.payload.run_id;
        if (typeof runId === "string") {
          this.invalidate(queryKeys.run(runId));
          this.refreshRun(runId, true, event);
        }
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.projectRuns(projectId), true);
          this.invalidate(queryKeys.needsAttention(projectId));
        }
        break;
      }
      case "round.created":
      case "capture.evidence_missing":
      case "capture.evidence_restored":
      case "capture.created":
      case "capture.updated": {
        if (projectId) {
          this.invalidate(queryKeys.board(projectId));
          this.invalidate(queryKeys.projectTasks(projectId));
          this.invalidate(queryKeys.design(projectId));
          this.invalidate(queryKeys.designActivity(projectId));
          this.invalidate(queryKeys.needsAttention(projectId));
        }
        const taskId = resource?.kind === "task" ? resource.id : event.payload.task_id;
        if (typeof taskId === "string") this.invalidate(queryKeys.task(taskId));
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
      case "project.archived":
      case "project.restored": {
        const id = projectId ?? (resource?.kind === "project" ? resource.id : payloadProjectId);
        if (id && resource?.kind === "project" && resource.id === id && typeof revision === "number") {
          this.markProjectChange(id, revision, event.type);
        }
        this.invalidate(queryKeys.projects);
        if (event.type !== "project.updated") this.invalidate(queryKeys.access);
        break;
      }
      case "project.deleted":
      case "project.permanently_deleted": {
        const id = projectId ?? (resource?.kind === "project" ? resource.id : payloadProjectId);
        if (id) this.clearProject(id);
        else this.invalidate(queryKeys.projects);
        break;
      }
      case "membership.added":
      case "membership.updated":
      case "membership.removed": {
        const id = projectId ?? payloadProjectId;
        if (id) {
          this.invalidate(queryKeys.members(id));
          this.invalidate(queryKeys.roster(id), true);
        }
        const account = this.options.accountId ??
          this.queryClient.getQueryData<{ account: { id: string } }>(queryKeys.access)?.account.id;
        if (account && event.payload.account_id && account !== event.payload.account_id) break;
        if (id && event.type === "membership.removed") {
          this.clearProject(id);
          this.options.onMembershipRemoved?.(id, event);
        } else {
          this.invalidate(queryKeys.projects);
        }
        refreshAccess(this.queryClient);
        break;
      }
      case "token.revoked":
      case "token.rotated": {
        // Account stream listeners/runtime react to 401/stream close; clear auth-owned caches.
        this.invalidate(queryKeys.projects);
        refreshAccess(this.queryClient);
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
    forgetProject(this.queryClient, projectId);
  }

  /** Reconcile reads that may have missed a transition while the feed was
   * offline. A successful reconnect can resume without any replayed events. */
  resyncProject(projectId: string): void {
    const client = this.queryClient;
    const queries = client.getQueryCache().findAll({
      predicate: query => query.meta?.projectId === projectId ||
        (query.queryKey[0] !== "task-revision" && query.queryKey.includes(projectId)),
    });
    for (const query of queries) {
      const { queryKey, state, meta } = query;
      if (queryKey[0] === "run-events") {
        restartHistory(query);
        continue;
      }
      if (queryKey[0] === "task" && state.status === "success" && isRecord(state.data)) {
        query.setState({ data: { ...state.data, pendingTaskRevision: observedRevision(state.data) } });
      } else if (queryKey[0] === "run-evidence" && state.data !== undefined) {
        query.setState({ data: {
          pendingRunRevision: observedRunRevision(state.data),
          project_id: projectId, task_id: meta?.taskId,
        } });
      }
      if (state.data === undefined && state.fetchStatus !== "idle") {
        void query.cancel({ revert: true });
      }
    }
    const selected = new Set(queries);
    void client.invalidateQueries({ predicate: query => selected.has(query) });
  }

  private markProjectChange(id: string, revision: number, type: string) {
    type Row = { id: string; revision: number; pendingProjectRevision?: number };
    const client = this.queryClient;
    const lists = { queryKey: queryKeys.projects };
    const rows = client.getQueriesData<Row[]>(lists).flatMap(([, data]) => data ?? []);
    const current = rows.filter(row => row.id === id).sort((a, b) => b.revision - a.revision)[0];
    if (!current || revision <= current.revision) return;
    const pending = { ...current, pendingProjectRevision: revision };
    const destination = type === "project.archived" ? queryKeys.archivedProjects :
      type === "project.restored" ? queryKeys.projects : null;
    // Keep an open draft mounted while the old list empties and the destination loads.
    // Both copies carry the original revision; only a complete REST row can unlock edits.
    void client.cancelQueries(lists);
    for (const key of [queryKeys.projects, queryKeys.archivedProjects]) {
      const observed = client.getQueryCache().find({ queryKey: key, exact: true })?.isActive();
      client.setQueryData<Row[]>(key, previous => {
        if (previous?.some(row => row.id === id)) return previous.map(row => row.id === id ? pending : row);
        return key === destination && observed ? [...(previous ?? []), pending] : previous;
      });
    }
  }

  private rememberEvent(id: string): void {
    this.appliedEventIds.add(id);
    if (this.appliedEventIds.size > this.maxEventIds) {
      const first = this.appliedEventIds.values().next().value;
      if (first !== undefined) this.appliedEventIds.delete(first);
    }
  }

  private refreshRun(runId: string, transition: boolean, event: EventEnvelope, revision?: number): void {
    const key = queryKeys.runEvidence(runId);
    if (transition) {
      // A review decision has its own revision. Require a fresh GET in
      // that case too, without comparing decision and run revisions.
      this.queryClient.setQueryData(key, (snapshot: unknown): PendingRun => ({
        pendingRunRevision: Math.max(observedRunRevision(snapshot),
          typeof revision === "number" && Number.isSafeInteger(revision) ? revision : 0),
        task_id: typeof event.payload.task_id === "string" ? event.payload.task_id : undefined,
        project_id: event.project_id ?? undefined,
      }));
      const history = this.queryClient.getQueryCache().find({ queryKey: queryKeys.runEvents(runId), exact: true });
      if (history) restartHistory(history);
    }
    this.invalidate(key, transition);
    this.invalidate(queryKeys.runEvents(runId), transition);
  }

  private invalidate(queryKey: readonly unknown[], restartInitial = false): void {
    // TanStack reuses the first pending fetch on invalidation. After a
    // decision or transition, that response can predate the change.
    if (restartInitial) {
      void this.queryClient.cancelQueries({ queryKey, predicate: query => query.state.data === undefined });
    }
    void this.queryClient.invalidateQueries({ queryKey });
  }

  private patchTask(taskId: string, event: EventEnvelope): void {
    const key = queryKeys.task(taskId);
    const snapshot = this.queryClient.getQueryState(key);
    const task = snapshot?.data;
    const revision = event.resource?.revision;
    const project = event.project_id;
    if (project && taskRemoved(this.queryClient, project, taskId)) return;
    if (project && typeof revision === "number") {
      this.queryClient.setQueryData<number>(queryKeys.taskRevision(project, taskId),
        value => Math.max(value ?? 0, revision));
    }
    if (snapshot?.status !== "success" || !isRecord(task) || typeof task.revision !== "number" ||
        typeof revision !== "number" || (task.project_id && project && task.project_id !== project)) {
      this.invalidate(key, true);
      return;
    }
    if (revision <= task.revision) return;
    // The server intentionally omits descriptions, guidance and other fields
    // from the stream. Never pair an old form value with a new revision. A
    // subsequent status event cannot fill the gap while the GET is pending.
    const patch = taskPatchFromEvent(event);
    if (!patch || revision !== task.revision + 1 || taskSnapshotPending(task) || this.queryClient.getQueryState(key)?.isInvalidated) {
      this.queryClient.setQueryData(key, { ...task, pendingTaskRevision: Math.max(observedRevision(task), revision) });
      this.invalidate(key);
      return;
    }
    setPatchData(this.queryClient, key, event, patch);
  }

  private patchRun(runId: string, event: EventEnvelope): void {
    const key = queryKeys.run(runId);
    const run = this.queryClient.getQueryData(key);
    if (!isRecord(run)) return;
    const revision = event.resource?.revision;
    const status = event.payload.to_status ?? event.payload.status;
    if (event.type !== "run.status_changed" || typeof run.revision !== "number" ||
        revision !== run.revision + 1 || typeof status !== "string" ||
        !["starting", "running", "waiting_for_approval", "failed", "cancelled", "succeeded"].includes(status) ||
        this.queryClient.getQueryState(key)?.isInvalidated) {
      this.invalidate(key);
      return;
    }
    setPatchData(this.queryClient, key, event, { status });
  }
}

function taskPatchFromEvent(event: EventEnvelope): Record<string, unknown> | null {
  const { payload } = event;
  const patch: Record<string, unknown> = {};
  if (event.type === "task.status_changed") {
    const status = payload.to_status ?? payload.status;
    if (typeof status !== "string" || !status) return null;
    patch.status = status;
    if (typeof payload.reason === "string" && payload.reason.length > 0) {
      patch.needs_attention_reason = payload.reason;
    } else if (status === "running" || status === "ready") {
      patch.needs_attention_reason = undefined;
    }
    return patch;
  }
  if (event.type !== "task.updated") return null;
  // Earlier servers also emitted a single title without changed_fields.
  const fields = payload.changed_fields === undefined ? Object.keys(payload) : payload.changed_fields;
  if (!Array.isArray(fields) || !fields.length) return null;
  for (const field of fields) {
    if (field === "title" && typeof payload.title === "string") patch.title = payload.title;
    else if (field === "priority" && Number.isSafeInteger(payload.priority)) patch.priority = payload.priority;
    else if (field === "depends_on_task_ids" && Array.isArray(payload.depends_on_task_ids) &&
      payload.depends_on_task_ids.every(id => typeof id === "string")) {
      patch.depends_on_task_ids = payload.depends_on_task_ids;
    } else return null;
  }
  return patch;
}

function setPatchData(
  queryClient: QueryClient,
  key: readonly unknown[],
  event: EventEnvelope,
  patch: Record<string, unknown>,
): void {
  const existing = queryClient.getQueryData<unknown>(key);
  if (!isRecord(existing)) return;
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
