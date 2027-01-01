import { isProjectAttention, normalizeNeedsAttentionView, type NeedsAttentionResponse } from "../../lib/notifications/types";
import { mergeProjects } from "../../lib/events/projects";
import { checkProjectDeletion, checkTaskDeletion } from "./deletion";
import { requireResponseMatch } from "./errors";
import { checkDirectory } from "./roster";
import { checkCandidates, checkEnvironments, checkEnvironmentWrite, checkFreeze, checkPromotion } from "./candidates";
import {
  checkCancel, checkDeployments, checkEvents, checkProduction, checkProductionTarget,
  checkReceipt, checkRollback, checkTaskDeployments, checkTrigger,
} from "./deployments";
import type {
  CreateCandidateInput,
  CreateEnvironmentInput,
  EnvironmentCandidateView,
  EnvironmentDeploymentEventView,
  EnvironmentDeploymentView,
  EnvironmentView,
  ProductionDeployInput,
  ProductionTargetView,
  RollbackDeploymentInput,
  TaskDeploymentSummaryView,
  TriggerDeploymentInput,
  UpdateEnvironmentInput,
} from "./environments";
import {
  HubApiError,
  type AccountPreferencesView,
  type AgentExtPage,
  type AgentListQuery,
  type AgentRosterView,
  type ArtifactMetadataView,
  type ArtifactPreviewDescriptorView,
  type AuditReportPage,
  type AuditReportQuery,
  type AuditReportView,
  type AuditRequestPage,
  type AuditRequestQuery,
  type AuditRequestStartInput,
  type AuditRequestView,
  type AutonomyDecisionView,
  type AutonomyFeatureDecisionResponse,
  type AutonomyFeaturePage,
  type AutonomyProposalView,
  type AutonomyReportView,
  type AutonomyScheduleView,
  type AutonomySessionView,
  type BoardQueryParams,
  type BoardSnapshotView,
  type BoostListQuery,
  type BoostPage,
  type BoostView,
  type BudgetLimitsView,
  type BudgetStatusView,
  type CommentPage,
  type CommentView,
  type CreateAgentInput,
  type CreateAutonomyScheduleInput,
  type CreateBoostInput,
  type CreateCommentInput,
  type TemporaryAgentBoostListResponse,
  type TemporaryAgentBoostPreviewView,
  type TemporaryAgentBoostStartResponse,
  type TemporaryAgentBoostStopResponse,
  type CreateIntakeInput,
  type GoalIntakeResponse,
  type ProjectArtifactsQuery,
  type ArtifactPage,
  type CreateRemediationTasksInput,
  type CreateRemediationTasksResponse,
  type DismissFindingInput,
  type RestoreFindingInput,
  type CreateRoleInput,
  type CreateTaskInput,
  type CreateTeamInput,
  type DeleteProjectResponse,
  type DeleteTaskResponse,
  type PermanentDeleteProjectResponse,
  type PermanentDeleteTaskResponse,
  type HubApi,
  type GoalAcceptance,
  type HubApiErrorShape,
  type HubTransport,
  type HubTransportRequest,
  type HubTransportResponse,
  type NeedsAttentionResult,
  type KnowledgeDocumentView,
  type KnowledgeHistoryView,
  type KnowledgeLifecycleAction,
  type KnowledgeSearchQuery,
  type KnowledgeStatus,
  type KnowledgeVersionCompareView,
  type MembershipPage,
  type MembershipView,
  type ModelAvailabilityPauseView,
  type ModelAvailabilityView,
  type PreferencesCache,
  type PreferencesSnapshot,
  type ProjectMetricsQuery,
  type ProjectMetricsView,
  type ProjectPage,
  type ProjectScheduleView,
  type ProjectView,
  type ReadyWaitView,
  type PutProjectScheduleInput,
  type RoleDraftAssistantInput,
  type RoleDraftAssistantView,
  type RoleExtPage,
  type RoleListQuery,
  type RoleView,
  type RemediationChatView,
  type RunDetailView,
  type RunEventPage,
  type RunEventView,
  type RunPage,
  type RunStatus,
  type RunView,
  type SessionView,
  type SplitTaskRequest,
  type SplitTaskResponse,
  type TaskFeedbackView,
  type TaskCancelResponse,
  type TaskQueueResponse,
  type TaskView,
  type TeamPage,
  type TeamView,
  type UnblockRequest,
  type UpdateAgentInput,
  type UpdateAutonomyScheduleInput,
  type UpdateBudgetLimitsInput,
  type UpdateCommentInput,
  type UpdateKnowledgeInput,
  type UpdateProjectInput,
  type UpdateRetryGuidanceInput,
  type UpdateRoleInput,
  type UpdateTaskInput,
  type UpdateTeamInput,
  type UnblockResponse,
  type UpdatePreferencesRequest,
  type ReviewSubmitRequest,
  type ReviewSubmitResponse,
  type RunCancelResponse,
  type StopTaskResponse,
  type ConfirmProofResponse,
} from "./types";

function encodeQuery(query: HubTransportRequest["query"]): string {
  if (!query) return "";
  const params = new URLSearchParams();
  for (const [key, raw] of Object.entries(query)) {
    if (raw === undefined) continue;
    if (Array.isArray(raw)) {
      for (const value of raw) {
        params.append(key, value);
      }
    } else {
      params.append(key, String(raw));
    }
  }
  const encoded = params.toString();
  return encoded ? `?${encoded}` : "";
}

function errorFromResponse(response: HubTransportResponse): HubApiError {
  const body = response.body as { error?: Partial<HubApiErrorShape> } | null | undefined;
  const error = body && typeof body === "object" ? body.error : undefined;
  if (error && typeof error === "object") {
    return new HubApiError(response.status, error);
  }
  return new HubApiError(response.status, null);
}

async function send<T>(
  transport: HubTransport,
  request: Omit<HubTransportRequest, "method" | "path"> & {
    method: HubTransportRequest["method"];
    path: string;
  },
): Promise<{ data: T; response: HubTransportResponse }> {
  let response: HubTransportResponse;
  try {
    response = await transport(request);
  } catch (error) {
    if (error instanceof HubApiError) throw error;
    throw new HubApiError(0, {
      code: "network_error",
      message: error instanceof Error ? error.message : "Network request failed.",
      retryable: true,
    });
  }
  if (!response.ok && (response.status < 200 || response.status >= 300)) {
    throw errorFromResponse(response);
  }
  return { data: response.body as T, response };
}

