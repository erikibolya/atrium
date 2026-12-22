import type {
  BriefApi,
  BriefApiErrorShape,
  BriefDocumentView,
  BriefIndexEntry,
  BriefLinkKindView,
  BriefLinkView,
  BriefReviewView,
  BriefRevisionView,
  BriefTransport,
  BriefTransportRequest,
  BriefTransportResponse,
  ConversionCommitResponse,
  ConversionDraftView,
  ConversionPreviewResponse,
  CursorPage,
  CreateBriefRequest,
  TaskView,
  UpdateBriefRequest,
} from "./types";

export class BriefApiError extends Error {
  readonly status: number | null;
  readonly code: string;
  readonly retryable: boolean;
  readonly requestId: string | null;
  readonly details?: Record<string, unknown>;

  constructor(status: number | null, error: BriefApiErrorShape | null) {
    super(error?.message ?? "Brief request failed.");
    this.name = "BriefApiError";
    this.status = status;
    this.code = error?.code ?? "network_error";
    this.retryable = error?.retryable ?? status === null;
    this.requestId = error?.request_id ?? null;
    this.details = error?.details;
  }

  get isRevisionConflict(): boolean {
    return this.status === 409 && this.code === "revision_conflict";
  }

  get isConflict(): boolean {
    return this.status === 409;
  }

  get isForbidden(): boolean {
    return this.status === 403;
  }
}

function encodeQuery(query: BriefTransportRequest["query"]): string {
  if (!query) return "";
  const params = new URLSearchParams();
  for (const [key, raw] of Object.entries(query)) {
    if (raw === undefined) continue;
    params.append(key, String(raw));
  }
  const encoded = params.toString();
  return encoded ? `?${encoded}` : "";
}

function readCsrfCookie(): string | undefined {
  if (typeof document === "undefined") return undefined;
  const match = document.cookie.match(/(?:^|;\s*)atrium_csrf=([^;]+)/);
  return match?.[1] ? decodeURIComponent(match[1]) : undefined;
}

/**
 * Fetch transport for the Brief API. Sends cookies (session) and mirrors the double-submit CSRF
 * cookie into `X-CSRF-Token` for unsafe methods. Tokens are never placed in URLs or localStorage.
 * The Tauri shell can supply a bridge transport instead (see `createBriefApi`).
 */
export function createFetchBriefTransport(options: {
  baseUrl?: string;
  fetchImpl?: typeof fetch;
} = {}): BriefTransport {
  const baseUrl = (options.baseUrl ?? "").replace(/\/$/, "");
  const fetchImpl = options.fetchImpl ?? (typeof fetch === "function" ? fetch.bind(globalThis) : undefined);
  return async (request) => {
    if (!fetchImpl) {
      throw new BriefApiError(null, {
        code: "network_error",
        message: "Fetch is unavailable in this environment.",
        retryable: false,
      });
    }
    const unsafe = request.method !== "GET";
    const headers: Record<string, string> = {
      Accept: "application/json",
      ...(request.headers ?? {}),
    };
    if (request.body !== undefined) headers["Content-Type"] = "application/json";
    if (unsafe) {
      const csrf = readCsrfCookie();
      if (csrf) headers["X-CSRF-Token"] = csrf;
    }
    let response: Response;
    try {
      response = await fetchImpl(`${baseUrl}${request.path}${encodeQuery(request.query)}`, {
        method: request.method,
        credentials: "include",
        headers,
        body: request.body === undefined ? undefined : JSON.stringify(request.body),
      });
    } catch (error) {
      throw new BriefApiError(null, {
        code: "network_error",
        message: error instanceof Error ? error.message : "Network request failed.",
        retryable: true,
      });
    }
    const text = await response.text();
    let body: unknown = null;
    if (text.trim().length > 0) {
      try {
        body = JSON.parse(text) as unknown;
      } catch {
        body = null;
      }
    }
    return {
      status: response.status,
      ok: response.ok,
      body,
      etag: response.headers.get("etag"),
    };
  };
}

/**
 * Adapter for the desktop Rust proxy `apiClient.raw(method, path, body)` shape. The shell can
 * pass `createBriefApi(createProxyBriefTransport(apiClient))` without letting tokens enter the
 * WebView. The proxy returns the JSON body as text; it is parsed here into the transport shape.
 */
export function createProxyBriefTransport(proxy: {
  raw: (
    method: string,
    path: string,
    body?: unknown,
  ) => Promise<{ status: number; body: unknown; etag?: string | null }>;
}): BriefTransport {
  return async (request) => {
    const path = `${request.path}${encodeQuery(request.query)}`;
    const response = await proxy.raw(request.method, path, request.body);
    let body = response.body;
    if (typeof body === "string") {
      if (body.trim().length === 0) {
        body = null;
      } else {
        try {
          body = JSON.parse(body) as unknown;
        } catch {
          body = null;
        }
      }
    }
    return {
      status: response.status,
      ok: response.status >= 200 && response.status < 300,
      body,
      etag: response.etag ?? null,
    };
  };
}

function errorFromResponse(response: BriefTransportResponse): BriefApiError {
  const body = response.body as { error?: BriefApiErrorShape } | null | undefined;
  const error = body && typeof body === "object" ? body.error : undefined;
  return new BriefApiError(response.status, error ?? null);
}

