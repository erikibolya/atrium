/**
 * Atrium HTTP client used only from the background service worker. The PAT is sent as
 * `Authorization: Bearer` (never cookies/query/logs) and kept out of error messages.
 *
 * Endpoints align with the P5-02 visual API (crates/atrium-contracts/src/visual.rs and
 * crates/atrium-server/src/visual/api.rs):
 *   GET  /health/live                                     liveness (no auth)
 *   GET  /api/v1/auth/me                                  PAT profile/scopes/project roles (Bearer)
 *   GET  /api/v1/projects?limit=50                        bounded project list (Bearer)
 *   GET  /api/v1/projects/{project_id}/tasks?limit=50     bounded list or explicit search (Bearer)
 *   GET  /api/v1/tasks/{id}                               verify a saved destination (Bearer)
 *   GET/POST /api/v1/{tasks|rounds}/{id}/comments         receipt discussion (Bearer)
 *   POST /api/v1/projects/{project_id}/captures           multipart `metadata` JSON + `media` file
 *   POST /api/v1/projects/{project_id}/captures/uploads   upload caps/limits init (JSON)
 *   POST /api/v1/captures/{capture_id}/task               create task from capture (JSON)
 *   POST /api/v1/captures/{capture_id}/attach             attach capture to an existing task (JSON)
 *   POST /api/v1/tasks/{task_id}/rounds                   create round for task metadata (JSON)
 */
import { isUuidV7, newUuidV7, SHA256_PATTERN, type Annotation, type Viewport } from "@atrium/annotations";
import { normalizeServerUrl } from "./config.ts";
import { mediaDigest } from "./media-digest.ts";
import { isRecord } from "./messages.ts";
import type { UploadReceipt } from "./offline.ts";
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
  if (error.code === "invalid_response") return false;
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
  global_role?: "owner" | "admin" | "member";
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
  signal?: AbortSignal;
  onResponse?: () => void;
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

type IntakeSource = Pick<UploadReceipt, "project_id" | "capture_id" | "account_id" | "round_id">;

interface IntakeLink {
  task_id: string;
  round_id: string;
}

export interface CreateTaskFromCaptureResult extends IntakeLink {
  task_title: string;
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
  timeoutMs?: number;
}

interface RequestOptions {
  signal?: AbortSignal;
  onResponse?: () => void;
  method?: string;
  headers?: Record<string, string>;
  body?: BodyInit;
  auth?: boolean;
  taskSearch?: string;
  commentCursor?: string;
}

const PROJECTS_PATH = "/api/v1/projects?limit=50";
const MAX_PAGE_ITEMS = 200;
// Rust accepts 2 MiB metadata by default; returned annotations include server fields.
const MAX_RESPONSE_BYTES = 8 * 1024 * 1024;

function invalidResponse(): never {
  throw new ApiError({ status: 502, code: "invalid_response", message: "Invalid Atrium response." });
}

// Query values never become part of a route or an arbitrary query string.
// The panel sends a search only on explicit submit; reject sensitive text before
// it can appear in the server's request URL.
export function validTaskSearch(value: unknown, token: string): value is string {
  return typeof value === "string" && value.length <= 400 && value.trim() !== "" &&
    !/[\u0000-\u001f\u007f\uD800-\uDFFF]/u.test(value) && [...value].length <= 200 &&
    redactSecrets(value, [token]) === value;
}

function querySuffix(path: string, options: RequestOptions, token: string): string {
  const { taskSearch, commentCursor } = options;
  if (taskSearch === undefined && commentCursor === undefined) return "";
  if (options.auth !== false && (options.method ?? "GET") === "GET" && !options.body) {
    if (commentCursor === undefined && validTaskSearch(taskSearch, token) &&
        /^\/api\/v1\/projects\/[a-f0-9-]+\/tasks\?limit=\d+$/i.test(path) && isUuidV7(path.split("/")[4])) {
      return `&${new URLSearchParams({ q: taskSearch.trim() })}`;
    }
    if (taskSearch === undefined && typeof commentCursor === "string" && /^[A-Za-z0-9_-]{1,1024}$/.test(commentCursor) &&
        redactSecrets(commentCursor, [token]) === commentCursor &&
        /^\/api\/v1\/(?:tasks|rounds)\/[a-f0-9-]+\/comments\?limit=50$/i.test(path) && isUuidV7(path.split("/")[4])) {
      return `&cursor=${commentCursor}`;
    }
  }
  throw new ApiError({ status: 422, code: "validation_failed", message: "Invalid search or page request." });
}