async function collectPages<T>(
  transport: HubTransport,
  path: string,
  query: NonNullable<HubTransportRequest["query"]>,
  map: (body: unknown) => { items: T[]; has_more?: boolean; next_cursor?: string },
  complete = false,
): Promise<T[]> {
  const items: T[] = [];
  const seenCursors = new Set<string>();
  let cursor: string | undefined;
  for (;;) {
    const { data } = await send<unknown>(transport, {
      method: "GET",
      path,
      query: { ...query, ...(cursor ? { cursor } : {}) },
    });
    const page = map(data);
    if (complete) {
      requireResponseMatch(Array.isArray(page?.items) && typeof page.has_more === "boolean" &&
        (page.has_more ? typeof page.next_cursor === "string" && !!page.next_cursor.trim() &&
          page.items.length > 0 : !page.next_cursor));
    }
    items.push(...page.items);
    if (!page.has_more) break;
    if (!page.next_cursor || seenCursors.has(page.next_cursor)) {
      // Incomplete lists cannot establish which actions are available.
      if (complete) {
        throw new HubApiError(502, {
          code: "invalid_server_response",
          message: "Incomplete list.",
        });
      }
      break;
    }
    seenCursors.add(page.next_cursor);
    cursor = page.next_cursor;
  }
  return items;
}

/**
 * Creates the wire-accurate Hub API client over an injectable transport. The shell supplies
 * authentication (session cookie/CSRF header or bearer token) inside the transport, so this
 * module never handles raw credentials.
 */
