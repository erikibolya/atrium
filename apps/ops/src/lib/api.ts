import type {
  AccountPreferencesView,
  AccountView,
  AgentTokenCreateResponse,
  AgentTokenRevokeResponse,
  CreateAccountRequest,
  CreateAgentTokenRequest,
  CreateTokenRequest,
  DeployDrainView,
  DrainWaitRequest,
  StartDrainRequest,
  InviteCreateRequest,
  InviteCreatedResponse,
  InviteListQuery,
  InviteView,
  OpsAccountSessionsRevokeResponse,
  OpsActionCall,
  OpsActionOptions,
  OpsActionReasonedRequest,
  OpsAdminAccountListQuery,
  OpsAdminAccountView,
  OpsAdminAgentTokenListQuery,
  OpsAdminAgentTokenView,
  OpsAdminAuditEventListQuery,
  OpsAdminAuditEventView,
  OpsAdminPatListQuery,
  OpsAdminPatView,
  OpsAdminSessionListQuery,
  OpsAdminSessionView,
  OpsAgentTokenRevokeResponse,
  OpsAlertsView,
  OpsApi,
  OpsApiErrorShape,
  OpsBackupVerifyResponse,
  OpsLocale,
  OpsLogsQuery,
  OpsLogsView,
  OpsLoopActionRequest,
  OpsLoopActionResponse,
  OpsLoopListQuery,
  OpsLoopListView,
  OpsMetricsQuery,
  OpsMetricsView,
  OpsOverviewView,
  OpsPatRevokeResponse,
  OpsQueueView,
  OpsRestoreDrillPlanResponse,
  OpsRunActionRequest,
  OpsRunActionResponse,
  OpsRunsView,
  OpsRunCategory,
  OpsSessionRevokeResponse,
  OpsStorageView,
  OpsTransport,
  OpsTransportRequest,
  OpsTransportResponse,
  OpsVersionView,
  OpsWorkersView,
  OpsWorkerDetailView,
  OpsWorkerCapacityRequest,
  OpsWorkerCapacityResponse,
  OpsWorkerProjectAllowRequest,
  OpsWorkerProjectAllowResponse,
  OpsWorkerRevokeResponse,
  PasswordResetCreateRequest,
  PasswordResetCreatedResponse,
  PasswordResetListQuery,
  PasswordResetView,
  PatCreateResponse,
  PatSelfRevokeResponse,
  PreferencesCache,
  PreferencesSnapshot,
  ScheduleUpdateRequest,
  ScheduleUpdateResponse,
  SessionView,
  StaleBuildSnapshot,
  UpdateAccountRequest,
  UpdateJobListResponse,
  UpdateJobView,
  UpdatePreferencesRequest,
  CursorPage,
} from "./types";

/** Typed API error parsed from the server error envelope. Never contains raw secrets. */
export class OpsApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId?: string;
  readonly retryable: boolean;
  readonly details?: Record<string, unknown>;

  constructor(status: number, shape: OpsApiErrorShape | null) {
    const code = shape?.code ?? (status === 0 ? "network_error" : "http_error");
    super(shape?.message ?? `Request failed (${status})`);
    this.name = "OpsApiError";
    this.status = status;
    this.code = code;
    this.requestId = shape?.request_id;
    this.retryable = shape?.retryable ?? false;
    this.details = shape?.details;
  }
}

function encodeQuery(query: OpsTransportRequest["query"]): string {
  if (!query) return "";
  const params = new URLSearchParams();
  for (const [key, raw] of Object.entries(query)) {
    if (raw === undefined || raw === null || raw === "") continue;
    params.append(key, String(raw));
  }
  const encoded = params.toString();
  return encoded ? `?${encoded}` : "";
}

function errorFromResponse(response: OpsTransportResponse): OpsApiError {
  const body = response.body as { error?: Partial<OpsApiErrorShape> } | null | undefined;
  const error = body && typeof body === "object" ? body.error : undefined;
  if (error && typeof error === "object") {
    return new OpsApiError(response.status, error);
  }
  return new OpsApiError(response.status, null);
}

function getHeader(
  headers: Record<string, string> | undefined,
  name: string,
): string | undefined {
  if (!headers) return undefined;
  const target = name.toLowerCase();
  for (const [key, value] of Object.entries(headers)) {
    if (key.toLowerCase() === target) return value;
  }
  return undefined;
}