// TaskView also contains private descriptions, guidance, role and run details.
// Only a validated summary of a non-Studio task can cross into the side panel.
function taskSummary(value: unknown, projectId: string, token: string): TaskSummary | undefined {
  if (!isRecord(value) || "error" in value || value.project_id !== projectId) return;
  const { id, title, kind, status } = value;
  if (!isUuidV7(id) || typeof title !== "string" || !title.trim() || title.length > 400 ||
      typeof kind !== "string" || !["implementation", "audit", "visual_task"].includes(kind) ||
      typeof status !== "string" || !["backlog", "ready", "running", "review", "done", "blocked", "cancelled"].includes(status)) return;
  return { id, title: redactSecrets(title, [token]), kind, status };
}

function intakeHeaders(source: IntakeSource, requestId: string) {
  if (!isUuidV7(source.capture_id) || !isUuidV7(source.project_id) || !isUuidV7(source.account_id) ||
      !isUuidV7(source.round_id) || source.capture_id === source.round_id) {
    throw new ApiError({ status: 422, code: "validation_failed", message: "Invalid capture receipt." });
  }
  // The key survives worker suspension and a lost response. The server
  // enforces a single action across both routes even after the replay TTL.
  return {
    "Content-Type": "application/json",
    "Idempotency-Key": `extension-task:${source.capture_id}`,
    "X-Request-Id": requestId,
  };
}

function intakeRound(
  round: unknown, source: IntakeSource, taskId: string, kind: string, first: boolean,
): IntakeLink {
  if (!isRecord(round) || "error" in round || !isUuidV7(round.id) ||
      [source.capture_id, source.round_id, taskId].includes(round.id) ||
      round.project_id !== source.project_id || round.capture_id !== source.capture_id ||
      round.task_id !== taskId || round.schema_version !== 1 || round.run_id !== null ||
      round.kind !== kind || round.status !== "submitted" ||
      typeof round.round_number !== "number" || !Number.isSafeInteger(round.round_number) || round.round_number < 1 ||
      (first && round.round_number !== 1) ||
      (round.round_number === 1 ? round.previous_round_id !== null :
        !isUuidV7(round.previous_round_id) || [round.id, source.round_id].includes(round.previous_round_id))) {
    invalidResponse();
  }
  return { task_id: taskId, round_id: round.id };
}

function retryHeaderMs(value: string | null): number | null {
  if (!value) return null;
  if (/^\d+$/.test(value)) {
    const ms = Number(value) * 1000;
    return Number.isSafeInteger(ms) ? ms : null;
  }
  // Date.parse also accepts numbers, signed delays and fractional seconds as dates.
  if (!/^[A-Za-z]{3,9}[, ]/.test(value)) return null;
  const date = Date.parse(value);
  return Number.isFinite(date) ? Math.max(0, date - Date.now()) : null;
}

async function readBody(response: Response, signal: AbortSignal): Promise<string> {
  if (!response.body) return "";
  const reader = response.body.getReader();
  const cancel = () => { void reader.cancel().catch(() => {}); };
  signal.addEventListener("abort", cancel, { once: true });
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let bytes = 0;
  let text = "";
  try {
    if (Number(response.headers.get("content-length")) > MAX_RESPONSE_BYTES) invalidResponse();
    while (true) {
      const { value, done } = await reader.read();
      signal.throwIfAborted();
      if (done) break;
      bytes += value.byteLength;
      if (bytes > MAX_RESPONSE_BYTES) invalidResponse();
      text += decoder.decode(value, { stream: true });
    }
    return text + decoder.decode();
  } catch (error) {
    cancel();
    throw error;
  } finally {
    signal.removeEventListener("abort", cancel);
    reader.releaseLock();
  }
}