export function createHubApi(transport: HubTransport): HubApi {
  async function submit<T>(projectId: string, route: "tasks" | "intake", body: CreateTaskInput | CreateIntakeInput,
    key?: string, replay = false): Promise<T> {
    if (replay) requireResponseMatch(!!key?.trim());
    const { data, response } = await send<T>(transport, {
      method: "POST",
      path: `/api/v1/projects/${encodeURIComponent(projectId)}/${route}${replay ? "/replay" : ""}`,
      body,
      ...(key ? { idempotencyKey: key } : {}),
    });
    if (key) requireResponseMatch(response.status === (route === "tasks" ? 200 : 201));
    return data;
  }
  const listArchivedProjects = () => collectPages<ProjectView>(
    transport,
    "/api/v1/projects",
    { limit: 200, status: "archived" },
    (body) => body as ProjectPage,
    true,
  );
  return {
    async getSession(): Promise<SessionView> {
      const { data } = await send<SessionView>(transport, {
        method: "GET",
        path: "/api/v1/auth/session",
      });
      return data;
    },

    listArchivedProjects,
    async listProjects(scope): Promise<ProjectView[]> {
      const [active, archived] = await Promise.all([
        collectPages<ProjectView>(
          transport,
          "/api/v1/projects",
          { limit: 200 },
          (body) => body as ProjectPage,
          true,
        ),
        scope === "active" ? [] : listArchivedProjects(),
      ]);
      return mergeProjects(active, archived);
    },

    async createProject(input): Promise<ProjectView> {
      const { data } = await send<ProjectView>(transport, {
        method: "POST",
        path: "/api/v1/projects",
        body: input,
      });
      return data;
    },

    async updateProject(projectId, input: UpdateProjectInput): Promise<ProjectView> {
      const { data } = await send<ProjectView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}`,
        body: input,
      });
      return data;
    },

    async archiveProject(projectId, expectedRevision): Promise<ProjectView> {
      const { data } = await send<ProjectView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/archive`,
        body: { expected_revision: expectedRevision },
      });
      return data;
    },

    async restoreProject(projectId, expectedRevision): Promise<ProjectView> {
      const { data } = await send<ProjectView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/restore`,
        body: { expected_revision: expectedRevision },
      });
      return data;
    },

    async deleteProject(projectId, expectedRevision): Promise<DeleteProjectResponse> {
      const { data } = await send<DeleteProjectResponse>(transport, {
        method: "DELETE",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}`,
        ifMatch: `W/"${expectedRevision}"`,
      });
      return checkProjectDeletion(data, projectId);
    },

    async permanentlyDeleteProject(projectId, input): Promise<PermanentDeleteProjectResponse> {
      const { data } = await send<PermanentDeleteProjectResponse>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/permanent-delete`,
        body: input,
      });
      return data;
    },

    async getBoard(projectId, query: BoardQueryParams): Promise<BoardSnapshotView> {
      const { data } = await send<BoardSnapshotView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/board`,
        query: {
          tab: query.tab,
          q: query.q,
          priority: query.priority,
          team_id: query.team_id,
          expanded: query.expanded,
          include_cancelled: query.include_cancelled,
          limit: query.limit,
          cursor: query.cursor,
        },
      });
      const counts = data?.counts;
      const isCount = (value: number) => Number.isSafeInteger(value) && value >= 0;
      if (data?.project_id !== projectId || !Array.isArray(data.items) || !counts ||
          ![counts.queued, counts.in_progress, counts.failed, counts.done, counts.cancelled, counts.total].every(isCount) ||
          (counts.backlog !== undefined && !isCount(counts.backlog))) {
        throw new HubApiError(502, {
          code: "invalid_server_response",
          message: "Invalid board snapshot for the selected project.",
        });
      }
      return data;
    },

    async getNeedsAttention(projectId: string): Promise<NeedsAttentionResult> {
      const { data } = await send<NeedsAttentionResponse>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/needs-attention`,
      });
      if (!isProjectAttention(data, projectId)) {
        throw new HubApiError(502, {
          code: "invalid_server_response",
          message: "Invalid needs-attention snapshot for the selected project.",
        });
      }
      return normalizeNeedsAttentionView(data);
    },

    createTask: (project, input, key) => submit<TaskView>(project, "tasks", input, key),
    createIntake: (project, input, key) => submit<GoalIntakeResponse>(project, "intake", input, key),
    replayTask: (project, input, key) => submit<TaskView>(project, "tasks", input, key, true),
    replayIntake: (project, input, key) => submit<GoalIntakeResponse>(project, "intake", input, key, true),

    async listProjectArtifacts(
      projectId,
      query?: ProjectArtifactsQuery,
    ): Promise<ArtifactPage> {
      const { data } = await send<ArtifactPage>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/artifacts`,
        query: query
          ? {
              task_id: query.task_id,
              run_id: query.run_id,
              kind: query.kind,
              limit: query.limit,
              cursor: query.cursor,
              include_deleted: query.include_deleted,
            }
          : undefined,
      });
      return data;
    },

    async listProjectTasks(projectId, status): Promise<TaskView[]> {
      return collectPages<TaskView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/tasks`,
        { limit: 200, ...(status ? { status } : {}) },
        (body) => body as { items: TaskView[]; has_more?: boolean; next_cursor?: string },
        true,
      );
    },

    async getTask(taskId): Promise<TaskView> {
      const { data } = await send<TaskView>(transport, {
        method: "GET",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}`,
      });
      return data;
    },

    async updateTask(taskId, input: UpdateTaskInput): Promise<TaskView> {
      const { data } = await send<TaskView>(transport, {
        method: "PATCH",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}`,
        body: input,
      });
      return data;
    },

    async updateRetryGuidance(taskId, input: UpdateRetryGuidanceInput): Promise<TaskView> {
      const { data } = await send<{ task: TaskView }>(transport, {
        method: "PATCH",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/feedback`,
        body: input,
      });
      return data.task;
    },

    async deleteTask(taskId, expectedRevision): Promise<DeleteTaskResponse> {
      const { data } = await send<DeleteTaskResponse>(transport, {
        method: "DELETE",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}`,
        ifMatch: `W/"${expectedRevision}"`,
      });
      return checkTaskDeletion(data, taskId);
    },

    async permanentlyDeleteTask(taskId, input): Promise<PermanentDeleteTaskResponse> {
      const { data } = await send<PermanentDeleteTaskResponse>(transport, {
        method: "POST",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/permanent-delete`,
        body: input,
      });
      return data;
    },

    async getTaskFeedback(taskId): Promise<TaskFeedbackView> {
      const { data } = await send<TaskFeedbackView>(transport, {
        method: "GET",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/feedback`,
        query: { limit: 50 },
      });
      return data;
    },

    async openRemediationChat(
      projectId,
      taskId,
      input?: { new?: boolean },
    ): Promise<RemediationChatView> {
      const { data } = await send<RemediationChatView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}/remediation-chat`,
        body: input ?? {},
      });
      return data;
    },

    async getRemediationChat(
      projectId,
      taskId,
      chatId,
    ): Promise<RemediationChatView> {
      const { data } = await send<RemediationChatView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}/remediation-chat/${encodeURIComponent(chatId)}`,
      });
      return data;
    },

    async sendRemediationChatMessage(
      projectId,
      taskId,
      chatId,
      message,
    ): Promise<RemediationChatView> {
      const { data } = await send<RemediationChatView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}/remediation-chat/${encodeURIComponent(chatId)}/messages`,
        body: { message },
      });
      return data;
    },

    async closeRemediationChat(
      projectId,
      taskId,
      chatId,
    ): Promise<RemediationChatView> {
      const { data } = await send<RemediationChatView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}/remediation-chat/${encodeURIComponent(chatId)}/close`,
      });
      return data;
    },

    async listTaskComments(taskId): Promise<CommentView[]> {
      return collectPages<CommentView>(
        transport,
        `/api/v1/tasks/${encodeURIComponent(taskId)}/comments`,
        { limit: 50 },
        (body) => body as CommentPage,
      );
    },

    async createTaskComment(taskId, input: CreateCommentInput): Promise<CommentView> {
      const { data } = await send<CommentView>(transport, {
        method: "POST",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/comments`,
        body: {
          body: input.body,
          ...(input.parent_id ? { parent_id: input.parent_id } : {}),
        },
      });
      return data;
    },

    async updateComment(commentId, input: UpdateCommentInput): Promise<CommentView> {
      const { data } = await send<CommentView>(transport, {
        method: "PATCH",
        path: `/api/v1/comments/${encodeURIComponent(commentId)}`,
        body: { body: input.body },
      });
      return data;
    },

    async deleteComment(commentId): Promise<CommentView> {
      const { data } = await send<CommentView>(transport, {
        method: "DELETE",
        path: `/api/v1/comments/${encodeURIComponent(commentId)}`,
      });
      return data;
    },

    async listTaskRuns(taskId): Promise<RunView[]> {
      return collectPages<RunView>(
        transport,
        `/api/v1/tasks/${encodeURIComponent(taskId)}/runs`,
        { limit: 50 },
        (body) => body as RunPage,
        true,
      );
    },

    async getRunDetail(runId): Promise<RunDetailView> {
      const { data } = await send<RunDetailView>(transport, {
        method: "GET",
        path: `/api/v1/runs/${encodeURIComponent(runId)}`,
      });
      return data;
    },

    async listRunEvents(runId): Promise<RunEventView[]> {
      return collectPages<RunEventView>(
        transport,
        `/api/v1/runs/${encodeURIComponent(runId)}/events`,
        { limit: 50 },
        (body) => body as RunEventPage,
        true,
      );
    },

    async queueTask(taskId, expectedRevision): Promise<TaskQueueResponse> {
      const { data } = await send<TaskQueueResponse>(transport, {
        method: "POST",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/queue`,
        body: { expected_revision: expectedRevision },
      });
      return data;
    },

    async stopTask(taskId, input) {
      const { data, response } = await send<StopTaskResponse>(transport, {
        method: "POST", path: `/api/v1/tasks/${encodeURIComponent(taskId)}/stop`,
        body: input, ifMatch: `W/"${input.expected_revision}"`,
      });
      const tag = response.etag ?? response.headers?.etag;
      requireResponseMatch(response.ok && response.status === 200 &&
        (tag === undefined || tag === `W/"${data?.task?.revision}"`));
      return data;
    },

    async confirmProof(taskId, input) {
      const { data, response } = await send<ConfirmProofResponse>(transport, {
        method: "POST", path: `/api/v1/tasks/${encodeURIComponent(taskId)}/confirm`, body: input,
      });
      requireResponseMatch(response.ok && response.status === 200);
      return data;
    },

    async cancelTask(taskId, input): Promise<TaskCancelResponse> {
      const { data } = await send<TaskCancelResponse>(transport, {
        method: "POST",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/cancel`,
        body: input,
      });
      return data;
    },

    async unblockTask(taskId, input: UnblockRequest): Promise<UnblockResponse> {
      const { data } = await send<UnblockResponse>(transport, {
        method: "POST",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/unblock`,
        body: input,
      });
      return data;
    },

    async splitTask(taskId, input: SplitTaskRequest): Promise<SplitTaskResponse> {
      const { data } = await send<SplitTaskResponse>(transport, {
        method: "POST",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/split`,
        body: input,
      });
      return data;
    },

    async submitReview(runId, input: ReviewSubmitRequest, expectedRevision): Promise<ReviewSubmitResponse> {
      const { data } = await send<ReviewSubmitResponse>(transport, {
        method: "POST",
        path: `/api/v1/runs/${encodeURIComponent(runId)}/review`,
        ifMatch: `W/"${expectedRevision}"`,
        body: input,
      });
      return data;
    },

    async cancelRun(runId, reason, expectedRevision): Promise<RunCancelResponse> {
      const { data } = await send<RunCancelResponse>(transport, {
        method: "POST",
        path: `/api/v1/runs/${encodeURIComponent(runId)}/cancel`,
        ifMatch: `W/"${expectedRevision}"`,
        body: reason ? { reason } : {},
      });
      return data;
    },

    async listKnowledge(projectId, statuses: KnowledgeStatus[]): Promise<KnowledgeDocumentView[]> {
      return collectPages<KnowledgeDocumentView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge`,
        { limit: 200, status: statuses },
        (body) => body as { items: KnowledgeDocumentView[]; has_more?: boolean; next_cursor?: string },
      );
    },

    async searchKnowledge(
      projectId,
      query: KnowledgeSearchQuery,
    ): Promise<KnowledgeDocumentView[]> {
      return collectPages<KnowledgeDocumentView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/search`,
        {
          limit: query.limit ?? 200,
          ...(query.q ? { q: query.q } : {}),
          ...(query.status && query.status.length > 0 ? { status: query.status } : {}),
          ...(query.scope ? { scope: query.scope } : {}),
          ...(query.role_key ? { role_key: query.role_key } : {}),
          ...(query.pinned !== undefined ? { pinned: query.pinned } : {}),
          ...(query.review_after ? { review_after: query.review_after } : {}),
          ...(query.include_archived !== undefined
            ? { include_archived: query.include_archived }
            : {}),
          ...(query.cursor ? { cursor: query.cursor } : {}),
        },
        (body) => body as { items: KnowledgeDocumentView[]; has_more?: boolean; next_cursor?: string },
      );
    },

    async updateKnowledge(
      projectId,
      documentId,
      input: UpdateKnowledgeInput,
    ): Promise<KnowledgeDocumentView> {
      const { data } = await send<KnowledgeDocumentView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(documentId)}`,
        body: input,
      });
      return data;
    },

    async knowledgeLifecycleAction(
      projectId,
      documentId,
      action: KnowledgeLifecycleAction,
      expectedRevision?: number,
    ): Promise<KnowledgeDocumentView> {
      const { data } = await send<KnowledgeDocumentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(documentId)}/${action}`,
        body: expectedRevision !== undefined ? { expected_revision: expectedRevision } : {},
      });
      return data;
    },

    async supersedeKnowledge(
      projectId,
      documentId,
      input,
    ): Promise<KnowledgeDocumentView> {
      const { data } = await send<KnowledgeDocumentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(documentId)}/supersede`,
        body: input,
      });
      return data;
    },

    async compareKnowledge(
      projectId,
      documentId,
      params,
    ): Promise<KnowledgeVersionCompareView> {
      const { data } = await send<KnowledgeVersionCompareView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(documentId)}/compare`,
        query: {
          ...(params?.from ? { from: params.from } : {}),
          ...(params?.to ? { to: params.to } : {}),
        },
      });
      return data;
    },

    async getKnowledgeHistory(projectId, documentId): Promise<KnowledgeHistoryView> {
      const { data } = await send<KnowledgeHistoryView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(documentId)}/history`,
      });
      return data;
    },

    async proposeKnowledge(projectId, input): Promise<KnowledgeDocumentView> {
      const { data } = await send<KnowledgeDocumentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/proposals`,
        body: input,
      });
      return data;
    },

    async approveKnowledge(projectId, documentId, expectedRevision, note): Promise<KnowledgeDocumentView> {
      const { data } = await send<KnowledgeDocumentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(documentId)}/approve`,
        body: { expected_revision: expectedRevision, ...(note ? { note } : {}) },
      });
      return data;
    },

    async rejectKnowledge(projectId, documentId, expectedRevision, note): Promise<KnowledgeDocumentView> {
      const { data } = await send<KnowledgeDocumentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/knowledge/${encodeURIComponent(documentId)}/reject`,
        body: { expected_revision: expectedRevision, ...(note ? { note } : {}) },
      });
      return data;
    },

    async listTeams(projectId): Promise<TeamView[]> {
      return checkDirectory(projectId, await collectPages<TeamView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/teams`,
        { limit: 200 },
        (body) => body as TeamPage,
        true,
      ));
    },

    async getTeam(projectId, teamId): Promise<TeamView> {
      const { data } = await send<TeamView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/teams/${encodeURIComponent(teamId)}`,
      });
      return data;
    },

    async createTeam(projectId, input: CreateTeamInput): Promise<TeamView> {
      const { data } = await send<TeamView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/teams`,
        body: input,
      });
      return data;
    },

    async updateTeam(projectId, teamId, input: UpdateTeamInput): Promise<TeamView> {
      const { data } = await send<TeamView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/teams/${encodeURIComponent(teamId)}`,
        body: input,
      });
      return data;
    },

    async deleteTeam(projectId, teamId, confirmation?: string): Promise<void> {
      await send<null>(transport, {
        method: "DELETE",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/teams/${encodeURIComponent(teamId)}`,
        ...(confirmation ? { body: { confirmation } } : {}),
      });
    },

    async archiveTeam(projectId, teamId): Promise<TeamView> {
      const { data } = await send<TeamView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/teams/${encodeURIComponent(teamId)}/archive`,
        body: {},
      });
      return data;
    },

    async restoreTeam(projectId, teamId): Promise<TeamView> {
      const { data } = await send<TeamView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/teams/${encodeURIComponent(teamId)}/restore`,
        body: {},
      });
      return data;
    },

    async makeDefaultTeam(projectId, teamId): Promise<TeamView> {
      const { data } = await send<TeamView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/teams/${encodeURIComponent(teamId)}/make-default`,
        body: {},
      });
      return data;
    },

    async draftRoleAssistant(
      projectId,
      input: RoleDraftAssistantInput,
    ): Promise<RoleDraftAssistantView> {
      const { data } = await send<RoleDraftAssistantView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/roles/draft-assistant`,
        body: {
          ...(input.name ? { name: input.name } : {}),
          ...(input.key ? { key: input.key } : {}),
          ...(input.brief ? { brief: input.brief } : {}),
          ...(input.team_id ? { team_id: input.team_id } : {}),
        },
      });
      return data;
    },

    async listRoles(projectId, query?: RoleListQuery): Promise<RoleView[]> {
      return checkDirectory(projectId, await collectPages<RoleView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/roles`,
        {
          limit: query?.limit ?? 200,
          ...(query?.teamId ?? query?.team_id
            ? { team_id: query.teamId ?? query.team_id }
            : {}),
          ...(query?.scope ? { scope: query.scope } : {}),
          ...(query?.roleKey ?? query?.role_key
            ? { role_key: query.roleKey ?? query.role_key }
            : {}),
          ...(query?.cursor ? { cursor: query.cursor } : {}),
        },
        (body) => body as RoleExtPage,
        true,
      ));
    },

    async createRole(projectId, input: CreateRoleInput): Promise<RoleView> {
      const { data } = await send<RoleView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/roles`,
        body: input,
      });
      return data;
    },

    async updateRole(projectId, roleId, input: UpdateRoleInput): Promise<RoleView> {
      const { data } = await send<RoleView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/roles/${encodeURIComponent(roleId)}`,
        body: input,
      });
      return data;
    },

    async listAgents(projectId, query?: AgentListQuery): Promise<AgentRosterView[]> {
      return checkDirectory(projectId, await collectPages<AgentRosterView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/agents`,
        {
          limit: query?.limit ?? 200,
          ...(query?.teamId ?? query?.team_id
            ? { team_id: query.teamId ?? query.team_id }
            : {}),
          ...(query?.roleKey ?? query?.role_key
            ? { role_key: query.roleKey ?? query.role_key }
            : {}),
          ...(query?.status ? { status: query.status } : {}),
          ...(query?.cursor ? { cursor: query.cursor } : {}),
        },
        (body) => body as AgentExtPage,
        true,
      ));
    },

    async listModelAvailability(
      projectId,
      includeResolved?: boolean,
    ): Promise<ModelAvailabilityPauseView[]> {
      const { data } = await send<ModelAvailabilityView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/model-availability`,
        ...(includeResolved ? { query: { include_resolved: true } } : {}),
      });
      if (data?.project_id !== projectId || !Array.isArray(data.items) || data.items.some(item =>
        item?.project_id !== projectId || typeof item.id !== "string" ||
        typeof item.role_key !== "string" || typeof item.worker_name !== "string" ||
        typeof item.reason !== "string" || !["active", "resolved"].includes(item.status)
      )) {
        throw new HubApiError(502, {
          code: "invalid_server_response",
          message: "Model availability response is malformed.",
        });
      }
      return data.items;
    },

    async createAgent(projectId, input: CreateAgentInput): Promise<AgentRosterView> {
      const { data } = await send<AgentRosterView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/agents`,
        body: input,
      });
      return data;
    },

    async updateAgent(projectId, agentId, input: UpdateAgentInput): Promise<AgentRosterView> {
      const { data } = await send<AgentRosterView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/agents/${encodeURIComponent(agentId)}`,
        body: input,
      });
      return data;
    },

    async deleteAgent(projectId, agentId): Promise<void> {
      const { response } = await send<null>(transport, {
        method: "DELETE",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/agents/${encodeURIComponent(agentId)}`,
      });
      requireResponseMatch(response.status === 204);
    },

    async getQuota(projectId) {
      return (await send<import("./settings/quota").QuotaView>(transport, {
        method: "GET", path: `/api/v1/projects/${encodeURIComponent(projectId)}/quota`,
      })).data;
    },
    async saveQuota(projectId, input) {
      await send<null>(transport, {
        method: "POST", path: `/api/v1/projects/${encodeURIComponent(projectId)}/quota`, body: input,
      });
    },
    async getBudgets(projectId): Promise<BudgetLimitsView> {
      const { data } = await send<BudgetLimitsView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/budgets`,
      });
      return data;
    },

    async getBudgetStatus(projectId, taskId): Promise<BudgetStatusView> {
      const { data } = await send<BudgetStatusView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/budgets/status`,
        ...(taskId ? { query: { task_id: taskId } } : {}),
      });
      return data;
    },

    async putBudgets(projectId, input: UpdateBudgetLimitsInput): Promise<BudgetLimitsView> {
      const { data } = await send<BudgetLimitsView>(transport, {
        method: "PUT",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/budgets`,
        body: input,
      });
      return data;
    },

    async listBoosts(projectId, query?: BoostListQuery): Promise<BoostView[]> {
      return collectPages<BoostView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/boosts`,
        {
          limit: query?.limit ?? 200,
          ...(query?.status ? { status: query.status } : {}),
          ...(query?.cursor ? { cursor: query.cursor } : {}),
        },
        (body) => body as BoostPage,
      );
    },

    async getBoost(projectId, boostId): Promise<BoostView> {
      const { data } = await send<BoostView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/boosts/${encodeURIComponent(boostId)}`,
      });
      return data;
    },

    async createBoost(projectId, input: CreateBoostInput): Promise<BoostView> {
      const { data } = await send<BoostView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/boosts`,
        body: input,
      });
      return data;
    },

    async revokeBoost(projectId, boostId, reason: string): Promise<BoostView> {
      const { data } = await send<BoostView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/boosts/${encodeURIComponent(boostId)}/revoke`,
        body: { reason },
      });
      return data;
    },

    async listTemporaryAgentBoosts(projectId) {
      const { data } = await send<TemporaryAgentBoostListResponse>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/temporary-agent-boosts`,
      });
      return data;
    },

    async previewTemporaryAgentBoost(projectId, input) {
      const { data } = await send<TemporaryAgentBoostPreviewView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/temporary-agent-boosts/preview`,
        body: input,
      });
      return data;
    },

    async startTemporaryAgentBoost(projectId, input) {
      const { data } = await send<TemporaryAgentBoostStartResponse>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/temporary-agent-boosts`,
        body: input,
      });
      return data;
    },

    async stopAllTemporaryAgentBoosts(projectId) {
      const { data } = await send<TemporaryAgentBoostStopResponse>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/temporary-agent-boosts/stop-all`,
        body: {},
      });
      return data;
    },

    async getSchedule(projectId): Promise<ProjectScheduleView> {
      const { data } = await send<ProjectScheduleView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/schedule`,
      });
      return data;
    },

    async putSchedule(
      projectId,
      input: PutProjectScheduleInput,
    ): Promise<ProjectScheduleView> {
      const { data } = await send<ProjectScheduleView>(transport, {
        method: "PUT",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/schedule`,
        body: input,
      });
      return data;
    },

    async getReadyWait(projectId): Promise<ReadyWaitView> {
      const { data } = await send<ReadyWaitView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/supervisor/ready-wait`,
      });
      if (data?.project_id !== projectId || (data.hold != null &&
        (!Number.isSafeInteger(data.hold.ready_count) || data.hold.ready_count < 0 ||
          !["deadline", "preview_only", "preview_paused", "working_hours"].includes(data.hold.reason)))) {
        throw new HubApiError(502, {
          code: "invalid_server_response", message: "Invalid queue status for the selected project.",
        });
      }
      return data;
    },

    async resumeProjectQueue(projectId, revision, deadline) {
      const { data } = await send<{
        project_id: string; revision: number; state: string; deadline_at: string;
        only_task_id?: string; only_generation_job_id?: string;
      }>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/loop/resume`,
        body: { expected_revision: revision, resume_all_tasks: true, deadline_at: deadline },
      });
      if (data?.project_id !== projectId || data.state !== "active" || data.revision !== revision + 1 ||
          data.only_task_id != null || data.only_generation_job_id != null ||
          Date.parse(data.deadline_at) !== Date.parse(deadline)) {
        throw new HubApiError(502, {
          code: "invalid_server_response", message: "The project queue could not be confirmed.",
        });
      }
    },

    async listAutonomySchedules(projectId, query): Promise<AutonomyScheduleView[]> {
      const { data } = await send<{ items: AutonomyScheduleView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/schedules`,
        query: {
          ...(query?.state ? { state: query.state } : {}),
          ...(query?.cadence ? { cadence: query.cadence } : {}),
        },
      });
      return data.items ?? [];
    },

    async createAutonomySchedule(
      projectId,
      input: CreateAutonomyScheduleInput,
    ): Promise<AutonomyScheduleView> {
      const { data } = await send<AutonomyScheduleView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/schedules`,
        body: input,
      });
      return data;
    },

    async getAutonomySchedule(projectId, scheduleId): Promise<AutonomyScheduleView> {
      const { data } = await send<AutonomyScheduleView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/schedules/${encodeURIComponent(scheduleId)}`,
      });
      return data;
    },

    async updateAutonomySchedule(
      projectId,
      scheduleId,
      input: UpdateAutonomyScheduleInput,
    ): Promise<AutonomyScheduleView> {
      const { data } = await send<AutonomyScheduleView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/schedules/${encodeURIComponent(scheduleId)}`,
        body: input,
      });
      return data;
    },

    async autonomyScheduleAction(projectId, scheduleId, action, expectedRevision) {
      const { data } = await send<AutonomyScheduleView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/schedules/${encodeURIComponent(scheduleId)}/${action}`,
        body: expectedRevision !== undefined ? { expected_revision: expectedRevision } : {},
      });
      return data;
    },

    async listAutonomySessions(projectId, query): Promise<AutonomySessionView[]> {
      const { data } = await send<{ items: AutonomySessionView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions`,
        query: {
          ...(query?.schedule_id ? { schedule_id: query.schedule_id } : {}),
          ...(query?.state ? { state: query.state } : {}),
          ...(query?.limit ? { limit: query.limit } : {}),
        },
      });
      return data.items ?? [];
    },

    async getAutonomySession(projectId, sessionId): Promise<AutonomySessionView> {
      const { data } = await send<AutonomySessionView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions/${encodeURIComponent(sessionId)}`,
      });
      return data;
    },

    async stopAutonomySession(projectId, sessionId, detail?): Promise<AutonomySessionView> {
      const { data } = await send<AutonomySessionView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions/${encodeURIComponent(sessionId)}/stop`,
        body: detail ? { detail } : {},
      });
      return data;
    },

    async getAutonomyReport(projectId, sessionId, version?): Promise<AutonomyReportView> {
      const { data } = await send<AutonomyReportView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions/${encodeURIComponent(sessionId)}/report`,
        ...(version !== undefined ? { query: { version } } : {}),
      });
      return data;
    },

    async markAutonomyReportReviewed(projectId, sessionId, note?, expectedVersion?): Promise<AutonomyReportView> {
      const { data } = await send<AutonomyReportView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions/${encodeURIComponent(sessionId)}/report/reviewed`,
        body: {
          ...(note ? { note } : {}),
          ...(expectedVersion !== undefined ? { expected_version: expectedVersion } : {}),
        },
      });
      return data;
    },

    async regenerateAutonomyReport(projectId, sessionId): Promise<AutonomyReportView> {
      const { data } = await send<AutonomyReportView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions/${encodeURIComponent(sessionId)}/report/regenerate`,
        body: {},
      });
      return data;
    },

    async listAutonomySessionFeatures(projectId, sessionId, cursor?): Promise<AutonomyFeaturePage> {
      const { data } = await send<AutonomyFeaturePage>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions/${encodeURIComponent(sessionId)}/features`,
        ...(cursor !== undefined ? { query: { cursor } } : {}),
      });
      return data;
    },

    async decideAutonomyFeature(projectId, sessionId, taskId, input): Promise<AutonomyFeatureDecisionResponse> {
      const { data } = await send<AutonomyFeatureDecisionResponse>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/sessions/${encodeURIComponent(sessionId)}/features/${encodeURIComponent(taskId)}/decision`,
        body: input,
      });
      return data;
    },

    async listAutonomyProposals(projectId, query): Promise<AutonomyProposalView[]> {
      const { data } = await send<{ items: AutonomyProposalView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/proposals`,
        query: {
          ...(query?.session_id ? { session_id: query.session_id } : {}),
          ...(query?.state ? { state: query.state } : {}),
        },
      });
      return data.items ?? [];
    },

    async getAutonomyProposal(projectId, proposalId): Promise<AutonomyProposalView> {
      const { data } = await send<AutonomyProposalView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/proposals/${encodeURIComponent(proposalId)}`,
      });
      return data;
    },

    async approveAutonomyProposal(projectId, proposalId): Promise<AutonomyProposalView> {
      const { data } = await send<AutonomyProposalView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/proposals/${encodeURIComponent(proposalId)}/approve`,
        body: {},
      });
      return data;
    },

    async rejectAutonomyProposal(projectId, proposalId, feedback): Promise<AutonomyProposalView> {
      const { data } = await send<AutonomyProposalView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/proposals/${encodeURIComponent(proposalId)}/reject`,
        body: { feedback },
      });
      return data;
    },

    async listAutonomyDecisions(projectId): Promise<AutonomyDecisionView[]> {
      const { data } = await send<{ items: AutonomyDecisionView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/autonomy/decisions`,
      });
      return data.items ?? [];
    },

    async listAuditReports(projectId, query?: AuditReportQuery): Promise<AuditReportView[]> {
      return collectPages<AuditReportView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/audit-reports`,
        {
          limit: query?.limit ?? 200,
          ...(query?.cursor ? { cursor: query.cursor } : {}),
          ...(query?.task_id ? { task_id: query.task_id } : {}),
          ...(query?.run_id ? { run_id: query.run_id } : {}),
          ...(query?.severity && query.severity.length > 0
            ? { severity: query.severity }
            : {}),
          ...(query?.created_after ? { created_after: query.created_after } : {}),
          ...(query?.created_before ? { created_before: query.created_before } : {}),
        },
        (body) => body as AuditReportPage,
      );
    },

    async listAuditRequests(projectId, query?: AuditRequestQuery): Promise<AuditRequestView[]> {
      return collectPages<AuditRequestView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/audit-requests`,
        {
          limit: query?.limit ?? 200,
          ...(query?.cursor ? { cursor: query.cursor } : {}),
        },
        (body) => body as AuditRequestPage,
      );
    },

    async createAuditRequest(
      projectId,
      input: AuditRequestStartInput,
    ): Promise<AuditRequestView> {
      const { data } = await send<AuditRequestView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/audit-requests`,
        body: input,
      });
      return data;
    },

    async getAuditReport(reportId): Promise<AuditReportView> {
      const { data } = await send<AuditReportView>(transport, {
        method: "GET",
        path: `/api/v1/audit-reports/${encodeURIComponent(reportId)}`,
      });
      return data;
    },

    async createRemediationTasks(
      reportId,
      input: CreateRemediationTasksInput,
    ): Promise<CreateRemediationTasksResponse> {
      const { data } = await send<CreateRemediationTasksResponse>(transport, {
        method: "POST",
        path: `/api/v1/audit-reports/${encodeURIComponent(reportId)}/remediation-tasks`,
        body: input,
      });
      return data;
    },

    async dismissAuditFinding(
      reportId,
      findingKey,
      input: DismissFindingInput,
    ): Promise<AuditReportView> {
      const { data } = await send<AuditReportView>(transport, {
        method: "POST",
        path: `/api/v1/audit-reports/${encodeURIComponent(reportId)}/findings/${encodeURIComponent(findingKey)}/dismiss`,
        body: input,
      });
      return data;
    },

    async restoreAuditFinding(
      reportId,
      findingKey,
      input?: RestoreFindingInput,
    ): Promise<AuditReportView> {
      const { data } = await send<AuditReportView>(transport, {
        method: "POST",
        path: `/api/v1/audit-reports/${encodeURIComponent(reportId)}/findings/${encodeURIComponent(findingKey)}/restore`,
        body: input ?? {},
      });
      return data;
    },

    async listMemberships(projectId): Promise<MembershipView[]> {
      return collectPages<MembershipView>(
        transport,
        `/api/v1/projects/${encodeURIComponent(projectId)}/memberships`,
        { limit: 200 },
        (body) => body as MembershipPage,
      );
    },

    async addMembership(projectId, input): Promise<MembershipView> {
      const { data } = await send<MembershipView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/memberships`,
        body: input,
      });
      return data;
    },

    async updateMembership(projectId, accountId, role): Promise<MembershipView> {
      const { data } = await send<MembershipView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/memberships/${encodeURIComponent(accountId)}`,
        body: { role },
      });
      return data;
    },

    async removeMembership(projectId, accountId): Promise<void> {
      await send<null>(transport, {
        method: "DELETE",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/memberships/${encodeURIComponent(accountId)}`,
      });
    },

    async listProjectRuns(
      projectId,
      query?: { limit?: number; cursor?: string; status?: RunStatus[]; task_id?: string },
    ): Promise<RunPage> {
      const { data } = await send<RunPage>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/runs`,
        query: {
          limit: query?.limit ?? 50,
          ...(query?.cursor ? { cursor: query.cursor } : {}),
          ...(query?.status && query.status.length > 0 ? { status: query.status } : {}),
          ...(query?.task_id ? { task_id: query.task_id } : {}),
        },
      });
      return data;
    },

    async getArtifactMetadata(artifactId): Promise<ArtifactMetadataView> {
      const { data } = await send<ArtifactMetadataView>(transport, {
        method: "GET",
        path: `/api/v1/artifacts/${encodeURIComponent(artifactId)}/metadata`,
      });
      return data;
    },

    async getArtifactPreviewDescriptor(artifactId): Promise<ArtifactPreviewDescriptorView> {
      const { data } = await send<ArtifactPreviewDescriptorView>(transport, {
        method: "GET",
        path: `/api/v1/artifacts/${encodeURIComponent(artifactId)}/preview/descriptor`,
      });
      return data;
    },

    async getMetrics(projectId, query?: ProjectMetricsQuery): Promise<ProjectMetricsView> {
      const { data } = await send<ProjectMetricsView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/metrics`,
        ...(query
          ? {
              query: {
                ...(query.from ? { from: query.from } : {}),
                ...(query.to ? { to: query.to } : {}),
                ...(query.bucket ? { bucket: query.bucket } : {}),
                ...(query.role_key ? { role_key: query.role_key } : {}),
                ...(query.team_id ? { team_id: query.team_id } : {}),
              },
            }
          : {}),
      });
      return data;
    },

    async listAcceptance(projectId) {
      const { data } = await send<{ items: GoalAcceptance[] }>(transport, {
        method: "GET", path: `/api/v1/projects/${encodeURIComponent(projectId)}/acceptance`,
      });
      return data.items;
    },
    async repeatAcceptance(taskId, revision) {
      await send(transport, {
        method: "POST", path: `/api/v1/tasks/${encodeURIComponent(taskId)}/acceptance/recheck`,
        body: { expected_revision: revision },
      });
    },
    async listEnvironments(projectId): Promise<EnvironmentView[]> {
      const { data } = await send<{ items?: EnvironmentView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments`,
      });
      return checkEnvironments(projectId, data?.items);
    },

    async createEnvironment(projectId, input: CreateEnvironmentInput): Promise<EnvironmentView> {
      const { data } = await send<EnvironmentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments`,
        body: input,
      });
      return checkEnvironmentWrite(projectId, input, data);
    },

    async updateEnvironment(
      projectId,
      environmentId,
      input: UpdateEnvironmentInput,
    ): Promise<EnvironmentView> {
      const { data } = await send<EnvironmentView>(transport, {
        method: "PATCH",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}`,
        body: input,
      });
      return checkEnvironmentWrite(projectId, input, data, environmentId);
    },

    async deleteEnvironment(projectId, environmentId, expectedRevision): Promise<void> {
      const { response } = await send<unknown>(transport, {
        method: "DELETE",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}`,
        ...(expectedRevision === undefined
          ? {}
          : { query: { expected_revision: expectedRevision } }),
      });
      requireResponseMatch(response.status === 204);
    },

    async listEnvironmentDeployments(
      projectId,
      environmentId,
    ): Promise<EnvironmentDeploymentView[]> {
      const { data } = await send<{ items?: EnvironmentDeploymentView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/deployments`,
      });
      return checkDeployments(projectId, environmentId, data?.items);
    },

    async listEnvironmentEvents(
      projectId,
      environmentId,
    ): Promise<EnvironmentDeploymentEventView[]> {
      const { data } = await send<{ items?: EnvironmentDeploymentEventView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/events`,
      });
      return checkEvents(environmentId, data?.items);
    },

    async triggerEnvironmentDeployment(
      projectId,
      environmentId,
      input: TriggerDeploymentInput,
    ): Promise<EnvironmentDeploymentView> {
      const { data } = await send<EnvironmentDeploymentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/deployments`,
        body: input,
      });
      return checkTrigger(projectId, environmentId, input, data);
    },

    async refreshEnvironmentDeployment(
      projectId,
      environmentId,
      deploymentId,
    ): Promise<EnvironmentDeploymentView> {
      const { data } = await send<EnvironmentDeploymentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/deployments/${encodeURIComponent(deploymentId)}/refresh`,
      });
      return checkReceipt(projectId, environmentId, data, deploymentId);
    },

    async cancelEnvironmentDeployment(
      projectId,
      environmentId,
      deploymentId,
      reason,
    ): Promise<EnvironmentDeploymentView> {
      const { data } = await send<EnvironmentDeploymentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/deployments/${encodeURIComponent(deploymentId)}/cancel`,
        body: reason === undefined ? {} : { reason },
      });
      return checkCancel(projectId, environmentId, deploymentId, data);
    },

    async rollbackEnvironmentDeployment(
      projectId,
      environmentId,
      input: RollbackDeploymentInput,
    ): Promise<EnvironmentDeploymentView> {
      const { data } = await send<EnvironmentDeploymentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/rollback`,
        body: input,
      });
      return checkRollback(projectId, environmentId, input.target_deployment_id, data);
    },

    async listEnvironmentCandidates(projectId): Promise<EnvironmentCandidateView[]> {
      const { data } = await send<{ items?: EnvironmentCandidateView[] }>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environment-candidates`,
      });
      return checkCandidates(projectId, data?.items);
    },

    async createEnvironmentCandidate(
      projectId,
      input: CreateCandidateInput,
    ): Promise<EnvironmentCandidateView> {
      const { data } = await send<EnvironmentCandidateView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environment-candidates`,
        body: input,
      });
      return checkFreeze(projectId, input, data);
    },

    async promoteEnvironmentCandidate(
      projectId,
      environmentId,
      candidateId,
      input = {},
    ): Promise<EnvironmentDeploymentView> {
      const { data } = await send<EnvironmentDeploymentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/candidates/${encodeURIComponent(candidateId)}/promote`,
        body: input,
      });
      return checkPromotion(projectId, environmentId, candidateId, data);
    },

    async getProductionTarget(
      projectId,
      environmentId,
    ): Promise<ProductionTargetView> {
      const { data } = await send<ProductionTargetView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/production-target`,
      });
      return checkProductionTarget(projectId, environmentId, data);
    },

    async deployProduction(
      projectId,
      environmentId,
      input: ProductionDeployInput,
    ): Promise<EnvironmentDeploymentView> {
      const { data } = await send<EnvironmentDeploymentView>(transport, {
        method: "POST",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/environments/${encodeURIComponent(environmentId)}/production-deployments`,
        body: input,
      });
      return checkProduction(projectId, environmentId, input.beta_deployment_id, data);
    },

    async getTaskDeployments(taskId): Promise<TaskDeploymentSummaryView> {
      const { data } = await send<TaskDeploymentSummaryView>(transport, {
        method: "GET",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/deployments`,
      });
      return checkTaskDeployments(taskId, data);
    },

    async getPreferences(): Promise<PreferencesSnapshot> {
      const { data, response } = await send<AccountPreferencesView>(transport, {
        method: "GET",
        path: "/api/v1/me/preferences",
      });
      return {
        preferences: data,
        ...(response.etag ?? response.headers?.etag ? { etag: response.etag ?? response.headers?.etag } : {}),
      };
    },

    async putPreferences(
      input: UpdatePreferencesRequest,
      ifMatchRevision?: number,
    ): Promise<PreferencesSnapshot> {
      const { data, response } = await send<AccountPreferencesView>(transport, {
        method: "PUT",
        path: "/api/v1/me/preferences",
        body: input,
        ...(ifMatchRevision !== undefined ? { ifMatch: `W/"${ifMatchRevision}"` } : {}),
      });
      return {
        preferences: data,
        ...(response.etag ?? response.headers?.etag ? { etag: response.etag ?? response.headers?.etag } : {}),
      };
    },
  };
}

