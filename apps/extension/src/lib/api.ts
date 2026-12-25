/**
 * Atrium HTTP client used only from the background service worker. The PAT is sent as
 * `Authorization: Bearer` (never cookies/query/logs) and kept out of error messages.
 *
 * Endpoints align with the P5-02 visual API (crates/atrium-contracts/src/visual.rs and
 * crates/atrium-server/src/visual/api.rs):
 *   GET  /health/live                                     liveness (no auth)
 *   GET  /api/v1/auth/me                                  PAT profile/scopes/project roles (Bearer)
 *   GET  /api/v1/projects?limit=50                        bounded project list (Bearer)
 *   GET  /api/v1/projects/{project_id}/tasks?limit=50     bounded task list (Bearer)
 *   POST /api/v1/projects/{project_id}/captures           multipart `metadata` JSON + `media` file
 *   POST /api/v1/projects/{project_id}/captures/uploads   upload caps/limits init (JSON)
 *   POST /api/v1/captures/{capture_id}/task               create task from capture (JSON)
 *   POST /api/v1/captures/{capture_id}/attach             attach capture to an existing task (JSON)
 *   POST /api/v1/tasks/{task_id}/rounds                   create round for task metadata (JSON)
 */
import { newUuidV7, type Annotation, type Viewport } from "@atrium/annotations";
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
  readonly retryAfterMs: number | null;

  constructor(init: ApiErrorInit) {
    super(redactSecrets(init.message || `Atrium API returned ${init.status}.`));
    this.name = "ApiError";
    this.status = init.status;
    this.code = init.code;
    this.requestId = init.requestId;
    this.retryable = init.retryable === true;
    this.details = init.details;
    this.retryAfterMs = extractRetryAfterMs(init.details);
  }
}

function extractRetryAfterMs(details: unknown): number | null {
  if (isRecord(details)) {
    const value = details.retry_after_ms;
    if (typeof value === "number" && Number.isFinite(value) && value >= 0) return value;
    if (typeof value === "string" && value.trim() !== "") {
      const parsed = Number(value);
      if (Number.isFinite(parsed) && parsed >= 0) return parsed;
    }
  }
  return null;
}

/** True when a request failure is safe to queue/retry automatically. */
export function isRetryableApiError(error: unknown): boolean {
  if (!(error instanceof ApiError)) return false;
  if (error.retryable) return true;
  if (error.status === 0 && error.code === "network_error") return true;
  return error.status === 429 || error.status === 503 || error.status === 502 || error.status === 504;
}

export interface ProjectSummary {
  id: string;
  name?: string;
  slug?: string;
  role?: string | null;
  status?: string | null;
  [key: string]: unknown;
}

export interface ListEnvelope<T> {
  items: T[];
  next_cursor?: string | null;
  has_more?: boolean;
}

export interface AuthMeResult {
  kind: string | null;
  account_id: string | null;
  display_name: string | null;
  email: string | null;
  scopes: string[];
  read_only: boolean;
  token_id: string | null;
  project_ids: string[];
  available_projects: ProjectSummary[];
  server_time: string | null;
}

export interface ConnectionTestResult {
  ok: true;
  server_time: string | null;
  auth: AuthMeResult;
  projects: ProjectSummary[];
}

export interface TaskSummary {
  id: string;
  title: string;
  kind?: string;
  status?: string;
}

export interface CaptureMediaInput {
  width: number;
  height: number;
  duration_ms?: number;
  fps?: number;
  frame_count?: number;
}

/**
 * Strict metadata JSON part for `POST /api/v1/projects/{project_id}/captures`
 * (P5-02 `CaptureUploadMetadata`): server-generated ids/timestamps/artifact metadata are omitted.
 */
export interface CaptureUploadMetadata {
  schema_version: 1;
  kind: "screenshot" | "video" | "trace";
  source: "extension" | "desktop";
  url?: string;
  page_title?: string;
  viewport: Viewport;
  media: CaptureMediaInput;
  annotations: Annotation[];
  summary?: string;
  task_id?: string;
  run_id?: string;
  round_kind?: "intake" | "revision";
  source_client?: string;
}

