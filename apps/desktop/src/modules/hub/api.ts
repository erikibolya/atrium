import {
  HubApiError,
  type AccountPreferencesView,
  type BoardQueryParams,
  type BoardSnapshotView,
  type HubApi,
  type HubApiErrorShape,
  type HubTransport,
  type HubTransportRequest,
  type HubTransportResponse,
  type KnowledgeDocumentView,
  type KnowledgeStatus,
  type PreferencesCache,
  type PreferencesSnapshot,
  type ProjectMetricsView,
  type ProjectPage,
  type ProjectView,
  type RunDetailView,
  type RunEventPage,
  type RunEventView,
  type RunPage,
  type RunView,
  type SessionView,
  type SplitTaskRequest,
  type SplitTaskResponse,
  type TaskFeedbackView,
  type TaskCancelResponse,
  type TaskQueueResponse,
  type TaskView,
  type UnblockRequest,
  type UnblockResponse,
  type UpdatePreferencesRequest,
  type ReviewSubmitRequest,
  type ReviewSubmitResponse,
  type RunCancelResponse,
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
): Promise<T[]> {
  const items: T[] = [];
  let cursor: string | undefined;
  for (let pageIndex = 0; pageIndex < 20; pageIndex += 1) {
    const { data } = await send<unknown>(transport, {
      method: "GET",
      path,
      query: { ...query, ...(cursor ? { cursor } : {}) },
    });
    const page = map(data);
    items.push(...page.items);
    if (!page.has_more || !page.next_cursor) break;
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
  return {
    async getSession(): Promise<SessionView> {
      const { data } = await send<SessionView>(transport, {
        method: "GET",
        path: "/api/v1/auth/session",
      });
      return data;
    },

    async listProjects(): Promise<ProjectView[]> {
      const [active, archived] = await Promise.all([
        collectPages<ProjectView>(
          transport,
          "/api/v1/projects",
          { limit: 200 },
          (body) => body as ProjectPage,
        ),
        collectPages<ProjectView>(
          transport,
          "/api/v1/projects",
          { limit: 200, status: "archived" },
          (body) => body as ProjectPage,
        ).catch(() => [] as ProjectView[]),
      ]);
      const seen = new Set<string>();
      return [...active, ...archived].filter((project) => {
        if (seen.has(project.id)) return false;
        seen.add(project.id);
        return true;
      });
    },

    async createProject(input): Promise<ProjectView> {
      const { data } = await send<ProjectView>(transport, {
        method: "POST",
        path: "/api/v1/projects",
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

    async getBoard(projectId, query: BoardQueryParams): Promise<BoardSnapshotView> {
      const { data } = await send<BoardSnapshotView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/board`,
        query: {
          tab: query.tab,
          q: query.q,
          priority: query.priority,
          expanded: query.expanded,
          include_cancelled: query.include_cancelled,
          limit: query.limit,
          cursor: query.cursor,
        },
      });
      return data;
    },

    async getTask(taskId): Promise<TaskView> {
      const { data } = await send<TaskView>(transport, {
        method: "GET",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}`,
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

    async listTaskRuns(taskId): Promise<RunView[]> {
      const items = await collectPages<RunView>(
        transport,
        `/api/v1/tasks/${encodeURIComponent(taskId)}/runs`,
        { limit: 50 },
        (body) => body as RunPage,
      );
      return items;
    },

    async getRunDetail(runId): Promise<RunDetailView> {
      const { data } = await send<RunDetailView>(transport, {
        method: "GET",
        path: `/api/v1/runs/${encodeURIComponent(runId)}`,
      });
      return data;
    },

    async listRunEvents(runId): Promise<RunEventView[]> {
      const { data } = await send<RunEventPage>(transport, {
        method: "GET",
        path: `/api/v1/runs/${encodeURIComponent(runId)}/events`,
        query: { limit: 50 },
      });
      return data.items;
    },

    async queueTask(taskId, expectedRevision): Promise<TaskQueueResponse> {
      const { data } = await send<TaskQueueResponse>(transport, {
        method: "POST",
        path: `/api/v1/tasks/${encodeURIComponent(taskId)}/queue`,
        body: { expected_revision: expectedRevision },
      });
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

    async submitReview(runId, input: ReviewSubmitRequest): Promise<ReviewSubmitResponse> {
      const { data } = await send<ReviewSubmitResponse>(transport, {
        method: "POST",
        path: `/api/v1/runs/${encodeURIComponent(runId)}/review`,
        body: input,
      });
      return data;
    },

    async cancelRun(runId, reason): Promise<RunCancelResponse> {
      const { data } = await send<RunCancelResponse>(transport, {
        method: "POST",
        path: `/api/v1/runs/${encodeURIComponent(runId)}/cancel`,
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

    async getMetrics(projectId): Promise<ProjectMetricsView> {
      const { data } = await send<ProjectMetricsView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/metrics`,
      });
      return data;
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
    };
    const url = `${baseUrl}${request.path}${encodeQuery(request.query)}`;
    const init: RequestInit = {
      method: request.method,
      headers,
      credentials: options.credentials ?? "include",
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
