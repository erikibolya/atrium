/**
 * Atrium HTTP client used only from the background service worker. The PAT is sent as
 * `Authorization: Bearer` (never cookies/query/logs) and kept out of error messages.
 *
 * Endpoints are provisional P0/P5 skeleton targets (finalized in P5-02 with the visual API):
 *   GET  /health/live                                  liveness (no auth)
 *   GET  /api/v1/projects?limit=50                     connection test + project list (Bearer)
 *   POST /api/v1/projects/{project_id}/captures        multipart `capture` JSON + `image` PNG
 */
import { newUuidV7 } from "@atrium/annotations";
import type { CaptureSubmission } from "./annotation-bridge.ts";
import { normalizeServerUrl } from "./config.ts";
import { isRecord } from "./messages.ts";
import { redactSecrets } from "./redaction.ts";

export interface ApiErrorInit {
  status: number;
  code: string;
  message: string;
  requestId?: string;
  retryable?: boolean;
  details?: unknown;
}

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly requestId: string | undefined;
  readonly retryable: boolean;
  readonly details: unknown;

  constructor(init: ApiErrorInit) {
    super(redactSecrets(init.message || `Atrium API returned ${init.status}.`));
    this.name = "ApiError";
    this.status = init.status;
    this.code = init.code;
    this.requestId = init.requestId;
    this.retryable = init.retryable === true;
    this.details = init.details;
  }
}

export interface ProjectSummary {
  id: string;
  name?: string;
  slug?: string;
  [key: string]: unknown;
}

export interface ListEnvelope<T> {
  items: T[];
  next_cursor?: string | null;
  has_more?: boolean;
}

export interface ConnectionTestResult {
  ok: true;
  server_time: string | null;
  projects: ProjectSummary[];
}

export interface SubmitCaptureInput {
  projectId: string;
  submission: CaptureSubmission;
  imageBlob: Blob;
  idempotencyKey?: string;
}

export type SubmitCaptureResult = Record<string, unknown>;

export interface AtriumApiOptions {
  serverUrl: string;
  token?: string;
  fetchImpl?: typeof fetch;
  newId?: () => string;
}

interface RequestOptions {
  method?: string;
  headers?: Record<string, string>;
  body?: BodyInit;
  auth?: boolean;
}

const PROJECTS_PATH = "/api/v1/projects?limit=50";

export class AtriumApi {
  readonly serverUrl: string;
  readonly #token: string;
  readonly #fetch: typeof fetch;
  readonly #newId: () => string;

  constructor(options: AtriumApiOptions) {
    this.serverUrl = normalizeServerUrl(options.serverUrl);
    this.#token = String(options.token ?? "");
    this.#fetch =
      options.fetchImpl ??
      ((input: RequestInfo | URL, init?: RequestInit) => globalThis.fetch(input, init));
    this.#newId = options.newId ?? (() => newUuidV7());
  }

  #requireToken(): string {
    if (!this.#token) {
      throw new ApiError({
        status: 401,
        code: "auth_required",
        message: "Not connected to Atrium.",
      });
    }
    return this.#token;
  }

  #headers(auth: boolean, extra: Record<string, string> = {}): Record<string, string> {
    const headers: Record<string, string> = { ...extra };
    if (auth) headers.Authorization = `Bearer ${this.#requireToken()}`;
    return headers;
  }

  async #parseResponse(response: Response): Promise<unknown> {
    const text = await response.text();
    let data: unknown = null;
    if (text) {
      try {
        data = JSON.parse(text) as unknown;
      } catch {
        data = text;
      }
    }
    if (!response.ok) {
      const envelope = isRecord(data) && isRecord(data.error) ? data.error : null;
      const legacy = isRecord(data) && typeof data.error === "string" ? data.error : null;
      const code =
        envelope && typeof envelope.code === "string" ? envelope.code : `http_${response.status}`;
      const rawMessage =
        envelope && typeof envelope.message === "string"
          ? envelope.message
          : (legacy ??
            (typeof data === "string" && data.trim() ? data.trim() : response.statusText) ??
            `Atrium API returned ${response.status}.`);
      throw new ApiError({
        status: response.status,
        code,
        message: redactSecrets(rawMessage, [this.#token]),
        requestId:
          envelope && typeof envelope.request_id === "string" ? envelope.request_id : undefined,
        retryable: envelope ? envelope.retryable === true : false,
        details: envelope ? envelope.details : undefined,
      });
    }
    return data;
  }

  async request<T>(path: string, options: RequestOptions = {}): Promise<T> {
    const url = `${this.serverUrl}${path}`;
    const headers = this.#headers(options.auth ?? true, options.headers);
    let response: Response;
    try {
      response = await this.#fetch(url, {
        method: options.method ?? "GET",
        headers,
        body: options.body,
        credentials: "omit",
        cache: "no-store",
      });
    } catch {
      throw new ApiError({
        status: 0,
        code: "network_error",
        message: `Could not reach Atrium at ${new URL(this.serverUrl).origin}.`,
        retryable: true,
      });
    }
    return (await this.#parseResponse(response)) as T;
  }

  /** GET /health/live (unauthenticated). */
  healthLive(): Promise<unknown> {
    return this.request<unknown>("/health/live", { auth: false });
  }

  /** GET /api/v1/projects?limit=50 with the scoped PAT. */
  async listProjects(): Promise<ListEnvelope<ProjectSummary>> {
    const data = await this.request<unknown>(PROJECTS_PATH);
    if (!isRecord(data) || !Array.isArray(data.items)) {
      throw new ApiError({
        status: 502,
        code: "invalid_response",
        message: "Atrium returned an unexpected projects response.",
      });
    }
    const items = data.items.filter(
      (item): item is ProjectSummary => isRecord(item) && typeof item.id === "string",
    );
    return {
      items,
      ...(typeof data.next_cursor === "string" || data.next_cursor === null
        ? { next_cursor: data.next_cursor }
        : {}),
      ...(typeof data.has_more === "boolean" ? { has_more: data.has_more } : {}),
    };
  }

  /** Health probe followed by an authenticated projects request; proves server + PAT work. */
  async testConnection(): Promise<ConnectionTestResult> {
    const health = await this.healthLive();
    const projects = await this.listProjects();
    const serverTime =
      isRecord(health) && typeof health.server_time === "string" ? health.server_time : null;
    return { ok: true, server_time: serverTime, projects: projects.items };
  }

  /**
   * Upload one capture draft (annotated screenshot) as multipart form data. Idempotency-Key and
   * X-Request-Id are UUIDv7 per docs/CONTRACTS.md §1.4. The PAT travels only in the header.
   */
  async submitCapture(input: SubmitCaptureInput): Promise<SubmitCaptureResult> {
    const projectId = String(input.projectId ?? "").trim();
    if (!projectId) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A project is required to send a capture.",
      });
    }
    const form = new FormData();
    form.append("capture", JSON.stringify(input.submission));
    form.append("image", input.imageBlob, "capture.png");
    const data = await this.request<unknown>(
      `/api/v1/projects/${encodeURIComponent(projectId)}/captures`,
      {
        method: "POST",
        body: form,
        headers: {
          "Idempotency-Key": input.idempotencyKey ?? this.#newId(),
          "X-Request-Id": this.#newId(),
        },
      },
    );
    return isRecord(data) ? data : {};
  }
}