/**
 * Generates an Idempotency-Key (UUIDv7/UUIDv4 when available, otherwise a printable random
 * fallback) that satisfies the server's 1..=200 printable-character rule.
 */
export function generateIdempotencyKey(): string {
  try {
    if (typeof globalThis.crypto !== "undefined" && typeof globalThis.crypto.randomUUID === "function") {
      return globalThis.crypto.randomUUID();
    }
  } catch {
    // Fall through to the printable fallback.
  }
  const randomPart = () => Math.random().toString(36).slice(2, 12);
  return `ops-${Date.now().toString(36)}-${randomPart()}-${randomPart()}`.slice(0, 200);
}

async function postOpsAction<T>(
  transport: OpsTransport,
  path: string,
  body: Record<string, unknown>,
  options: OpsActionOptions = {},
): Promise<OpsActionCall<T>> {
  const idempotencyKey = options.idempotencyKey ?? generateIdempotencyKey();
  const headers: Record<string, string> = {
    Accept: "application/json",
    "Content-Type": "application/json",
    "Idempotency-Key": idempotencyKey,
    ...(options.expectedRevision !== undefined
      ? { "If-Match": `W/"${options.expectedRevision}"` }
      : {}),
    ...(options.csrfToken ? { "X-CSRF-Token": options.csrfToken } : {}),
  };
  const response = await sendRaw(transport, {
    method: "POST",
    path,
    headers,
    body,
    ...(options.signal ? { signal: options.signal } : {}),
  });
  const replayedHeader = getHeader(response.headers, "x-atrium-idempotent-replay");
  const requestId = getHeader(response.headers, "x-request-id");
  return {
    data: response.body as T,
    idempotentReplay: replayedHeader?.toLowerCase() === "true",
    ...(requestId ? { requestId } : {}),
  };
}

function isAbortLike(error: unknown): boolean {
  return (
    typeof error === "object" &&
    error !== null &&
    "name" in error &&
    (error as { name?: unknown }).name === "AbortError"
  );
}

