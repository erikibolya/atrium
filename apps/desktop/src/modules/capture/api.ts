/**
 * Capture API adapter. Production calls the Rust capture commands (multipart upload and intake
 * JSON with Idempotency-Key, credentials only from the OS keyring via P6-01 BackendState);
 * tests inject a fake `CaptureApi`. Server responses are parsed into typed receipts.
 */
import { isUuidV7 } from "@atrium/annotations";
import type { AccountScope } from "../../lib/runtime/types";
import { isValidRfc3339Ms } from "./draft";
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
import { readPreview } from "./preview";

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

// A compact receipt may omit fields, but a full response must never contradict
// itself or the request that initiated it.
function consistent(...values: unknown[]): unknown {
  const present = values.filter(value => value !== undefined);
  if (present.some(value => value !== present[0])) throw invalidResponse();
  return present[0];
}

function record(value: unknown): Record<string, unknown> | undefined {
  if (value === undefined) return undefined;
  if (!isRecord(value)) throw invalidResponse();
  return value;
}

/** Parses the P5-02 `CaptureUploadResponse` into a capture/round receipt. */
export function parseUploadResponse(body: unknown, request?: CaptureUploadRequest): CaptureUploadResult {
  if (!isRecord(body)) throw invalidResponse();
  const capture = record(body.capture);
  const round = record(body.round);
  const captureId = consistent(capture?.id, body.capture_id, round?.capture_id);
  const roundId = consistent(round?.id, body.round_id, capture?.round_id);
  if (!isUuidV7(captureId) || !isUuidV7(roundId)) throw invalidResponse();
  consistent(request?.project_id, capture?.project_id, round?.project_id, body.project_id);
  consistent(request?.task_id, capture?.task_id, round?.task_id, body.task_id);
  consistent("submitted", capture?.status, round?.status);
  consistent("desktop", capture?.source);
  consistent(request?.metadata.kind, capture?.kind);
  const roundNumber = consistent(round?.round_number, capture?.round_number, body.round_number) ?? null;
  if (roundNumber !== null && (typeof roundNumber !== "number" || !Number.isSafeInteger(roundNumber) ||
    roundNumber < 1 || roundNumber > 0xffff_ffff)) throw invalidResponse();
  const submittedAt = consistent(round?.submitted_at, body.submitted_at) ?? round?.created_at ?? body.created_at ?? null;
  if (submittedAt !== null && !isValidRfc3339Ms(submittedAt)) throw invalidResponse();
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
  expected: { project_id?: string; capture_id: string; task_id?: string | null; link_kind: "created_task" | "attached" },
): CaptureTaskReceipt {
  if (!isRecord(body)) throw invalidResponse();
  const task = record(body.task);
  const link = record(body.link);
  const round = record(body.round) ?? body;
  const created = expected.link_kind === "created_task";
  if (created && (!task || !link || !body.round || !isUuidV7(task.id) ||
    !isUuidV7(task.project_id) || link.kind !== "created_task" ||
    link.capture_id !== expected.capture_id || link.task_id !== task.id ||
    link.project_id !== task.project_id || link.round_id !== round.id)) throw invalidResponse();
  const taskId = consistent(expected.task_id ?? undefined, task?.id, round.task_id, link?.task_id, body.task_id);
  const roundId = consistent(round.id, body.round_id, link?.round_id);
  if (!isUuidV7(taskId) || !isUuidV7(roundId) || !isUuidV7(expected.capture_id)) throw invalidResponse();
  consistent(expected.capture_id, round.capture_id, link?.capture_id, body.capture_id);
  consistent(expected.project_id, task?.project_id, round.project_id, link?.project_id, body.project_id);
  consistent(expected.link_kind, link?.kind, body.link_kind);
  consistent("submitted", round.status);
  if (expected.project_id && (round.project_id !== expected.project_id || round.task_id !== taskId ||
    round.capture_id !== expected.capture_id || round.status !== "submitted" || round.id !== roundId)) throw invalidResponse();
  const title = typeof task?.title === "string" ? task.title : null;
  return {
    capture_id: expected.capture_id,
    task_id: taskId,
    ...(task?.status === "backlog" ? { held: true } : {}),
    task_title: title,
    round_id: roundId,
    link_kind: expected.link_kind,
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
  scope: AccountScope,
): CaptureApi {
  const owner = Object.freeze({ ...scope });
  const call = async <T>(command: string, args: Record<string, unknown>): Promise<T> => {
    try {
      return (await invoke(command, { ...args, owner })) as T;
    } catch (error) {
      throw toCaptureApiError(error);
    }
  };
  return {
    preview: (project, capture, kind, signal) => readPreview(
      request => call("api_request", { profileId: owner.profileId, request }),
      project, capture, kind, signal,
    ),
    async uploadCapture(request: CaptureUploadRequest) {
      const body = await call<unknown>("capture_upload", {
        draftId: request.draft_id,
        expectedRevision: request.revision,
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
      return parseUploadResponse(body, request);
    },
    async conversation(projectId, captureId, request) {
      return call<import("./types").Conversation>("capture_conversation", {
        projectId, captureId, request: request ?? null,
      });
    },
    async createTaskFromCapture({ project_id, capture_id, idempotency_key, request }) {
      const body = await call<unknown>("capture_intake_create_task", {
        captureId: capture_id,
        idempotencyKey: idempotency_key,
        request: sanitizeRequestBody(request),
      });
      return parseTaskActionResponse(body, {
        project_id,
        capture_id,
        task_id: null,
        link_kind: "created_task",
      });
    },
    async attachCapture({ project_id, capture_id, idempotency_key, request }) {
      const body = await call<unknown>("capture_intake_attach", {
        captureId: capture_id,
        idempotencyKey: idempotency_key,
        request: sanitizeRequestBody(request),
      });
      return parseTaskActionResponse(body, {
        project_id,
        capture_id,
        task_id: request.task_id,
        link_kind: "attached",
      });
    },
  };
}