export interface FetchTransportOptions {
  /** Server origin/profile URL (http/https); empty for same-origin. */
  baseUrl?: string;
  /** Injectable fetch for tests/custom runtimes (defaults to global fetch). */
  fetchImpl?: typeof fetch;
  /**
   * Supplies auth/CSRF headers from the shell's auth transport (e.g. `X-CSRF-Token`,
   * `Authorization`, or none when using HttpOnly cookies). Called per request; never logged.
   */
  headers?: () => Record<string, string> | Promise<Record<string, string>>;
  credentials?: RequestCredentials;
}

/**
 * Default fetch-based transport. Authentication and CSRF header injection are delegated to the
 * shell-provided `headers` callback; session cookies use `credentials: "include"`. Tokens are
 * never placed in URLs or persisted by this module.
 */
export function createFetchTransport(options: FetchTransportOptions = {}): HubTransport {
  const baseUrl = (options.baseUrl ?? "").replace(/\/+$/, "");
  return async (request) => {
    const fetchImpl = options.fetchImpl ?? globalThis.fetch;
    if (!fetchImpl) {
      throw new HubApiError(0, { code: "network_error", message: "fetch is unavailable" });
    }
    const headers: Record<string, string> = {
      Accept: "application/json",
      ...(request.body !== undefined ? { "Content-Type": "application/json" } : {}),
      ...(request.ifMatch ? { "If-Match": request.ifMatch } : {}),
      ...(options.headers ? await options.headers() : {}),
      ...(request.headers ?? {}),
      ...(request.idempotencyKey ? { "Idempotency-Key": request.idempotencyKey } : {}),
    };
    const url = `${baseUrl}${request.path}${encodeQuery(request.query)}`;
    const init: RequestInit = {
      method: request.method,
      headers,
      credentials: options.credentials ?? "include",
      ...(request.idempotencyKey || (request.method === "POST" && /^\/api\/v1\/tasks\/[^/]+\/(stop|confirm)$/.test(request.path))
        ? { redirect: "error" } : {}),
      ...(request.body !== undefined ? { body: JSON.stringify(request.body) } : {}),
      ...(request.signal ? { signal: request.signal } : {}),
    };
    const response = await fetchImpl(url, init);
    const text = await response.text();
    let body: unknown = null;
    if (text.length > 0) {
      try {
        body = JSON.parse(text) as unknown;
      } catch {
        body = null;
      }
    }
    const etag = response.headers.get("etag") ?? undefined;
    const responseHeaders: Record<string, string> = {};
    response.headers.forEach((value, key) => {
      responseHeaders[key.toLowerCase()] = value;
    });
    return {
      status: response.status,
      ok: response.ok,
      body,
      ...(etag ? { etag } : {}),
      headers: responseHeaders,
    };
  };
}