async function send<T>(
  transport: OpsTransport,
  request: Omit<OpsTransportRequest, "method" | "path"> & {
    method: OpsTransportRequest["method"];
    path: string;
  },
): Promise<T> {
  let response: OpsTransportResponse;
  try {
    response = await transport(request);
  } catch (error) {
    if (error instanceof OpsApiError) throw error;
    if (isAbortLike(error)) throw error;
    throw new OpsApiError(0, {
      code: "network_error",
      message: error instanceof Error ? error.message : "Network request failed.",
      retryable: true,
    });
  }
  if (!response.ok || response.status < 200 || response.status >= 300) {
    throw errorFromResponse(response);
  }
  return response.body as T;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function looksLikePreferences(value: unknown): value is AccountPreferencesView {
  if (!isRecord(value)) return false;
  return (
    typeof value.theme_id === "string" &&
    (value.locale === "en" || value.locale === "cs") &&
    Array.isArray(value.custom_themes) &&
    typeof value.revision === "number"
  );
}

/**
 * Creates the wire-accurate Ops API client over an injectable transport. Session cookies and the
 * CSRF header are supplied by the browser transport; the client itself never persists tokens.
 */
export function createOpsApi(transport: OpsTransport): OpsApi {
  return {
    async getSession(signal) {
      return send<SessionView>(transport, {
        method: "GET",
        path: "/api/v1/auth/session",
        ...(signal ? { signal } : {}),
      });
    },
    async login(input) {
      return send<SessionView>(transport, {
        method: "POST",
        path: "/api/v1/auth/login",
        body: input,
      });
    },
    async logout(csrfToken) {
      await send<{ logged_out: boolean }>(transport, {
        method: "POST",
        path: "/api/v1/auth/logout",
        body: {},
        ...(csrfToken ? { headers: { "X-CSRF-Token": csrfToken } } : {}),
      });
    },
    async getPreferences(signal) {
      const response = await sendRaw(transport, {
        method: "GET",
        path: "/api/v1/me/preferences",
        ...(signal ? { signal } : {}),
      });
      const preferences = response.body as AccountPreferencesView;
      return {
        preferences,
        ...(response.headers?.etag ? { etag: response.headers.etag } : {}),
      };
    },
    async putPreferences(input, expectedRevision) {
      const response = await sendRaw(transport, {
        method: "PUT",
        path: "/api/v1/me/preferences",
        body: { ...input, expected_revision: expectedRevision },
      });
      return {
        preferences: response.body as AccountPreferencesView,
        ...(response.headers?.etag ? { etag: response.headers.etag } : {}),
      };
    },
    async getOverview(signal) {
      return send<OpsOverviewView>(transport, {
        method: "GET",
        path: "/api/v1/ops/overview",
        ...(signal ? { signal } : {}),
      });
    },
    async getVersion(signal) {
      return send<OpsVersionView>(transport, {
        method: "GET",
        path: "/api/v1/ops/version",
        ...(signal ? { signal } : {}),
      });
    },
    async getWorkers(signal) {
      return send<OpsWorkersView>(transport, {
        method: "GET",
        path: "/api/v1/ops/workers",
        ...(signal ? { signal } : {}),
      });
    },
    async getWorkerDetail(workerId, signal) {
      return send<OpsWorkerDetailView>(transport, {
        method: "GET",
        path: `/api/v1/ops/workers/${encodeURIComponent(workerId)}`,
        ...(signal ? { signal } : {}),
      });
    },
    async getQueue(signal) {
      return send<OpsQueueView>(transport, {
        method: "GET",
        path: "/api/v1/ops/queue",
        ...(signal ? { signal } : {}),
      });
    },
    async getRuns(query: {
      category?: OpsRunCategory;
      project_id?: string;
      limit?: number;
      cursor?: string;
    }, signal) {
      return send<OpsRunsView>(transport, {
        method: "GET",
        path: "/api/v1/ops/runs",
        query: {
          category: query.category,
          project_id: query.project_id,
          limit: query.limit,
          cursor: query.cursor,
        },
        ...(signal ? { signal } : {}),
      });
    },
    async getLogs(query: OpsLogsQuery, signal) {
      return send<OpsLogsView>(transport, {
        method: "GET",
        path: "/api/v1/ops/logs",
        query: {
          level: query.level,
          target: query.target,
          request_id: query.request_id,
          project_id: query.project_id,
          worker_id: query.worker_id,
          actor_id: query.actor_id,
          q: query.q,
          since: query.since,
          limit: query.limit,
          cursor: query.cursor,
        },
        ...(signal ? { signal } : {}),
      });
    },
    async getMetrics(query: OpsMetricsQuery, signal) {
      return send<OpsMetricsView>(transport, {
        method: "GET",
        path: "/api/v1/ops/metrics",
        query: { from: query.from, to: query.to, bucket: query.bucket },
        ...(signal ? { signal } : {}),
      });
    },
    async getAlerts(signal) {
      return send<OpsAlertsView>(transport, {
        method: "GET",
        path: "/api/v1/ops/alerts",
        ...(signal ? { signal } : {}),
      });
    },
    async getStorage(signal) {
      return send<OpsStorageView>(transport, {
        method: "GET",
        path: "/api/v1/ops/storage",
        ...(signal ? { signal } : {}),
      });
    },
    async listAccounts(query: OpsAdminAccountListQuery, signal) {
      return send<CursorPage<OpsAdminAccountView>>(transport, {
        method: "GET",
        path: "/api/v1/ops/admin/accounts",
        query: {
          limit: query.limit,
          cursor: query.cursor,
          q: query.q,
          status: query.status,
          global_role: query.global_role,
        },
        ...(signal ? { signal } : {}),
      });
    },
    async listPats(query: OpsAdminPatListQuery, signal) {
      return send<CursorPage<OpsAdminPatView>>(transport, {
        method: "GET",
        path: "/api/v1/ops/admin/pats",
        query: {
          limit: query.limit,
          cursor: query.cursor,
          status: query.status,
          account_id: query.account_id,
        },
        ...(signal ? { signal } : {}),
      });
    },
    async listAgentTokens(query: OpsAdminAgentTokenListQuery, signal) {
      return send<CursorPage<OpsAdminAgentTokenView>>(transport, {
        method: "GET",
        path: "/api/v1/ops/admin/agent-tokens",
        query: {
          limit: query.limit,
          cursor: query.cursor,
          status: query.status,
          account_id: query.account_id,
        },
        ...(signal ? { signal } : {}),
      });
    },
    async listSessions(query: OpsAdminSessionListQuery, signal) {
      return send<CursorPage<OpsAdminSessionView>>(transport, {
        method: "GET",
        path: "/api/v1/ops/admin/sessions",
        query: {
          limit: query.limit,
          cursor: query.cursor,
          status: query.status,
          account_id: query.account_id,
        },
        ...(signal ? { signal } : {}),
      });
    },
    async listAuditEvents(query: OpsAdminAuditEventListQuery, signal) {
      return send<CursorPage<OpsAdminAuditEventView>>(transport, {
        method: "GET",
        path: "/api/v1/ops/admin/audit-events",
        query: {
          limit: query.limit,
          cursor: query.cursor,
          account_id: query.account_id,
          action: query.action,
          project_id: query.project_id,
          outcome: query.outcome,
          created_after: query.created_after,
          created_before: query.created_before,
        },
        ...(signal ? { signal } : {}),
      });
    },
    async createAccount(input: CreateAccountRequest) {
      return send<AccountView>(transport, {
        method: "POST",
        path: "/api/v1/accounts",
        body: { ...input },
      });
    },
    async updateAccount(accountId: string, input: UpdateAccountRequest) {
      return send<AccountView>(transport, {
        method: "PATCH",
        path: `/api/v1/accounts/${encodeURIComponent(accountId)}`,
        body: { ...input },
      });
    },
    async createPasswordReset(accountId: string, input: PasswordResetCreateRequest = {}) {
      return send<PasswordResetCreatedResponse>(transport, {
        method: "POST",
        path: `/api/v1/accounts/${encodeURIComponent(accountId)}/password-reset`,
        body: { ...input },
      });
    },
    async listPasswordResets(
      accountId: string,
      query: PasswordResetListQuery = {},
      signal?: AbortSignal,
    ) {
      return send<CursorPage<PasswordResetView>>(transport, {
        method: "GET",
        path: `/api/v1/accounts/${encodeURIComponent(accountId)}/password-resets`,
        query: { limit: query.limit, cursor: query.cursor },
        ...(signal ? { signal } : {}),
      });
    },
    async revokePasswordReset(accountId: string, resetId: string) {
      return send<PasswordResetView>(transport, {
        method: "DELETE",
        path: `/api/v1/accounts/${encodeURIComponent(accountId)}/password-resets/${encodeURIComponent(resetId)}`,
      });
    },
    async listInvites(query: InviteListQuery, signal) {
      return send<CursorPage<InviteView>>(transport, {
        method: "GET",
        path: "/api/v1/invites",
        query: { limit: query.limit, cursor: query.cursor, status: query.status },
        ...(signal ? { signal } : {}),
      });
    },
    async createInvite(input: InviteCreateRequest) {
      return send<InviteCreatedResponse>(transport, {
        method: "POST",
        path: "/api/v1/invites",
        body: { ...input },
      });
    },
    async revokeInvite(inviteId: string) {
      return send<InviteView>(transport, {
        method: "DELETE",
        path: `/api/v1/invites/${encodeURIComponent(inviteId)}`,
      });
    },
    async createPat(input: CreateTokenRequest) {
      return send<PatCreateResponse>(transport, {
        method: "POST",
        path: "/api/v1/tokens",
        body: { ...input },
      });
    },
    async rotatePat(tokenId: string) {
      return send<PatCreateResponse>(transport, {
        method: "POST",
        path: `/api/v1/tokens/${encodeURIComponent(tokenId)}/rotate`,
        body: {},
      });
    },
    async revokeOwnPat(tokenId: string) {
      return send<PatSelfRevokeResponse>(transport, {
        method: "DELETE",
        path: `/api/v1/tokens/${encodeURIComponent(tokenId)}`,
      });
    },
    async createAgentToken(input: CreateAgentTokenRequest) {
      return send<AgentTokenCreateResponse>(transport, {
        method: "POST",
        path: "/api/v1/admin/agent-tokens",
        body: { ...input },
      });
    },
    async rotateAgentToken(tokenId: string) {
      return send<AgentTokenCreateResponse>(transport, {
        method: "POST",
        path: `/api/v1/admin/agent-tokens/${encodeURIComponent(tokenId)}/rotate`,
        body: {},
      });
    },
    async revokeAgentTokenAdmin(tokenId: string) {
      return send<AgentTokenRevokeResponse>(transport, {
        method: "DELETE",
        path: `/api/v1/admin/agent-tokens/${encodeURIComponent(tokenId)}`,
      });
    },
    async listUpdateJobs(query: { limit?: number } = {}, signal) {
      return send<UpdateJobListResponse>(transport, {
        method: "GET",
        path: "/api/v1/ops/updates",
        query: { limit: query.limit },
        ...(signal ? { signal } : {}),
      });
    },
    async getUpdateJob(jobId: string, signal) {
      return send<UpdateJobView>(transport, {
        method: "GET",
        path: `/api/v1/ops/updates/${encodeURIComponent(jobId)}`,
        ...(signal ? { signal } : {}),
      });
    },
    async abandonUpdate(jobId, { worker_id, expected_status, attempt, sha256, worker_stopped }) {
      const response = await sendRaw(transport, {
        method: "POST",
        path: `/api/v1/ops/updates/${encodeURIComponent(jobId)}/abandon`,
        body: { worker_id, expected_status, attempt, sha256, worker_stopped },
      });
      if (response.status !== 200) throw new OpsApiError(response.status, null);
      return response.body as UpdateJobView;
    },
    async scheduleUpdate(input: ScheduleUpdateRequest, options: OpsActionOptions = {}) {
      return postOpsAction<ScheduleUpdateResponse>(
        transport,
        "/api/v1/ops/updates",
        { ...input },
        options,
      );
    },
    async getStaleBuilds(signal) {
      return send<StaleBuildSnapshot>(transport, {
        method: "GET",
        path: "/api/v1/ops/updates/stale-builds",
        ...(signal ? { signal } : {}),
      });
    },
    async refreshStaleBuilds(options: OpsActionOptions = {}) {
      const headers: Record<string, string> = {
        Accept: "application/json",
        ...(options.csrfToken ? { "X-CSRF-Token": options.csrfToken } : {}),
      };
      return send<StaleBuildSnapshot>(transport, {
        method: "POST",
        path: "/api/v1/ops/updates/stale-builds/refresh",
        headers,
        ...(options.signal ? { signal: options.signal } : {}),
      });
    },
    async getDeployDrain(signal) {
      return send<DeployDrainView>(transport, {
        method: "GET",
        path: "/api/v1/ops/drain",
        ...(signal ? { signal } : {}),
      });
    },
    async startDeployDrain(input: StartDrainRequest, options: OpsActionOptions = {}) {
      return postOpsAction<DeployDrainView>(
        transport,
        "/api/v1/ops/drain/start",
        { ...input },
        options,
      );
    },
    async waitDeployDrain(input: DrainWaitRequest = {}, options: OpsActionOptions = {}) {
      return postOpsAction<DeployDrainView>(
        transport,
        "/api/v1/ops/drain/wait",
        { ...input },
        options,
      );
    },
    async resumeDeployDrain(options: OpsActionOptions = {}) {
      return postOpsAction<DeployDrainView>(
        transport,
        "/api/v1/ops/drain/resume",
        {},
        options,
      );
    },
    async abortDeployDrain(options: OpsActionOptions = {}) {
      return postOpsAction<DeployDrainView>(
        transport,
        "/api/v1/ops/drain/abort",
        {},
        options,
      );
    },
    async getLoops(query: OpsLoopListQuery = {}, signal) {
      return send<OpsLoopListView>(transport, {
        method: "GET",
        path: "/api/v1/ops/loops",
        query: { limit: query.limit, cursor: query.cursor },
        ...(signal ? { signal } : {}),
      });
    },
    async pauseLoop(projectId, body: OpsLoopActionRequest, options) {
      return postOpsAction<OpsLoopActionResponse>(
        transport,
        `/api/v1/ops/actions/loops/${encodeURIComponent(projectId)}/pause`,
        { ...body },
        options,
      );
    },
    async resumeLoop(projectId, body: OpsLoopActionRequest, options) {
      return postOpsAction<OpsLoopActionResponse>(
        transport,
        `/api/v1/ops/actions/loops/${encodeURIComponent(projectId)}/resume`,
        { ...body },
        options,
      );
    },
    async drainLoop(projectId, body: OpsLoopActionRequest, options) {
      return postOpsAction<OpsLoopActionResponse>(
        transport,
        `/api/v1/ops/actions/loops/${encodeURIComponent(projectId)}/drain`,
        { ...body },
        options,
      );
    },
    async recoverRun(runId, body: OpsRunActionRequest, options) {
      return postOpsAction<OpsRunActionResponse>(
        transport,
        `/api/v1/ops/actions/runs/${encodeURIComponent(runId)}/recover`,
        { ...body },
        options,
      );
    },
    async retryRun(runId, body: OpsRunActionRequest, options) {
      return postOpsAction<OpsRunActionResponse>(
        transport,
        `/api/v1/ops/actions/runs/${encodeURIComponent(runId)}/retry`,
        { ...body },
        options,
      );
    },
    async revokeWorker(workerId, body: OpsActionReasonedRequest, options) {
      return postOpsAction<OpsWorkerRevokeResponse>(
        transport,
        `/api/v1/ops/actions/workers/${encodeURIComponent(workerId)}/revoke`,
        { ...body },
        options,
      );
    },
    async updateWorkerCapacity(
      workerId: string,
      body: OpsWorkerCapacityRequest,
      options,
    ) {
      return postOpsAction<OpsWorkerCapacityResponse>(
        transport,
        `/api/v1/ops/actions/workers/${encodeURIComponent(workerId)}/capacity`,
        { ...body },
        options,
      );
    },
    async allowWorkerProject(
      workerId: string,
      body: OpsWorkerProjectAllowRequest,
      options,
    ) {
      return postOpsAction<OpsWorkerProjectAllowResponse>(
        transport,
        `/api/v1/ops/actions/workers/${encodeURIComponent(workerId)}/project-allowlist`,
        { ...body },
        options,
      );
    },
    async revokePat(tokenId, body: OpsActionReasonedRequest, options) {
      return postOpsAction<OpsPatRevokeResponse>(
        transport,
        `/api/v1/ops/actions/pat-tokens/${encodeURIComponent(tokenId)}/revoke`,
        { ...body },
        options,
      );
    },
    async revokeAgentToken(tokenId, body: OpsActionReasonedRequest, options) {
      return postOpsAction<OpsAgentTokenRevokeResponse>(
        transport,
        `/api/v1/ops/actions/agent-tokens/${encodeURIComponent(tokenId)}/revoke`,
        { ...body },
        options,
      );
    },
    async revokeSession(sessionId, body: OpsActionReasonedRequest, options) {
      return postOpsAction<OpsSessionRevokeResponse>(
        transport,
        `/api/v1/ops/actions/sessions/${encodeURIComponent(sessionId)}/revoke`,
        { ...body },
        options,
      );
    },
    async revokeAccountSessions(accountId, body: OpsActionReasonedRequest, options) {
      return postOpsAction<OpsAccountSessionsRevokeResponse>(
        transport,
        `/api/v1/ops/actions/accounts/${encodeURIComponent(accountId)}/sessions/revoke`,
        { ...body },
        options,
      );
    },
    async verifyBackup(body: OpsActionReasonedRequest, options) {
      return postOpsAction<OpsBackupVerifyResponse>(
        transport,
        "/api/v1/ops/actions/backup/verify",
        { ...body },
        options,
      );
    },
    async restoreDrillPlan(body: OpsActionReasonedRequest, options) {
      return postOpsAction<OpsRestoreDrillPlanResponse>(
        transport,
        "/api/v1/ops/actions/backup/restore-drill-plan",
        { ...body },
        options,
      );
    },
  };
}

async function sendRaw(
  transport: OpsTransport,
  request: Omit<OpsTransportRequest, "method" | "path"> & {
    method: OpsTransportRequest["method"];
    path: string;
  },
): Promise<OpsTransportResponse> {
  let response: OpsTransportResponse;
  try {
    response = await transport(request);
  } catch (error) {
    if (error instanceof OpsApiError) throw error;
    if (isAbortLike(error)) throw error;
    throw new OpsApiError(0, {
      code: "network_error",
      message: error instanceof Error ? error.message : "Network request failed.",
      retryable: true,
    });
  }
  if (!response.ok || response.status < 200 || response.status >= 300) {
    throw errorFromResponse(response);
  }
  return response;
}

export interface FetchTransportOptions {
  fetchImpl?: typeof fetch;
  baseUrl?: string;
  /** Supplies the in-memory CSRF token and optional bearer PAT (never localStorage). */
  auth?: () => { csrfToken?: string; bearerToken?: string };
}

/**
 * Cookie+CSRF browser transport for same-origin Ops API calls. Credentials are included so the
 * HttpOnly session cookie flows; unsafe methods attach `X-CSRF-Token` from memory. A PAT (when the
 * operator explicitly pasted one) is sent as a Bearer header from memory only.
 */
export function createFetchTransport(options: FetchTransportOptions = {}): OpsTransport {
  const fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis);
  const baseUrl = options.baseUrl ?? "";
  const auth: () => { csrfToken?: string; bearerToken?: string } =
    options.auth ?? (() => ({}));
  return async (request) => {
    const credentials = auth();
    const headers: Record<string, string> = {
      Accept: "application/json",
      ...(request.headers ?? {}),
    };
    const method = request.method.toUpperCase();
    if (request.body !== undefined) {
      headers["Content-Type"] = "application/json";
    }
    if (credentials.bearerToken) {
      headers.Authorization = `Bearer ${credentials.bearerToken}`;
    }
    if (
      !credentials.bearerToken &&
      credentials.csrfToken &&
      !["GET", "HEAD"].includes(method) &&
      !headers["X-CSRF-Token"]
    ) {
      headers["X-CSRF-Token"] = credentials.csrfToken;
    }
    const updateRead = method === "GET" && (
      request.path.startsWith("/api/v1/ops/updates") ||
      request.path.startsWith("/api/v1/ops/workers/")
    );
    const response = await fetchImpl(
      `${baseUrl}${request.path}${encodeQuery(request.query)}`,
      {
        method,
        headers,
        credentials: credentials.bearerToken ? "omit" : "include",
        ...(updateRead ? { cache: "no-store" as const } : {}),
        ...(request.path.endsWith("/abandon") ? { redirect: "error" as const } : {}),
        ...(request.body !== undefined ? { body: JSON.stringify(request.body) } : {}),
        ...(request.signal ? { signal: request.signal } : {}),
      },
    );
    const text = await response.text();
    let body: unknown = null;
    if (text.length > 0) {
      try {
        body = JSON.parse(text) as unknown;
      } catch {
        body = text;
      }
    }
    const headerMap: Record<string, string> = {};
    const etag = response.headers.get("etag");
    if (etag) headerMap.etag = etag;
    const idempotentReplay = response.headers.get("x-atrium-idempotent-replay");
    if (idempotentReplay) headerMap["x-atrium-idempotent-replay"] = idempotentReplay;
    const requestId = response.headers.get("x-request-id");
    if (requestId) headerMap["x-request-id"] = requestId;
    const retryAfter = response.headers.get("retry-after");
    if (retryAfter) headerMap["retry-after"] = retryAfter;
    return { ok: response.ok, status: response.status, headers: headerMap, body };
  };
}

