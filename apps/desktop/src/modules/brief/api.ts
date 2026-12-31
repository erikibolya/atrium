import { getVisualPreview } from "./links/preview";
import type { ProxyMultipart, ProxyMultipartField, ProxyMultipartFile } from "../../lib/runtime/types";
import type {
  BriefApi,
  BriefApiErrorShape,
  BriefDocumentView,
  BriefIndexEntry,
  BriefImageImportResponse,
  BriefImageUpload,
  BriefImageView,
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
  UpdateBriefImageRequest,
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

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunkSize = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    const chunk = bytes.subarray(offset, offset + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
}

async function blobBytes(blob: Blob): Promise<Uint8Array> {
  if (typeof blob.arrayBuffer === "function") {
    return new Uint8Array(await blob.arrayBuffer());
  }
  return new Promise<Uint8Array>((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error ?? new Error("Blob could not be read."));
    reader.onload = () => {
      if (reader.result instanceof ArrayBuffer) {
        resolve(new Uint8Array(reader.result));
      } else {
        reject(new Error("Blob could not be read."));
      }
    };
    reader.readAsArrayBuffer(blob);
  });
}

interface ProxyResponseLike {
  preview_state?: string | null;
  status: number;
  body: unknown;
  etag?: string | null;
  content_type?: string | null;
  body_base64?: string | null;
}

interface BriefProxyLike {
  raw: (method: string, path: string, body?: unknown) => Promise<ProxyResponseLike>;
  rawMultipart?: (
    method: string,
    path: string,
    multipart: ProxyMultipart,
  ) => Promise<ProxyResponseLike>;
  rawBinary?: (method: string, path: string) => Promise<ProxyResponseLike>;
}

async function formDataToMultipart(form: FormData): Promise<ProxyMultipart> {
  const fields: ProxyMultipartField[] = [];
  const files: ProxyMultipartFile[] = [];
  for (const [name, value] of form.entries()) {
    if (typeof value === "string") {
      fields.push({ name, value });
      continue;
    }
    const bytes = await blobBytes(value);
    const candidate = value as Blob & { name?: string };
    const filename =
      typeof candidate.name === "string" && candidate.name.trim().length > 0
        ? candidate.name
        : "upload";
    files.push({
      name,
      filename,
      content_type: value.type || "application/octet-stream",
      data_base64: bytesToBase64(bytes),
    });
  }
  return { fields, files };
}

function normalizeProxyError(error: unknown): BriefTransportResponse {
  const candidate =
    error && typeof error === "object"
      ? (error as {
          status?: unknown;
          code?: unknown;
          message?: unknown;
          retryable?: unknown;
          requestId?: unknown;
          request_id?: unknown;
        })
      : {};
  const status = typeof candidate.status === "number" ? candidate.status : 0;
  return {
    status,
    ok: false,
    body: {
      error: {
        code: typeof candidate.code === "string" ? candidate.code : "network_error",
        message:
          typeof candidate.message === "string" && candidate.message.length > 0
            ? candidate.message
            : "Request failed.",
        retryable: Boolean(candidate.retryable),
        request_id:
          typeof candidate.requestId === "string"
            ? candidate.requestId
            : typeof candidate.request_id === "string"
              ? candidate.request_id
              : null,
      },
    },
    etag: null,
  };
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
    const isFormData =
      typeof FormData !== "undefined" && request.body instanceof FormData;
    const wantsDataUrl = request.response === "data_url";
    const headers: Record<string, string> = {
      Accept: wantsDataUrl ? "image/*" : "application/json",
      ...(request.headers ?? {}),
    };
    if (request.body !== undefined && !isFormData) {
      headers["Content-Type"] = "application/json";
    }
    if (unsafe) {
      const csrf = readCsrfCookie();
      if (csrf) headers["X-CSRF-Token"] = csrf;
    }
    let response: Response;
    try {
      response = await fetchImpl(`${baseUrl}${request.path}${encodeQuery(request.query)}`, {
        signal: request.signal,
        ...(request.previewBytes ? { redirect: "error", cache: "no-store" } : {}),
        method: request.method,
        credentials: "include",
        headers,
        body:
          request.body === undefined
            ? undefined
            : isFormData
              ? (request.body as FormData)
              : JSON.stringify(request.body),
      });
    } catch (error) {
      throw new BriefApiError(null, {
        code: "network_error",
        message: error instanceof Error ? error.message : "Network request failed.",
        retryable: true,
      });
    }
    const etag = response.headers.get("etag");
    if (request.previewBytes) {
      const reader = response.body?.getReader();
      if (!reader || response.status !== 200 || response.headers.get("x-atrium-preview-state") !== "available" ||
          Number(response.headers.get("content-length")) !== request.previewBytes) {
        await reader?.cancel();
        throw new Error("Preview unavailable");
      }
      const bytes = new Uint8Array(request.previewBytes);
      let offset = 0;
      try {
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          bytes.set(value, offset);
          offset += value.length;
        }
      } finally {
        await reader.cancel();
      }
      if (offset !== bytes.length) throw new Error("Incomplete preview");
      const mime = response.headers.get("content-type")?.split(";")[0]?.trim();
      return { status: 200, ok: true, body: `data:${mime};base64,${bytesToBase64(bytes)}` };
    }
    if (wantsDataUrl && response.ok) {
      const bytes = new Uint8Array(await response.arrayBuffer());
      const contentType =
        response.headers.get("content-type")?.split(";")[0]?.trim() || "application/octet-stream";
      return {
        status: response.status,
        ok: true,
        body: `data:${contentType};base64,${bytesToBase64(bytes)}`,
        etag,
      };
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
      etag,
    };
  };
}