const PREFERENCES_CACHE_KEY = "atrium.hub.preferences.v1";

function isValidCachedPreferences(value: unknown): value is AccountPreferencesView {
  if (!value || typeof value !== "object") return false;
  const record = value as Record<string, unknown>;
  return (
    typeof record.theme_id === "string" &&
    (record.locale === "en" || record.locale === "cs") &&
    typeof record.revision === "number" &&
    Array.isArray(record.custom_themes)
  );
}

/** Non-secret localStorage cache for startup/offline appearance; never stores tokens. */
export function createBrowserPreferencesCache(
  key: string = PREFERENCES_CACHE_KEY,
  storage?: Pick<Storage, "getItem" | "setItem" | "removeItem">,
): PreferencesCache {
  const resolveStorage = () => {
    if (storage) return storage;
    try {
      return typeof window !== "undefined" ? window.localStorage : undefined;
    } catch {
      return undefined;
    }
  };
  return {
    load() {
      try {
        const raw = resolveStorage()?.getItem(key);
        if (!raw) return null;
        const parsed: unknown = JSON.parse(raw);
        return isValidCachedPreferences(parsed) ? parsed : null;
      } catch {
        return null;
      }
    },
    save(preferences) {
      try {
        resolveStorage()?.setItem(key, JSON.stringify(preferences));
      } catch {
        // Storage may be unavailable (quota/private mode); cache is best-effort.
      }
    },
    clear() {
      try {
        resolveStorage()?.removeItem(key);
      } catch {
        // Ignore unavailable storage.
      }
    },
  };
}
