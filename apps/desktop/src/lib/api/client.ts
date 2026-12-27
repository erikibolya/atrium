/**
 * Typed Atrium REST client over the Rust proxy transport.
 *
 * The client never receives or stores tokens: every request goes through
 * `NativeBridge.apiRequest` (auth transport decision P6-01). Non-2xx responses become typed
 * `AtriumApiError`s parsed from the contract error envelope. Tokens are never put in URLs.
 */

import type {
  AccountScope,
  NativeBridge,
  ProxyMultipart,
  ProxyRequest,
  ApiResponse,
} from "../runtime/types";
import {
  AtriumApiError,
  parseErrorEnvelope,
  toApiErrorPayload,
  toAtriumApiError,
} from "./errors";
import type {
  NeedsAttentionItem,
  NeedsAttentionResponse,
  NormalizedNotificationPage,
  NotificationUnreadCountResponse,
  NotificationsPageResponse,
  NotificationsSnapshot,
  NotificationView,
} from "../notifications/types";
import {
  isProjectAttention,
  normalizeNeedsAttentionView,
  normalizeNotification,
  normalizeNotificationPage,
  normalizeNotificationsSnapshot,
  normalizeUnreadCount,
} from "../notifications/types";

export type QueryValue = string | number | boolean | null | undefined;

/** Builds a validated query string (no credentials should ever be passed here). */
export function buildQuery(params: Record<string, QueryValue | QueryValue[]>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === null) continue;
    if (Array.isArray(value)) {
      for (const item of value) {
        if (item === undefined || item === null) continue;
        search.append(key, String(item));
      }
    } else {
      search.append(key, String(value));
    }
  }
  const query = search.toString();
  return query ? `?${query}` : "";
}

export interface ApiTransport {
  request(profileId: string | undefined, request: ProxyRequest): Promise<ApiResponse>;
}

/** Wraps the native bridge as an API transport with typed errors. */
export function createBridgeTransport(
  native: Pick<NativeBridge, "apiRequest">,
  owner?: AccountScope,
): ApiTransport {
  return {
    async request(profileId, request) {
      try {
        return await native.apiRequest(profileId, request, owner);
      } catch (error) {
        throw toAtriumApiError(error);
      }
    },
  };
}

export interface ApiResult<T> {
  data: T;
  status: number;
  streamSeq: number | null;
  etag: string | null;
  requestId: string | null;
}

export interface ProjectView {
  id: string;
  name: string;
  slug?: string;
  status?: string;
  role?: string | null;
  archived_at?: string | null;
  [key: string]: unknown;
}

export interface ProjectListResponse {
  items: ProjectView[];
  next_cursor?: string | null;
  has_more?: boolean;
}

export interface BoardSnapshot {
  project_id?: string;
  revision?: number;
  as_of_seq?: number;
  [key: string]: unknown;
}

export interface NotificationWireResponse {
  items?: unknown;
  unread_count?: unknown;
  next_cursor?: unknown;
  has_more?: unknown;
}

export class AtriumApiClient {
  private readonly transport: ApiTransport;
  private readonly profileId: () => string | undefined;

  constructor(transport: ApiTransport, profileId: () => string | undefined = () => undefined) {
    this.transport = transport;
    this.profileId = profileId;
  }

  /** Raw proxy request returning a typed error for non-2xx responses. */
  async request<T = unknown>(
    method: string,
    path: string,
    options: { body?: unknown; expectEmpty?: boolean } = {},
  ): Promise<ApiResult<T>> {
    let response: ApiResponse;
    try {
      response = await this.transport.request(this.profileId(), {
        method,
        path,
        ...(options.body === undefined ? {} : { body: options.body }),
      });
    } catch (error) {
      throw toAtriumApiError(error);
    }
    if (response.status < 200 || response.status >= 300) {
      throw new AtriumApiError(
        parseErrorEnvelope(response.body, response.status, response.request_id),
      );
    }
    let data: T;
    if (response.status === 204 || response.body.trim() === "") {
      data = undefined as T;
    } else {
      try {
        data = JSON.parse(response.body) as T;
      } catch {
        if (options.expectEmpty) {
          data = undefined as T;
        } else {
          throw new AtriumApiError({
            code: "invalid_server_response",
            message: "The server returned an unexpected response.",
            status: response.status,
            retryable: false,
            request_id: response.request_id ?? null,
          });
        }
      }
    }
    return {
      data,
      status: response.status,
      streamSeq: typeof response.stream_seq === "number" ? response.stream_seq : null,
      etag: response.etag ?? null,
      requestId: response.request_id ?? null,
    };
  }