/**
 * Adapter for the desktop Rust proxy `apiClient.raw(method, path, body)` shape. The shell can
 * pass `createBriefApi(createProxyBriefTransport(apiClient))` without letting tokens enter the
 * WebView. Multipart imports and binary image bytes cross the proxy as bounded JSON/base64
 * payloads so credentials stay in Rust and the WebView CSP stays closed. The proxy returns JSON
 * bodies as text; it is parsed here into the transport shape.
 */
export function createProxyBriefTransport(proxy: BriefProxyLike): BriefTransport {
  return async (request) => {
    const path = `${request.path}${encodeQuery(request.query)}`;
    try {
      if (request.response === "data_url") {
        if (!proxy.rawBinary) {
          return {
            status: 0,
            ok: false,
            body: {
              error: {
                code: "network_error",
                message: "Desktop image transport is unavailable.",
                retryable: false,
              },
            },
            etag: null,
          };
        }
        const response = await proxy.rawBinary(request.method, path);
        if (request.previewBytes && (response.status !== 200 || response.preview_state !== "available" ||
            response.body_base64?.length !== Math.ceil(request.previewBytes / 3) * 4)) {
          return { status: response.status, ok: false, body: null };
        }
        const ok = response.status >= 200 && response.status < 300;
        if (ok) {
          if (!response.body_base64) {
            return {
              status: response.status,
              ok: false,
              body: {
                error: {
                  code: "invalid_server_response",
                  message: "The server returned an empty image.",
                  retryable: false,
                },
              },
              etag: null,
            };
          }
          const contentType =
            response.content_type?.split(";")[0]?.trim() || "application/octet-stream";
          return {
            status: response.status,
            ok: true,
            body: `data:${contentType};base64,${response.body_base64}`,
            etag: response.etag ?? null,
          };
        }
        return {
          status: response.status,
          ok: false,
          body: response.body,
          etag: response.etag ?? null,
        };
      }
      const isFormData =
        typeof FormData !== "undefined" && request.body instanceof FormData;
      let response: ProxyResponseLike;
      if (isFormData) {
        const multipart = await formDataToMultipart(request.body as FormData);
        if (!proxy.rawMultipart) {
          return {
            status: 0,
            ok: false,
            body: {
              error: {
                code: "network_error",
                message: "Desktop multipart transport is unavailable.",
                retryable: false,
              },
            },
            etag: null,
          };
        }
        response = await proxy.rawMultipart(request.method, path, multipart);
      } else {
        response = await proxy.raw(request.method, path, request.body);
      }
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
    } catch (error) {
      return normalizeProxyError(error);
    }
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
    getLinkPreview(projectId, link, signal) {
      return getVisualPreview(transport, projectId, briefPath(projectId, link.brief_id, "/links"), link, signal);
    },
    async resolveStudyLink(projectId, studyId) {
      return (await send<import("../studio/types").DesignStudyBriefLinkView>(transport, {
        method: "GET",
        path: `/api/v1/projects/${encodeURIComponent(projectId)}/design/studies/${encodeURIComponent(studyId)}/brief-link`,
      })).data;
    },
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
    async listBriefImages(projectId, briefId) {
      const { data } = await send<CursorPage<BriefImageView>>(transport, {
        method: "GET",
        path: briefPath(projectId, briefId, "/images"),
      });
      return data;
    },
    async importBriefImage(projectId, briefId, upload: BriefImageUpload) {
      const form = new FormData();
      form.append("file", upload.file, upload.filename);
      if (upload.title !== undefined) form.append("title", upload.title);
      if (upload.regions !== undefined) {
        form.append("regions", JSON.stringify(upload.regions));
      }
      if (upload.preview) {
        form.append("preview", upload.preview.file, upload.preview.filename);
      }
      const { data } = await send<BriefImageImportResponse>(transport, {
        method: "POST",
        path: briefPath(projectId, briefId, "/images"),
        body: form,
      });
      return data;
    },
    async updateBriefImage(projectId, briefId, imageId, input, expectedRevision) {
      const { data } = await send<BriefImageView>(transport, {
        method: "PATCH",
        path: briefPath(projectId, briefId, `/images/${encodeURIComponent(imageId)}`),
        body: {
          ...input,
          ...(expectedRevision === undefined ? {} : { expected_revision: expectedRevision }),
        },
        ...(expectedRevision === undefined
          ? {}
          : { headers: { "If-Match": `W/"${expectedRevision}"` } }),
      });
      return data;
    },
    async loadBriefImageAsset(projectId, briefId, imageId, kind) {
      const { data } = await send<string>(transport, {
        method: "GET",
        path: briefPath(
          projectId,
          briefId,
          `/images/${encodeURIComponent(imageId)}/${kind === "preview" ? "preview" : "content"}`,
        ),
        response: "data_url",
      });
      if (typeof data !== "string" || !/^data:image\/(?:png|jpeg|webp|gif);base64,/.test(data)) {
        throw new BriefApiError(null, {
          code: "invalid_server_response",
          message: "The server returned an unexpected image payload.",
          retryable: false,
        });
      }
      return data;
    },
  };
}

// Re-export task type for convert dialog consumers.
export type { TaskView };
