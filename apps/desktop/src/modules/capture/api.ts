/**
 * Capture API adapter. Production calls the Rust capture commands (multipart upload and intake
 * JSON with Idempotency-Key, credentials only from the OS keyring via P6-01 BackendState);
 * tests inject a fake `CaptureApi`. Server responses are parsed into typed receipts.
 */
import { isUuidV7 } from "@atrium/annotations";
import { CaptureApiError, toCaptureApiError } from "./errors";
import type {
  AttachCaptureInput,
  CaptureApi,
  CaptureTaskReceipt,
  CaptureUploadRequest,
  CaptureUploadResult,
  CreateTaskFromCaptureInput,
} from "./types";
import type { CaptureInvoke } from "./storage";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function invalidResponse(): CaptureApiError {
  return new CaptureApiError({
    code: "invalid_server_response",
    message: "The server returned an unexpected response.",
    status: null,
    retryable: false,
  });
}

/** Parses the P5-02 `CaptureUploadResponse` into a capture/round receipt. */
export function parseUploadResponse(body: unknown): CaptureUploadResult {
  if (!isRecord(body)) throw invalidResponse();
  const capture = isRecord(body.capture) ? body.capture : null;
  const round = isRecord(body.round) ? body.round : null;
  const captureId =
    typeof capture?.id === "string"
      ? capture.id
      : typeof body.capture_id === "string"
        ? body.capture_id
        : null;
  const roundId =
    typeof round?.id === "string"
      ? round.id
      : typeof body.round_id === "string"
        ? body.round_id
        : typeof capture?.round_id === "string"
          ? capture.round_id
          : null;
  if (!captureId || !roundId || !isUuidV7(captureId) || !isUuidV7(roundId)) {
    throw invalidResponse();
  }
  const roundNumberRaw = round?.round_number ?? body.round_number;
  const roundNumber =
    typeof roundNumberRaw === "number" && Number.isInteger(roundNumberRaw) && roundNumberRaw > 0
      ? roundNumberRaw
      : null;
  const submittedAtRaw = round?.created_at ?? body.created_at;
  const submittedAt =
    typeof submittedAtRaw === "string" && Number.isFinite(Date.parse(submittedAtRaw))
      ? submittedAtRaw
      : null;
  return {
    receipt: {
      capture_id: captureId,
      round_id: roundId,
      round_number: roundNumber,
      submitted_at: submittedAt,
    },
  };
}

/** Parses `CreateTaskFromCaptureResponse` / round response into a task receipt. */
export function parseTaskActionResponse(
  body: unknown,
  fallback: { capture_id: string; task_id?: string | null; link_kind: "created_task" | "attached" },
): CaptureTaskReceipt {
  if (!isRecord(body)) throw invalidResponse();
  const task = isRecord(body.task) ? body.task : null;
  const round = isRecord(body.round) ? body.round : isRecord(body) ? body : null;
  const link = isRecord(body.link) ? body.link : null;
  const taskId =
    typeof task?.id === "string"
      ? task.id
      : typeof round?.task_id === "string"
        ? round.task_id
        : fallback.task_id ?? null;
  if (!taskId || !isUuidV7(taskId)) throw invalidResponse();
  const roundIdRaw = round?.id ?? body.round_id;
  const roundId =
    typeof roundIdRaw === "string" && isUuidV7(roundIdRaw) ? roundIdRaw : null;
  const title = typeof task?.title === "string" ? task.title : null;
  const linkKindRaw = link?.kind ?? body.link_kind;
  const linkKind: CaptureTaskReceipt["link_kind"] =
    linkKindRaw === "created_task" || linkKindRaw === "attached"
      ? linkKindRaw
      : fallback.link_kind;
  return {
    capture_id: fallback.capture_id,
    task_id: taskId,
    ...(task?.status === "backlog" ? { held: true } : {}),
    task_title: title,
    round_id: roundId,
    link_kind: linkKind,
  };
}

function sanitizeRequestBody(request: CreateTaskFromCaptureInput | AttachCaptureInput): Record<string, unknown> {
  const record = request as unknown as Record<string, unknown>;
  const allowed =
    "title" in record
      ? [
          "title",
          "description",
          "kind",
          "priority",
          "approved_draft",
          "acceptance_criteria",
          "retry_guidance",
          "role_key",
          "round_id",
          "queue",
        ]
      : ["task_id", "kind", "summary"];
  const out: Record<string, unknown> = {};
  for (const key of allowed) {
    if (record[key] !== undefined) out[key] = record[key];
  }
  return out;
}

/**
 * Tauri capture API adapter. The WebView never supplies tokens: Rust resolves the active profile
 * from non-secret settings and reads the credential from the OS keyring.
 */
export function createTauriCaptureApi(
  invoke: CaptureInvoke,
  getProfileId: () => string | null | undefined = () => null,
): CaptureApi {
  const call = async <T>(command: string, args: Record<string, unknown>): Promise<T> => {
    try {
      return (await invoke(command, args)) as T;
    } catch (error) {
      throw toCaptureApiError(error);
    }
  };
  return {
    async uploadCapture(request: CaptureUploadRequest) {
      const body = await call<unknown>("capture_upload", {
        profileId: getProfileId() ?? null,
        request: {
          project_id: request.project_id,
          task_id: request.task_id,
          idempotency_key: request.idempotency_key,
          metadata: request.metadata,
          media_base64: request.media.base64,
          media_mime: request.media.mime,
          media_filename: request.media.filename ?? null,
          trace_base64: request.trace?.base64 ?? null,
          trace_mime: request.trace?.mime ?? null,
          trace_filename: request.trace?.filename ?? null,
        },
      });
      return parseUploadResponse(body);
    },
    async conversation(projectId, captureId, request) {
      return call<import("./types").Conversation>("capture_conversation", {
        profileId: getProfileId() ?? null, projectId, captureId, request: request ?? null,
      });
    },
    async createTaskFromCapture({ capture_id, idempotency_key, request }) {
      const body = await call<unknown>("capture_intake_create_task", {
        profileId: getProfileId() ?? null,
        captureId: capture_id,
        idempotencyKey: idempotency_key,
        request: sanitizeRequestBody(request),
      });
      return parseTaskActionResponse(body, {
        capture_id,
        task_id: null,
        link_kind: "created_task",
      });
    },
    async attachCapture({ capture_id, idempotency_key, request }) {
      const body = await call<unknown>("capture_intake_attach", {
        profileId: getProfileId() ?? null,
        captureId: capture_id,
        idempotencyKey: idempotency_key,
        request: sanitizeRequestBody(request),
      });
      return parseTaskActionResponse(body, {
        capture_id,
        task_id: request.task_id,
        link_kind: "attached",
      });
    },
  };
}