export interface SubmitCaptureInput {
  projectId: string;
  submission: CaptureUploadMetadata;
  /** Screenshot PNG (kept for the P5-03 flow; alias of mediaBlob). */
  imageBlob?: Blob;
  /** Media part for screenshot/video/trace uploads (P5-04 video reuse). */
  mediaBlob?: Blob;
  mediaFilename?: string;
  /** Optional trace JSON part for trace captures (P5-04). */
  traceBlob?: Blob;
  traceFilename?: string;
  idempotencyKey?: string;
}

export interface SubmitCaptureResult {
  capture_id: string;
  round_id: string | null;
  capture: Record<string, unknown> | null;
  round: Record<string, unknown> | null;
  uploaded_parts: unknown[];
}

export interface ApprovedDraft { turn_id: string; documentation: string; acceptance_criteria: string }
export interface Question { request_id: string; question: string; draft: boolean }
export interface Turn extends Partial<ApprovedDraft> {
  turn_id: string; question: string; answer?: string; draft: boolean; status: string;
}
export interface Conversation { project_id: string; capture_id: string; turns: Turn[] }
export interface CreateTaskFromCaptureInput {
  approved_draft?: ApprovedDraft;
  title: string;
  description?: string;
  kind?: string;
  priority?: number;
  acceptance_criteria?: string;
  retry_guidance?: string;
  role_key?: string;
  round_id?: string;
}

export interface CreateTaskFromCaptureResult {
  task_id: string;
  task_title: string;
  round_id: string | null;
  link: Record<string, unknown> | null;
  raw: Record<string, unknown>;
}

export interface AttachCaptureInput {
  task_id: string;
  kind?: "intake" | "revision";
  summary?: string;
}

export interface CreateRoundInput {
  capture_id: string;
  kind?: "intake" | "revision";
  summary?: string;
}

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
const MAX_PAGE_ITEMS = 200;

function parseAuthMe(data: unknown): AuthMeResult {
  if (!isRecord(data)) {
    throw new ApiError({
      status: 502,
      code: "invalid_response",
      message: "Atrium returned an unexpected auth/me response.",
    });
  }
  const account = isRecord(data.account) ? data.account : {};
  const principal = isRecord(data.principal) ? data.principal : {};
  const scopes = Array.isArray(principal.scopes)
    ? principal.scopes.filter((item): item is string => typeof item === "string")
    : [];
  const project_ids = Array.isArray(principal.project_ids)
    ? principal.project_ids.filter((item): item is string => typeof item === "string")
    : [];
  const availableRaw = Array.isArray(data.available_projects) ? data.available_projects : [];
  const available_projects = availableRaw
    .filter((item): item is Record<string, unknown> => isRecord(item) && typeof item.id === "string")
    .slice(0, MAX_PAGE_ITEMS)
    .map((item) => ({
      id: item.id as string,
      ...(typeof item.name === "string" ? { name: item.name } : {}),
      ...(typeof item.slug === "string" ? { slug: item.slug } : {}),
      ...(typeof item.role === "string" ? { role: item.role } : {}),
      ...(typeof item.status === "string" ? { status: item.status } : {}),
    }));
  return {
    kind: typeof principal.kind === "string" ? principal.kind : null,
    account_id:
      typeof principal.account_id === "string"
        ? principal.account_id
        : typeof account.id === "string"
          ? account.id
          : null,
    display_name: typeof account.display_name === "string" ? account.display_name : null,
    email: typeof account.email === "string" ? account.email : null,
    scopes,
    read_only: principal.read_only === true,
    token_id: typeof principal.token_id === "string" ? principal.token_id : null,
    project_ids,
    available_projects,
    server_time: typeof data.server_time === "string" ? data.server_time : null,
  };
}