function parseAuthMe(data: unknown): AuthMeResult {
  if (!isRecord(data)) {
    throw new ApiError({
      status: 502,
      code: "invalid_response",
      message: "Atrium returned an unexpected auth/me response.",
    });
  }
  const { account, principal } = data;
  if (!isRecord(account) || !isUuidV7(account.id) || account.status !== "active" || !isRecord(principal) ||
      principal.kind !== "pat" || principal.account_id !== account.id || !isUuidV7(principal.token_id) ||
      typeof principal.read_only !== "boolean" || !Array.isArray(principal.scopes) ||
      !principal.scopes.every(scope => typeof scope === "string" && /^[a-z][a-z0-9_]*:(?:\*|[a-z][a-z0-9_]*)$/.test(scope)) ||
      !Array.isArray(principal.project_ids) || !principal.project_ids.every(isUuidV7)) invalidResponse();
  const available_projects = parseProjectItems({ items: data.available_projects });
  const allowed = new Set(principal.project_ids);
  if (available_projects.some(project => !allowed.has(project.id) || !project.status)) invalidResponse();
  const role = account.global_role;
  if ((role !== "owner" && role !== "admin" && role !== "member") ||
      (principal.global_role !== undefined && principal.global_role !== role)) invalidResponse();
  return {
    kind: principal.kind,
    account_id: account.id,
    global_role: role,
    display_name: typeof account.display_name === "string" ? account.display_name : null,
    email: typeof account.email === "string" ? account.email : null,
    scopes: principal.scopes,
    read_only: principal.read_only,
    token_id: principal.token_id,
    project_ids: principal.project_ids,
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
  const seen = new Set<string>();
  return data.items.slice(0, MAX_PAGE_ITEMS).map((item) => {
    if (!isRecord(item) || !isUuidV7(item.id) || typeof item.name !== "string" || !item.name.trim() ||
        seen.has(item.id) || ("slug" in item && typeof item.slug !== "string") ||
        ("status" in item && item.status !== "active" && item.status !== "archived") ||
        ("role" in item && !["manager", "member", "tester", "viewer"].includes(item.role as string))) invalidResponse();
    seen.add(item.id);
    return {
      id: item.id,
      name: item.name,
      ...(typeof item.slug === "string" ? { slug: item.slug } : {}),
      ...(typeof item.status === "string" ? { status: item.status } : {}),
      ...(typeof item.role === "string" ? { role: item.role } : {}),
    };
  });
}

function mergeProjects(
  listed: ProjectSummary[],
  available: ProjectSummary[],
): ProjectSummary[] {
  const access = new Map(available.map(item => [item.id, item]));
  const source = listed.length > 0 ? listed : available;
  const merged: ProjectSummary[] = [];
  for (const item of source) {
    const membership = access.get(item.id);
    // The project catalogue supplies display metadata. Only /auth/me grants a role.
    const role = membership?.role ?? null;
    const status = membership?.status === "archived" ? "archived" : item.status ?? membership?.status;
    merged.push({ ...item, role, ...(status && { status }) });
    if (merged.length >= 100) break;
  }
  return merged;
}

function checkFields(record: Record<string, unknown>, expected: Record<string, unknown>) {
  for (const [key, value] of Object.entries(expected)) {
    if (key in record && record[key] !== value) invalidResponse();
  }
}

function validTiming({ kind, media }: CaptureUploadMetadata): boolean {
  const { duration_ms, fps, frame_count } = media;
  if (kind !== "video") return duration_ms === undefined && fps === undefined && frame_count === undefined;
  return duration_ms !== undefined && Number.isSafeInteger(duration_ms) && duration_ms > 0 &&
    (!("fps" in media) || (typeof fps === "number" && Number.isFinite(fps) && fps > 0)) &&
    (!("frame_count" in media) || (typeof frame_count === "number" && Number.isSafeInteger(frame_count) && frame_count > 0));
}

async function checkArtifacts(
  capture: Record<string, unknown>, round: Record<string, unknown>, parts: unknown[],
  submission: CaptureUploadMetadata, media: Blob | undefined, trace: Blob | undefined,
) {
  const expected = [
    ...(media ? [{ name: "media", kind: submission.kind === "video" ? "video" : "screenshot",
      mime: media.type.split(";")[0], size: media.size }] : []),
    // Rust canonicalizes and scrubs the trace. Its stored size and hash can change.
    ...(trace ? [{ name: "trace", kind: "trace", mime: "application/json", size: undefined }] : []),
  ];
  const artifacts = round.artifacts;
  if ((parts.length && parts.length !== expected.length) ||
      ("artifacts" in round && (!Array.isArray(artifacts) || artifacts.length !== expected.length))) invalidResponse();
  if (!trace && "trace_artifact_id" in capture && capture.trace_artifact_id !== null) invalidResponse();
  const ids = new Set<string>();
  let mediaSha256: string | undefined;
  for (const [index, item] of expected.entries()) {
    const refs: Record<string, unknown>[] = [];
    if (parts.length) {
      const part = parts[index];
      if (!isRecord(part) || part.part_name !== item.name || !isUuidV7(part.artifact_id)) invalidResponse();
      refs.push(part);
    }
    if (Array.isArray(artifacts)) {
      const artifact = artifacts[index];
      if (!isRecord(artifact) || artifact.kind !== item.kind || !isUuidV7(artifact.artifact_id)) invalidResponse();
      refs.push(artifact);
    }
    if (index === 0 && "media" in capture) {
      const value = capture.media;
      if (!isRecord(value) || !("width" in value && "height" in value)) invalidResponse();
      checkFields(value, {
        width: submission.media.width, height: submission.media.height,
        duration_ms: submission.media.duration_ms ?? null, fps: submission.media.fps ?? null,
        frame_count: submission.media.frame_count ?? null,
      });
      refs.push(value);
    }
    if (item.name === "trace" && "trace_artifact_id" in capture) refs.push({ artifact_id: capture.trace_artifact_id });
    const fields: Record<string, unknown> = {};
    if (item.mime) fields.mime = item.mime;
    if (item.size !== undefined) fields.size_bytes = item.size;
    for (const ref of refs) {
      checkFields(ref, fields);
      for (const key of ["artifact_id", "mime", "size_bytes", "sha256"]) {
        if (key in ref) fields[key] = ref[key];
      }
    }
    if ("artifact_id" in fields) {
      if (!isUuidV7(fields.artifact_id) || ids.has(fields.artifact_id)) invalidResponse();
      ids.add(fields.artifact_id);
    }
    if ("sha256" in fields && (typeof fields.sha256 !== "string" || !SHA256_PATTERN.test(fields.sha256))) invalidResponse();
    if ("size_bytes" in fields && (!Number.isSafeInteger(fields.size_bytes) || Number(fields.size_bytes) <= 0)) invalidResponse();
    if (item.name === "media" && typeof fields.sha256 === "string") mediaSha256 = fields.sha256;
  }
  // Validate all references (including the scrubbed trace) before reading large media.
  if (media && mediaSha256 && await mediaDigest(media) !== mediaSha256) invalidResponse();
}

// Only this receipt permits the router to discard local media. P5-02 fixtures can omit
// metadata, but a supplied field must agree with the request and both flattened views.
async function uploadReceipt(
  data: unknown, projectId: string, submission: CaptureUploadMetadata,
  media: Blob | undefined, trace: Blob | undefined, origin: string,
): Promise<SubmitCaptureResult> {
  if (!isRecord(data) || !isRecord(data.capture) || !isRecord(data.round) || "error" in data) invalidResponse();
  const { capture, round } = data;
  if (!isUuidV7(capture.id) || !isUuidV7(round.id) || capture.id === round.id) invalidResponse();
  const shared = {
    project_id: projectId, task_id: submission.task_id ?? null, run_id: submission.run_id ?? null,
    capture_id: capture.id, round_id: round.id, schema_version: 1, source: submission.source,
    source_client: submission.source_client ?? null, round_kind: submission.round_kind ?? "intake",
    origin, server_origin: origin,
  };
  for (const view of [data, capture, round]) checkFields(view, shared);
  checkFields(capture, { kind: submission.kind, status: "submitted" });
  checkFields(round, { kind: shared.round_kind, status: "submitted" });
  if ("link" in data) {
    if (!isRecord(data.link) || !submission.task_id) invalidResponse();
    checkFields(data.link, shared);
  }
  if ("url" in capture && capture.url !== (submission.url ?? null)) {
    // Server-side sanitization may remove secrets from the URL.
    try {
      if (!submission.url || typeof capture.url !== "string" ||
          new URL(capture.url).origin !== new URL(submission.url).origin) invalidResponse();
    } catch { invalidResponse(); }
  }
  if ("viewport" in capture) {
    if (!isRecord(capture.viewport)) invalidResponse();
    checkFields(capture.viewport, { ...submission.viewport });
  }
  if ("annotations" in capture) {
    // Rust preserves annotation IDs and order, sanitizes notes and adds authors/timestamps.
    if (!Array.isArray(capture.annotations) || capture.annotations.length !== submission.annotations.length ||
        !capture.annotations.every((item, index) => isRecord(item) && isUuidV7(item.id) &&
          item.id === submission.annotations[index]?.id)) invalidResponse();
  }
  const number = "round_number" in round ? round.round_number : capture.round_number;
  if (number !== undefined && (!Number.isSafeInteger(number) || Number(number) < 1 ||
      (!submission.task_id && number !== 1) || ("round_number" in capture && capture.round_number !== number))) invalidResponse();
  const parts = "uploaded_parts" in data ? data.uploaded_parts : [];
  if (!Array.isArray(parts)) invalidResponse();
  await checkArtifacts(capture, round, parts, submission, media, trace);
  return { capture_id: capture.id, round_id: round.id, capture, round, uploaded_parts: parts };
}

export class AtriumApi {
  readonly #base: string;
  readonly #timeoutMs: number | undefined;
  readonly #token: string;
  readonly #fetch: typeof fetch;
  readonly #newId: () => string;

  constructor(options: AtriumApiOptions) {
    this.#base = normalizeServerUrl(options.serverUrl);
    this.#timeoutMs = options.timeoutMs;
    this.#token = String(options.token ?? "");
    this.#fetch =
      options.fetchImpl ??
      ((input: RequestInfo | URL, init?: RequestInit) => globalThis.fetch(input, init));
    this.#newId = options.newId ?? (() => newUuidV7());
  }

  get serverUrl(): string { return this.#base; }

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

  async #parseResponse(response: Response, signal: AbortSignal): Promise<unknown> {
    const text = await readBody(response, signal);
    let data: unknown;
    try {
      data = JSON.parse(text);
    } catch {
      if (response.ok) invalidResponse();
      data = text;
    }
    if (!response.ok) {
      const envelope = isRecord(data) && isRecord(data.error) ? data.error : null;
      const legacy = isRecord(data) && typeof data.error === "string" ? data.error : null;
      const clean = (value: string) => redactSecrets(value, [this.#token]);
      const code = typeof envelope?.code === "string" && /^[a-z][a-z0-9_]{0,63}$/.test(envelope.code)
        && clean(envelope.code) === envelope.code ? envelope.code : `http_${response.status}`;
      const rawMessage =
        envelope && typeof envelope.message === "string"
          ? envelope.message
          : (legacy ??
            (typeof data === "string" && data.trim() ? data.trim() : response.statusText) ??
            `Atrium API returned ${response.status}.`);
      // Only carry known diagnostic fields across the worker boundary. Details can echo
      // arbitrary request data (including in object keys).
      const details: Record<string, unknown> = {};
      const raw = envelope?.details;
      const retry = extractRetryAfterMs(raw) ?? retryHeaderMs(response.headers.get("retry-after"));
      if (retry !== null) details.retry_after_ms = retry;
      if (isRecord(raw) && Array.isArray(raw.issues)) {
        details.issues = raw.issues.slice(0, 32).filter(isRecord).map(issue =>
          Object.fromEntries(["location", "path", "code", "message"].flatMap(key =>
            typeof issue[key] === "string" ? [[key, clean(issue[key]).slice(0, 512)]] : [])));
      }
      if (isRecord(raw) && Number.isSafeInteger(raw.max_bytes)) details.max_bytes = raw.max_bytes;
      throw new ApiError({
        status: response.status,
        code,
        message: rawMessage.length > 4096 ? `Atrium API returned ${response.status}.` : clean(rawMessage),
        requestId: isUuidV7(envelope?.request_id) ? envelope.request_id : undefined,
        retryable: envelope ? envelope.retryable === true : false,
        details: Object.keys(details).length ? details : undefined,
      });
    }
    return data;
  }

  async request<T>(path: string, options: RequestOptions = {}): Promise<T> {
    // Every route uses only literal segments, UUIDs and numeric query parameters.
    if (typeof path !== "string" || !/^\/(?:health\/live|api\/v1\/[a-zA-Z0-9_-]+(?:\/[a-zA-Z0-9_-]+)*(?:\?limit=\d+)?)$/.test(path)) {
      throw new ApiError({
        status: 400,
        code: "malformed_request",
        message: "Invalid Atrium API path.",
      });
    }
    const url = `${this.#base}${path}${querySuffix(path, options, this.#token)}`;
    const headers = this.#headers(options.auth ?? true, options.headers);
    const controller = new AbortController();
    const { signal } = controller;
    const timeout = this.#timeoutMs ?? (options.body instanceof FormData ? 240_000 : 30_000);
    options.signal?.throwIfAborted();
    const abort = () => controller.abort(options.signal?.reason);
    options.signal?.addEventListener("abort", abort, { once: true });
    let timer: ReturnType<typeof setTimeout>;
    const deadline = new Promise<never>((_, reject) => {
      signal.addEventListener("abort", () => reject(signal.reason), { once: true });
      timer = setTimeout(() => {
        reject(new Error("Timeout"));
        controller.abort();
      }, timeout);
    });
    try {
      const operation = this.#fetch(url, {
        method: options.method ?? "GET",
        headers,
        body: options.body,
        credentials: "omit",
        cache: "no-store",
        redirect: "error",
        signal,
      }).then(response => {
        if (signal.aborted || response.redirected || (response.url && response.url !== url) ||
            response.type === "opaqueredirect" || (response.status >= 300 && response.status < 400)) {
          void response.body?.cancel().catch(() => {});
          invalidResponse();
        }
        if (response.ok) options.onResponse?.();
        return this.#parseResponse(response, signal);
      });
      return await Promise.race([operation, deadline]) as T;
    } catch (error) {
      if (error instanceof ApiError) throw error;
      throw new ApiError({
        status: 0,
        code: "network_error",
        message: `Could not reach Atrium at ${new URL(this.#base).origin}.`,
        retryable: true,
      });
    } finally {
      clearTimeout(timer!);
      options.signal?.removeEventListener("abort", abort);
    }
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
    const allowed = new Set(auth.project_ids);
    if (projects.items.some(project => !allowed.has(project.id))) invalidResponse();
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
  async listTasks(projectId: string, limit = 50, taskSearch?: string): Promise<TaskSummary[]> {
    const id = String(projectId ?? "").trim();
    if (!isUuidV7(id)) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A project is required to list tasks.",
      });
    }
    const capped = Math.min(Math.max(Math.trunc(limit), 1), MAX_PAGE_ITEMS);
    const data = await this.request<unknown>(
      `/api/v1/projects/${encodeURIComponent(id)}/tasks?limit=${capped}`,
      { taskSearch },
    );
    if (!isRecord(data) || "error" in data || !Array.isArray(data.items) || data.items.length > capped) {
      throw new ApiError({
        status: 502,
        code: "invalid_response",
        message: "Atrium returned an unexpected tasks response.",
      });
    }
    const tasks = new Map<string, TaskSummary>();
    for (const value of data.items) {
      const task = taskSummary(value, id, this.#token);
      if (task && !tasks.has(task.id)) tasks.set(task.id, task);
      if (tasks.size === 100) break;
    }
    return [...tasks.values()];
  }

  async taskById(projectId: string, taskId: string): Promise<TaskSummary> {
    if (!isUuidV7(projectId) || !isUuidV7(taskId)) {
      throw new ApiError({ status: 422, code: "validation_failed", message: "Invalid task destination." });
    }
    const data = await this.request<unknown>(`/api/v1/tasks/${taskId}`);
    const task = taskSummary(data, projectId, this.#token);
    if (!task || task.id !== taskId) invalidResponse();
    return task;
  }

  /**
   * POST /api/v1/projects/{project_id}/captures multipart upload per P5-02: `metadata` JSON part
   * first, then `media` file part. Idempotency-Key and X-Request-Id are UUIDv7. The PAT travels
   * only in the Authorization header; no cookies.
   */
  async submitCapture(input: SubmitCaptureInput): Promise<SubmitCaptureResult> {
    const projectId = input.projectId;
    const { submission } = input;
    if (!isUuidV7(projectId) || !submission || submission.schema_version !== 1 ||
        !["screenshot", "video", "trace"].includes(submission.kind) ||
        !["extension", "desktop"].includes(submission.source) ||
        (submission.task_id !== undefined && !isUuidV7(submission.task_id)) ||
        (submission.run_id !== undefined && (!submission.task_id || !isUuidV7(submission.run_id))) ||
        (submission.round_kind !== undefined && !["intake", "revision"].includes(submission.round_kind)) ||
        !Array.isArray(submission.annotations) || !submission.annotations.every(item => isUuidV7(item?.id)) ||
        !submission.media || !submission.viewport || !validTiming(submission) ||
        ![submission.media.width, submission.media.height, submission.viewport.width, submission.viewport.height]
          .every(n => Number.isSafeInteger(n) && n > 0)) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "Invalid capture metadata or project.",
      });
    }
    const media = input.mediaBlob ?? input.imageBlob;
    if ((!media && submission.kind !== "trace") ||
        (media !== undefined && (!(media instanceof Blob) || !media.size ||
          media.size > (submission.kind === "video" ? 500 : 25) * 1024 * 1024)) ||
        (input.traceBlob !== undefined && (!(input.traceBlob instanceof Blob) || !input.traceBlob.size))) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "Capture media is required.",
      });
    }
    if (submission.kind === "trace" && !input.traceBlob) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A trace part is required for trace captures.",
      });
    }
    const form = new FormData();
    // P5-02 server expects the `metadata` JSON part first, then media/trace parts.
    const metadata = JSON.stringify(submission);
    form.append("metadata", metadata);
    const trace = input.traceBlob;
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
        signal: input.signal,
        onResponse: input.onResponse,
        headers: {
          "Idempotency-Key": idempotencyKey,
          "X-Request-Id": this.#newId(),
        },
      },
    );
    return uploadReceipt(data, projectId, JSON.parse(metadata), media, trace, new URL(this.#base).origin);
  }

  /** POST /api/v1/projects/{project_id}/captures/uploads — fetch caps/limits before upload. */
  async initUpload(
    projectId: string,
    input: { kind: "screenshot" | "video" | "trace"; source: "extension" | "desktop"; declared_size_bytes?: number },
    signal?: AbortSignal,
  ): Promise<Record<string, unknown>> {
    const id = String(projectId ?? "").trim();
    if (!id) {
      throw new ApiError({ status: 422, code: "validation_failed", message: "A project is required." });
    }
    const data = await this.request<unknown>(
      `/api/v1/projects/${encodeURIComponent(id)}/captures/uploads`,
      {
        signal,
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
    source: IntakeSource,
    input: CreateTaskFromCaptureInput,
  ): Promise<CreateTaskFromCaptureResult> {
    const title = String(input.title ?? "").trim();
    if (input.round_id !== undefined && input.round_id !== source.round_id) {
      throw new ApiError({ status: 422, code: "validation_failed", message: "Invalid source round." });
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
      `/api/v1/captures/${source.capture_id}/task`,
      {
        method: "POST",
        headers: intakeHeaders(source, this.#newId()),
        body: JSON.stringify(body),
      },
    );
    if (!isRecord(data) || "error" in data || !isRecord(data.task) || !isRecord(data.link)) invalidResponse();
    const task = taskSummary(data.task, source.project_id, this.#token);
    if (!task || task.kind !== (input.kind ?? "visual_task") || task.status !== "backlog" ||
        data.task.created_by !== source.account_id ||
        (input.priority !== undefined && data.task.priority !== input.priority) ||
        (input.role_key !== undefined && data.task.role_key !== input.role_key)) invalidResponse();
    const linked = intakeRound(data.round, source, task.id, "intake", true);
    const link = data.link;
    if ("error" in link || link.kind !== "created_task" || link.task_id !== task.id ||
        link.project_id !== source.project_id || link.capture_id !== source.capture_id ||
        link.round_id !== linked.round_id) invalidResponse();
    return { ...linked, task_title: task.title };
  }

  /** POST /api/v1/captures/{capture_id}/attach — attach an existing capture to a task. */
  async attachCaptureToTask(
    source: IntakeSource,
    input: AttachCaptureInput,
  ): Promise<IntakeLink> {
    const taskId = String(input.task_id ?? "").trim();
    if (!isUuidV7(taskId)) {
      throw new ApiError({
        status: 422,
        code: "validation_failed",
        message: "A capture and task are required.",
      });
    }
    const body: Record<string, unknown> = { task_id: taskId };
    if (input.kind) body.kind = input.kind;
    if (input.summary) body.summary = input.summary;
    const data = await this.request<unknown>(`/api/v1/captures/${source.capture_id}/attach`, {
      method: "POST",
      headers: intakeHeaders(source, this.#newId()),
      body: JSON.stringify(body),
    });
    return intakeRound(data, source, taskId, input.kind ?? "intake", false);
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