  /** Raw request returning response headers + unparsed body (snapshot recovery). */
  async raw(
    method: string,
    path: string,
    body?: unknown,
    idempotencyKey?: string,
    ifMatchRevision?: number,
  ): Promise<ApiResponse> {
    return this.rawRequest({
      method,
      path,
      ...(body === undefined ? {} : { body }),
      ...(idempotencyKey === undefined ? {} : { idempotency_key: idempotencyKey }),
      ...(ifMatchRevision === undefined ? {} : { if_match_revision: ifMatchRevision }),
    });
  }

  /** Raw request with a pre-encoded multipart/form-data envelope (desktop image import). */
  async rawMultipart(
    method: string,
    path: string,
    multipart: ProxyMultipart,
  ): Promise<ApiResponse> {
    return this.rawRequest({ method, path, multipart });
  }

  /** Raw binary response request encoded as base64 by the Rust proxy (desktop image content). */
  async rawBinary(method: string, path: string): Promise<ApiResponse> {
    return this.rawRequest({ method, path, response_binary: true });
  }

  private async rawRequest(request: ProxyRequest): Promise<ApiResponse> {
    let response: ApiResponse;
    try {
      response = await this.transport.request(this.profileId(), request);
    } catch (error) {
      throw toAtriumApiError(error);
    }
    if (response.status < 200 || response.status >= 300) {
      throw new AtriumApiError(
        parseErrorEnvelope(response.body, response.status, response.request_id),
      );
    }
    return response;
  }

  health(): Promise<ApiResult<{ status: string }>> {
    return this.request("GET", "/health/live");
  }

  listProjects(params: { limit?: number; cursor?: string } = {}): Promise<ApiResult<ProjectListResponse>> {
    const query = buildQuery({ limit: params.limit, cursor: params.cursor });
    return this.request<ProjectListResponse>("GET", `/api/v1/projects${query}`);
  }

  getProject(projectId: string): Promise<ApiResult<ProjectView>> {
    return this.request("GET", `/api/v1/projects/${encodeURIComponent(projectId)}`);
  }