const PREFERENCES_CACHE_KEY = "atrium.ops.preferences.v1";

/** Non-secret local preferences cache (theme/locale/density/layout) with local fallback. */
export function createBrowserPreferencesCache(
  storage?: Pick<Storage, "getItem" | "setItem" | "removeItem">,
): PreferencesCache {
  const resolveStorage = (): Pick<Storage, "getItem" | "setItem" | "removeItem"> | null => {
    if (storage) return storage;
    try {
      if (typeof globalThis.localStorage === "undefined") return null;
      return globalThis.localStorage;
    } catch {
      return null;
    }
  };
  return {
    load(): AccountPreferencesView | null {
      try {
        const target = resolveStorage();
        if (!target) return null;
        const raw = target.getItem(PREFERENCES_CACHE_KEY);
        if (!raw) return null;
        const parsed: unknown = JSON.parse(raw);
        if (!looksLikePreferences(parsed)) return null;
        return parsed;
      } catch {
        return null;
      }
    },
    save(preferences: AccountPreferencesView): void {
      try {
        resolveStorage()?.setItem(PREFERENCES_CACHE_KEY, JSON.stringify(preferences));
      } catch {
        // Storage may be unavailable/full; the in-memory preferences still apply.
      }
    },
    clear(): void {
      try {
        resolveStorage()?.removeItem(PREFERENCES_CACHE_KEY);
      } catch {
        // Ignore storage failures.
      }
    },
  };
}

export function defaultLocalePreferences(locale: OpsLocale): AccountPreferencesView {
  return {
    schema_version: 1,
    revision: 0,
    theme_id: "atrium-dark",
    density: "compact",
    locale,
    layout: {},
    custom_themes: [],
  };
}

export type { PreferencesSnapshot, UpdatePreferencesRequest };