function parseProjectItems(data: unknown): ProjectSummary[] {
  if (!isRecord(data) || !Array.isArray(data.items)) {
    throw new ApiError({
      status: 502,
      code: "invalid_response",
      message: "Atrium returned an unexpected projects response.",
    });
  }
  return data.items
    .filter((item): item is Record<string, unknown> => isRecord(item) && typeof item.id === "string")
    .slice(0, MAX_PAGE_ITEMS)
    .map((item) => ({
      id: item.id as string,
      ...(typeof item.name === "string" ? { name: item.name } : {}),
      ...(typeof item.slug === "string" ? { slug: item.slug } : {}),
      ...(typeof item.status === "string" ? { status: item.status } : {}),
      ...(typeof item.role === "string" ? { role: item.role } : {}),
    }));
}

function mergeProjects(
  listed: ProjectSummary[],
  available: ProjectSummary[],
): ProjectSummary[] {
  const roles = new Map<string, string | null | undefined>();
  for (const item of available) roles.set(item.id, item.role ?? null);
  const source = listed.length > 0 ? listed : available;
  const seen = new Set<string>();
  const merged: ProjectSummary[] = [];
  for (const item of source) {
    if (seen.has(item.id)) continue;
    seen.add(item.id);
    const role = roles.has(item.id) ? roles.get(item.id) : item.role;
    merged.push({ ...item, ...(role !== undefined ? { role: role ?? null } : {}) });
    if (merged.length >= 100) break;
  }
  return merged;
}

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
      const headerRetry = Number(response.headers.get("retry-after"));
      const details =
        envelope && envelope.details !== undefined
          ? envelope.details
          : Number.isFinite(headerRetry) && headerRetry > 0
            ? { retry_after_ms: Math.round(headerRetry * 1000) }
            : undefined;
      const withRetry =
        isRecord(details) && details.retry_after_ms === undefined && Number.isFinite(headerRetry) && headerRetry > 0
          ? { ...details, retry_after_ms: Math.round(headerRetry * 1000) }
          : details;
      throw new ApiError({
        status: response.status,
        code,
        message: redactSecrets(rawMessage, [this.#token]),
        requestId:
          envelope && typeof envelope.request_id === "string" ? envelope.request_id : undefined,
        retryable: envelope ? envelope.retryable === true : false,
        details: withRetry,
      });
    }
    return data;
  }

  async request<T>(path: string, options: RequestOptions = {}): Promise<T> {
    if (typeof path !== "string" || !path.startsWith("/") || path.startsWith("//")) {
      throw new ApiError({
        status: 400,
        code: "malformed_request",
        message: "Invalid Atrium API path.",
      });
    }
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

  /** GET /api/v1/auth/me with the scoped PAT (profile, scopes, project roles). */
  async getMe(): Promise<AuthMeResult> {
    return parseAuthMe(await this.request<unknown>("/api/v1/auth/me"));
  }

  /** GET /api/v1/projects?limit=50 with the scoped PAT. */
  async listProjects(): Promise<ListEnvelope<ProjectSummary>> {
    const data = await this.request<unknown>(PROJECTS_PATH);
    return { items: parseProjectItems(data) };
  }

  /**
   * Health probe followed by authenticated `/api/v1/auth/me` and bounded project list; proves
   * server + PAT work and returns profile/project roles for the side panel.
   */
  async testConnection(): Promise<ConnectionTestResult> {
    const health = await this.healthLive();
    const auth = await this.getMe();
    const projects = await this.listProjects();
    const serverTime =
      isRecord(health) && typeof health.server_time === "string"
        ? health.server_time
        : auth.server_time;
    return {
      ok: true,
      server_time: serverTime,
      auth,
      projects: mergeProjects(projects.items, auth.available_projects),
    };
  }

  /** GET /api/v1/projects/{project_id}/tasks?limit=50 bounded task list for intake. */
  async listTasks(projectId: string, limit = 50): Promise<TaskSummary[]> {
    const id = String(projectId ?? "").trim();
    if (!id) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A project is required to list tasks.",
      });
    }
    const capped = Math.min(Math.max(Math.trunc(limit), 1), 200);
    const data = await this.request<unknown>(
      `/api/v1/projects/${encodeURIComponent(id)}/tasks?limit=${capped}`,
    );
    if (!isRecord(data) || !Array.isArray(data.items)) {
      throw new ApiError({
        status: 502,
        code: "invalid_response",
        message: "Atrium returned an unexpected tasks response.",
      });
    }
    return data.items
      .filter((item): item is Record<string, unknown> => isRecord(item) && typeof item.id === "string")
      .slice(0, 100)
      .map((item) => ({
        id: item.id as string,
        title: typeof item.title === "string" ? item.title : (item.id as string),
        ...(typeof item.kind === "string" ? { kind: item.kind } : {}),
        ...(typeof item.status === "string" ? { status: item.status } : {}),
      }));
  }

  /**
   * POST /api/v1/projects/{project_id}/captures multipart upload per P5-02: `metadata` JSON part
   * first, then `media` file part. Idempotency-Key and X-Request-Id are UUIDv7. The PAT travels
   * only in the Authorization header; no cookies.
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
    const media = input.mediaBlob ?? input.imageBlob;
    if (!media && input.submission.kind !== "trace") {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "Capture media is required.",
      });
    }
    if (input.submission.kind === "trace" && !input.traceBlob && !media) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A trace or media part is required for trace captures.",
      });
    }
    const form = new FormData();
    // P5-02 server expects the `metadata` JSON part first, then media/trace parts.
    form.append("metadata", JSON.stringify(input.submission));
    if (media) {
      const filename =
        input.mediaFilename ??
        (input.submission.kind === "video" ? "capture.webm" : "capture.png");
      form.append("media", media, filename);
    }
    if (input.traceBlob) {
      form.append("trace", input.traceBlob, input.traceFilename ?? "trace.json");
    }
    const idempotencyKey = (input.idempotencyKey ?? this.#newId()).trim();
    if (!idempotencyKey || idempotencyKey.length > 200) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "Idempotency key must be 1..200 characters.",
      });
    }
    const data = await this.request<unknown>(
      `/api/v1/projects/${encodeURIComponent(projectId)}/captures`,
      {
        method: "POST",
        body: form,
        headers: {
          "Idempotency-Key": idempotencyKey,
          "X-Request-Id": this.#newId(),
        },
      },
    );
    if (!isRecord(data)) {
      throw new ApiError({
        status: 502,
        code: "invalid_response",
        message: "Atrium returned an unexpected capture response.",
      });
    }
    const capture = isRecord(data.capture) ? data.capture : null;
    const round = isRecord(data.round) ? data.round : null;
    const captureId =
      capture && typeof capture.id === "string"
        ? capture.id
        : typeof data.capture_id === "string"
          ? data.capture_id
          : null;
    if (!captureId) {
      throw new ApiError({
        status: 502,
        code: "invalid_response",
        message: "Atrium did not return a capture id.",
      });
    }
    const roundId =
      round && typeof round.id === "string"
        ? round.id
        : typeof data.round_id === "string"
          ? data.round_id
          : null;
    return {
      capture_id: captureId,
      round_id: roundId,
      capture,
      round,
      uploaded_parts: Array.isArray(data.uploaded_parts) ? data.uploaded_parts : [],
    };
  }

  /** POST /api/v1/projects/{project_id}/captures/uploads — fetch caps/limits before upload. */
  async initUpload(
    projectId: string,
    input: { kind: "screenshot" | "video" | "trace"; source: "extension" | "desktop"; declared_size_bytes?: number },
  ): Promise<Record<string, unknown>> {
    const id = String(projectId ?? "").trim();
    if (!id) {
      throw new ApiError({ status: 422, code: "validation_failed", message: "A project is required." });
    }
    const data = await this.request<unknown>(
      `/api/v1/projects/${encodeURIComponent(id)}/captures/uploads`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Request-Id": this.#newId(),
        },
        body: JSON.stringify(input),
      },
    );
    return isRecord(data) ? data : {};
  }

  async conversation(project: string, capture: string, question?: Question): Promise<Conversation> {
    const data = await this.request<Conversation>(
      `/api/v1/projects/${encodeURIComponent(project)}/captures/${encodeURIComponent(capture)}/conversation`,
      question ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(question) } : { method: "GET" },
    );
    if (data.project_id !== project || data.capture_id !== capture || !Array.isArray(data.turns)) {
      throw new ApiError({ status: 502, code: "invalid_response", message: "Invalid discussion response." });
    }
    return data;
  }

  /** POST /api/v1/captures/{capture_id}/task — create a task from an uploaded capture. */
  async createTaskFromCapture(
    captureId: string,
    input: CreateTaskFromCaptureInput,
  ): Promise<CreateTaskFromCaptureResult> {
    const id = String(captureId ?? "").trim();
    const title = String(input.title ?? "").trim();
    if (!id) {
      throw new ApiError({ status: 422, code: "validation_failed", message: "A capture is required." });
    }
    if (!title) {
      throw new ApiError({ status: 422, code: "validation_failed", message: "A task title is required." });
    }
    const body: Record<string, unknown> = { title };
    for (const key of ["approved_draft", "description", "kind", "priority", "acceptance_criteria", "retry_guidance", "role_key", "round_id"] as const) {
      const value = input[key];
      if (value !== undefined && value !== "") body[key] = value;
    }
    const data = await this.request<unknown>(
      `/api/v1/captures/${encodeURIComponent(id)}/task`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "Idempotency-Key": input.approved_draft ? `capture-chat:${input.approved_draft.turn_id}` : this.#newId(),
          "X-Request-Id": this.#newId(),
        },
        body: JSON.stringify(body),
      },
    );
    if (!isRecord(data) || !isRecord(data.task) || typeof data.task.id !== "string") {
      throw new ApiError({
        status: 502,
        code: "invalid_response",
        message: "Atrium returned an unexpected task response.",
      });
    }
    return {
      task_id: data.task.id,
      task_title: typeof data.task.title === "string" ? data.task.title : title,
      round_id: isRecord(data.round) && typeof data.round.id === "string" ? data.round.id : null,
      link: isRecord(data.link) ? data.link : null,
      raw: data,
    };
  }

  /** POST /api/v1/captures/{capture_id}/attach — attach an existing capture to a task. */
  async attachCaptureToTask(
    captureId: string,
    input: AttachCaptureInput,
  ): Promise<Record<string, unknown>> {
    const id = String(captureId ?? "").trim();
    const taskId = String(input.task_id ?? "").trim();
    if (!id || !taskId) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A capture and task are required.",
      });
    }
    const body: Record<string, unknown> = { task_id: taskId };
    if (input.kind) body.kind = input.kind;
    if (input.summary) body.summary = input.summary;
    const data = await this.request<unknown>(`/api/v1/captures/${encodeURIComponent(id)}/attach`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "Idempotency-Key": this.#newId(),
        "X-Request-Id": this.#newId(),
      },
      body: JSON.stringify(body),
    });
    return isRecord(data) ? data : {};
  }

  /** POST /api/v1/tasks/{task_id}/rounds — attach an existing capture as a round metadata. */
  async createRoundForTask(
    taskId: string,
    input: CreateRoundInput,
  ): Promise<Record<string, unknown>> {
    const id = String(taskId ?? "").trim();
    const captureId = String(input.capture_id ?? "").trim();
    if (!id || !captureId) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A task and capture are required.",
      });
    }
    const body: Record<string, unknown> = { capture_id: captureId };
    if (input.kind) body.kind = input.kind;
    if (input.summary) body.summary = input.summary;
    const data = await this.request<unknown>(`/api/v1/tasks/${encodeURIComponent(id)}/rounds`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "Idempotency-Key": this.#newId(),
        "X-Request-Id": this.#newId(),
      },
      body: JSON.stringify(body),
    });
    return isRecord(data) ? data : {};
  }
}