async function send<T>(
  transport: BriefTransport,
  request: BriefTransportRequest,
): Promise<{ data: T; response: BriefTransportResponse }> {
  let response: BriefTransportResponse;
  try {
    response = await transport(request);
  } catch (error) {
    if (error instanceof BriefApiError) throw error;
    // The Tauri proxy rejects HTTP errors before returning a response.
    if (error instanceof Error && "status" in error && typeof error.status === "number") {
      throw new BriefApiError(error.status, error as BriefApiErrorShape);
    }
    throw new BriefApiError(null, {
      code: "network_error",
      message: error instanceof Error ? error.message : "Network request failed.",
      retryable: true,
    });
  }
  if (!response.ok || response.status < 200 || response.status >= 300) {
    throw errorFromResponse(response);
  }
  return { data: response.body as T, response };
}

function briefPath(projectId: string, briefId?: string, suffix = ""): string {
  const base = `/api/v1/projects/${encodeURIComponent(projectId)}/briefs`;
  if (!briefId) return `${base}${suffix}`;
  return `${base}/${encodeURIComponent(briefId)}${suffix}`;
}

/** Creates the wire-accurate Brief API over an injectable transport. */
export function createBriefApi(transport: BriefTransport): BriefApi {
  return {
    async listBriefIndex(projectId, cursor) {
      return (await send<CursorPage<BriefIndexEntry>>(transport, {
        method: "GET", path: briefPath(projectId, undefined, "/index"), query: { limit: 100, cursor },
      })).data;
    },
    async classifyBrief(projectId, briefId, input) {
      return (await send<BriefIndexEntry>(transport, {
        method: "PATCH", path: briefPath(projectId, briefId, "/classification"), body: input,
      })).data;
    },
    async listBriefs(projectId, query = {}) {
      const { data } = await send<CursorPage<BriefDocumentView>>(transport, {
        method: "GET",
        path: briefPath(projectId),
        query: { limit: 200, ...query },
      });
      return data;
    },
    async createBrief(projectId, input: CreateBriefRequest) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "POST",
        path: briefPath(projectId),
        body: input,
      });
      return data;
    },
    async getBrief(projectId, briefId) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "GET",
        path: briefPath(projectId, briefId),
      });
      return data;
    },
    async updateBrief(projectId, briefId, input: UpdateBriefRequest, expectedRevision: number) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "PATCH",
        path: briefPath(projectId, briefId),
        body: { ...input, expected_revision: expectedRevision },
      });
      return data;
    },
    async archiveBrief(projectId, briefId, expectedRevision: number) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/archive"),
        body: { expected_revision: expectedRevision },
      });
      return data;
    },
    async listRevisions(projectId, briefId, query = {}) {
      const { data } = await send<CursorPage<BriefRevisionView>>(transport, {
        method: "GET",
        path: briefPath(projectId, briefId, "/revisions"),
        query: { limit: 100, ...query },
      });
      return data;
    },
    async restoreRevision(projectId, briefId, revision, expectedRevision) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, `/revisions/${revision}/restore`),
        body: { expected_revision: expectedRevision },
      });
      return data;
    },
    async previewConversion(projectId, briefId, nodeIds) {
      const { data } = await send<ConversionPreviewResponse>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/convert/preview"),
        body: { node_ids: nodeIds },
      });
      return data;
    },
    async commitConversion(projectId, briefId, drafts, expectedRevision, idempotencyKey) {
      const { data } = await send<ConversionCommitResponse>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/convert/commit"),
        body: { drafts, expected_revision: expectedRevision },
        ...(idempotencyKey ? { headers: { "Idempotency-Key": idempotencyKey } } : {}),
      });
      return data;
    },
    async listLinks(projectId, briefId) {
      const { data } = await send<CursorPage<BriefLinkView>>(transport, {
        method: "GET",
        path: briefPath(projectId, briefId, "/links"),
      });
      return data;
    },
    async addLink(projectId, briefId, kind: BriefLinkKindView, targetId, expectedRevision) {
      const { data } = await send<BriefLinkView>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/links"),
        body: { kind, target_id: targetId, expected_revision: expectedRevision },
      });
      return data;
    },
    async removeLink(projectId, briefId, linkId) {
      await send<unknown>(transport, {
        method: "DELETE",
        path: briefPath(projectId, briefId, `/links/${encodeURIComponent(linkId)}`),
      });
    },
    async submitReview(projectId, briefId, expectedRevision, note) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/review/submit"),
        body: { expected_revision: expectedRevision, ...(note ? { note } : {}) },
      });
      return data;
    },
    async approveBrief(projectId, briefId, expectedRevision, feedback) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/review/approve"),
        body: { expected_revision: expectedRevision, ...(feedback ? { feedback } : {}) },
      });
      return data;
    },
    async requestChanges(projectId, briefId, expectedRevision, feedback) {
      const { data } = await send<BriefDocumentView>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/review/request-changes"),
        body: { expected_revision: expectedRevision, feedback },
      });
      return data;
    },
    async listReviews(projectId, briefId) {
      const { data } = await send<CursorPage<BriefReviewView>>(transport, {
        method: "GET",
        path: briefPath(projectId, briefId, "/reviews"),
      });
      return data;
    },
  };
}

// Re-export task type for convert dialog consumers.
export type { TaskView };