  getBoard(projectId: string): Promise<ApiResult<BoardSnapshot>> {
    const result = this.request<BoardSnapshot>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/board`,
    );
    return result;
  }

  listProjectsSnapshot(): Promise<{ items: ProjectView[]; streamSeq: number | null }> {
    return this.listProjects().then((result) => ({
      items: Array.isArray(result.data?.items) ? result.data.items : [],
      streamSeq: result.streamSeq,
    }));
  }

  getTask(taskId: string): Promise<ApiResult<unknown>> {
    return this.request("GET", `/api/v1/tasks/${encodeURIComponent(taskId)}`);
  }

  listTaskChildren(taskId: string): Promise<ApiResult<unknown>> {
    return this.request("GET", `/api/v1/tasks/${encodeURIComponent(taskId)}/children`);
  }

  listTaskRuns(taskId: string): Promise<ApiResult<unknown>> {
    return this.request("GET", `/api/v1/tasks/${encodeURIComponent(taskId)}/runs`);
  }

  updateTask(taskId: string, patch: Record<string, unknown>): Promise<ApiResult<unknown>> {
    return this.request("PATCH", `/api/v1/tasks/${encodeURIComponent(taskId)}`, { body: patch });
  }

  queueTask(taskId: string, body: Record<string, unknown> = {}): Promise<ApiResult<unknown>> {
    return this.request("POST", `/api/v1/tasks/${encodeURIComponent(taskId)}/queue`, { body });
  }

  cancelTask(taskId: string, body: Record<string, unknown> = {}): Promise<ApiResult<unknown>> {
    return this.request("POST", `/api/v1/tasks/${encodeURIComponent(taskId)}/cancel`, { body });
  }

  getRun(runId: string): Promise<ApiResult<unknown>> {
    return this.request("GET", `/api/v1/runs/${encodeURIComponent(runId)}`);
  }

  getRunEvidence(runId: string): Promise<ApiResult<unknown>> {
    return this.request("GET", `/api/v1/runs/${encodeURIComponent(runId)}/evidence`);
  }

  listRunEvents(runId: string, params: { limit?: number; cursor?: string } = {}): Promise<ApiResult<unknown>> {
    const query = buildQuery({ limit: params.limit, cursor: params.cursor });
    return this.request("GET", `/api/v1/runs/${encodeURIComponent(runId)}/events${query}`);
  }

  cancelRun(runId: string, body: Record<string, unknown> = {}): Promise<ApiResult<unknown>> {
    return this.request("POST", `/api/v1/runs/${encodeURIComponent(runId)}/cancel`, { body });
  }

  submitReview(runId: string, body: Record<string, unknown>): Promise<ApiResult<unknown>> {
    return this.request("POST", `/api/v1/runs/${encodeURIComponent(runId)}/review`, { body });
  }

  /** Server notification page: `GET /api/v1/me/notifications` (cursor paginated). */
  async listNotificationsPage(params: {
    limit?: number;
    cursor?: string;
    unread_only?: boolean;
  } = {}): Promise<NormalizedNotificationPage> {
    const { page } = await this.fetchNotificationPage(params);
    return page;
  }

  private async fetchNotificationPage(params: {
    limit?: number;
    cursor?: string;
    unread_only?: boolean;
  } = {}): Promise<{ page: NormalizedNotificationPage; streamSeq: number | null }> {
    const query = buildQuery({
      limit: params.limit ?? 50,
      cursor: params.cursor,
      unread_only: params.unread_only,
    });
    const result = await this.request<NotificationsPageResponse>(
      "GET",
      `/api/v1/me/notifications${query}`,
    );
    return {
      page: normalizeNotificationPage(result.data),
      streamSeq: result.streamSeq,
    };
  }

  /** Server unread count: `GET /api/v1/me/notifications/unread-count`. */
  async getUnreadNotificationCount(): Promise<number> {
    const result = await this.request<NotificationUnreadCountResponse>(
      "GET",
      "/api/v1/me/notifications/unread-count",
    );
    const count = normalizeUnreadCount(result.data);
    if (count === null) {
      throw new AtriumApiError({
        code: "invalid_server_response",
        message: "The server returned an unexpected unread count response.",
        status: result.status,
        retryable: false,
        request_id: result.requestId,
      });
    }
    return count;
  }

  /** Server needs-attention projection: `GET /api/v1/projects/{project_id}/needs-attention`. */
  async getProjectNeedsAttention(
    projectId: string,
  ): Promise<{ items: NeedsAttentionItem[]; count: number }> {
    const result = await this.request<NeedsAttentionResponse>(
      "GET",
      `/api/v1/projects/${encodeURIComponent(projectId)}/needs-attention`,
    );
    if (!isProjectAttention(result.data, projectId)) {
      throw new AtriumApiError({
        code: "invalid_server_response",
        message: "Invalid needs-attention snapshot for the selected project.",
        status: 502,
        retryable: false,
        request_id: result.requestId,
      });
    }
    return normalizeNeedsAttentionView(result.data);
  }

  async listNotificationsSnapshot(projectId?: string): Promise<{
    snapshot: NotificationsSnapshot;
    streamSeq: number | null;
  }> {
    let streamSeq: number | null = null;
    const items: NotificationView[] = [];
    let cursor: string | undefined;
    for (let pageIndex = 0; pageIndex < 10; pageIndex += 1) {
      const result = await this.fetchNotificationPage({
        limit: 50,
        ...(cursor ? { cursor } : {}),
      });
      if (pageIndex === 0) streamSeq = result.streamSeq;
      items.push(...result.page.items);
      if (!result.page.has_more || !result.page.next_cursor) break;
      cursor = result.page.next_cursor;
    }
    const [unreadCount, attention] = await Promise.all([
      this.getUnreadNotificationCount(),
      projectId ? this.getProjectNeedsAttention(projectId) : Promise.resolve(undefined),
    ]);
    const seenItemKeys = new Set<string>();
    const uniqueItems = items.filter((item) => {
      if (seenItemKeys.has(item.id)) return false;
      seenItemKeys.add(item.id);
      return true;
    });
    return {
      snapshot: normalizeNotificationsSnapshot(
        { items: uniqueItems },
        attention ? { items: attention.items, total: attention.count } : undefined,
        { unread_count: unreadCount },
      ),
      streamSeq,
    };
  }

  async markNotificationRead(notificationId: string): Promise<NotificationView | null> {
    const result = await this.request<unknown>(
      "POST",
      `/api/v1/me/notifications/${encodeURIComponent(notificationId)}/read`,
    );
    const data = result.data;
    const body =
      data && typeof data === "object" && !Array.isArray(data)
        ? (data as Record<string, unknown>)
        : {};
    return normalizeNotification(body.notification ?? body);
  }

  async markAllNotificationsRead(_projectId?: string): Promise<void> {
    await this.request("POST", "/api/v1/me/notifications/read-all", { body: {} });
  }

  notificationsSnapshotFromResponse(
    notifications: NotificationWireResponse,
    needsAttention?: NeedsAttentionResponse,
    unreadCount?: NotificationUnreadCountResponse,
  ): NotificationsSnapshot {
    return normalizeNotificationsSnapshot(notifications, needsAttention, unreadCount);
  }

}

/** Creates an API client bound to the native bridge and optional active-profile getter. */
export function createApiClient(
  native: Pick<NativeBridge, "apiRequest">,
  profileId: () => string | undefined = () => undefined,
  owner?: AccountScope,
): AtriumApiClient {
  return new AtriumApiClient(createBridgeTransport(native, owner), profileId);
}

export { AtriumApiError, toApiErrorPayload };
