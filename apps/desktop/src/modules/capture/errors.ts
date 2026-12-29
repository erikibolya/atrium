/**
 * Typed capture/upload errors. Status codes 401/403/404/409/413/429 map to localized catalog
 * messages; raw server text is never rendered directly.
 */
import type { CaptureApiErrorPayload } from "./types";
import type { CaptureMessageKey, CaptureMessageParams } from "./catalog";
import { redactSecrets } from "./redaction";

export class CaptureApiError extends Error {
  readonly code: string;
  readonly status: number | null;
  readonly retryable: boolean;
  readonly requestId: string | null;
  readonly retryAfterMs: number | null;
  readonly recordingEnded: boolean;
  readonly details: unknown;

  constructor(payload: CaptureApiErrorPayload) {
    super(redactSecrets(payload.message || "Request failed.").slice(0, 200));
    this.name = "CaptureApiError";
    this.code = (payload.code || "request_failed").slice(0, 64);
    this.status = typeof payload.status === "number" ? payload.status : null;
    this.retryable = Boolean(payload.retryable);
    this.requestId = payload.request_id ?? null;
    this.retryAfterMs =
      typeof payload.retry_after_ms === "number" && Number.isFinite(payload.retry_after_ms)
        ? Math.max(0, Math.round(payload.retry_after_ms))
        : extractRetryAfterMs(payload.details);
    this.details = payload.details;
    this.recordingEnded = payload.recording_ended === true;
  }

  toPayload(): CaptureApiErrorPayload {
    return {
      code: this.code,
      message: this.message,
      status: this.status,
      retryable: this.retryable,
      request_id: this.requestId,
      retry_after_ms: this.retryAfterMs,
      ...(this.recordingEnded ? { recording_ended: true } : {}),
      details: this.details,
    };
  }
}

function extractRetryAfterMs(details: unknown): number | null {
  if (!details || typeof details !== "object") return null;
  const candidate = (details as { retry_after_ms?: unknown }).retry_after_ms;
  return typeof candidate === "number" && Number.isFinite(candidate)
    ? Math.max(0, Math.round(candidate))
    : null;
}

function fallbackCode(status: number | null): string {
  if (status === 400) return "malformed_request";
  if (status === 401) return "session_expired";
  if (status === 403) return "forbidden";
  if (status === 404) return "not_found";
  if (status === 409) return "conflict";
  if (status === 413) return "payload_too_large";
  if (status === 415) return "unsupported_media_type";
  if (status === 422) return "validation_failed";
  if (status === 429) return "rate_limited";
  if (status !== null && status >= 500) return "internal_error";
  return "request_failed";
}

function defaultRetryable(status: number | null, code: string): boolean {
  if (status === null || status === 0) return true;
  if (status === 429 || status === 502 || status === 503 || status === 504 || status === 408) {
    return true;
  }
  return code === "network_error" || code === "timeout";
}

/** Normalizes anything thrown by an adapter/bridge into a typed CaptureApiError. */
export function toCaptureApiError(error: unknown): CaptureApiError {
  if (error instanceof CaptureApiError) return error;
  if (error && typeof error === "object") {
    const candidate = error as {
      code?: unknown;
      message?: unknown;
      status?: unknown;
      retryable?: unknown;
      request_id?: unknown;
      retry_after_ms?: unknown;
      details?: unknown;
      error?: unknown;
    };
    // Tauri invoke rejections can be plain ApiErrorPayload objects or { error: {...} }.
    const nested =
      candidate.error && typeof candidate.error === "object"
        ? (candidate.error as Record<string, unknown>)
        : null;
    const source = nested ?? (candidate as Record<string, unknown>);
    const status =
      typeof source.status === "number" && Number.isFinite(source.status)
        ? source.status
        : null;
    const code =
      typeof source.code === "string" && source.code.length > 0
        ? source.code
        : fallbackCode(status);
    const message =
      typeof source.message === "string" && source.message.trim()
        ? source.message
        : "Request failed.";
    const retryable =
      typeof source.retryable === "boolean"
        ? source.retryable
        : defaultRetryable(status, code);
    const retryAfter =
      typeof source.retry_after_ms === "number" && Number.isFinite(source.retry_after_ms)
        ? source.retry_after_ms
        : null;
    if (
      typeof source.code === "string" ||
      status !== null ||
      typeof source.details === "object"
    ) {
      return new CaptureApiError({
        code,
        message,
        status,
        retryable,
        request_id: typeof source.request_id === "string" ? source.request_id : null,
        retry_after_ms: retryAfter,
        recording_ended: source.recording_ended === true,
        details: source.details,
      });
    }
  }
  return new CaptureApiError({
    code: "request_failed",
    message: error instanceof Error ? error.message : "Request failed.",
    status: null,
    retryable: false,
    request_id: null,
  });
}

/** Parses a contract error envelope or HTTP status into a typed error. */
export function parseCaptureErrorEnvelope(
  body: string,
  status: number,
  requestId?: string | null,
  retryAfterMs?: number | null,
): CaptureApiError {
  let parsed: unknown = null;
  try {
    parsed = JSON.parse(body) as unknown;
  } catch {
    parsed = null;
  }
  const envelope =
    parsed && typeof parsed === "object"
      ? (parsed as { error?: unknown }).error
      : undefined;
  const record =
    envelope && typeof envelope === "object"
      ? (envelope as Record<string, unknown>)
      : {};
  const code =
    typeof record.code === "string" && record.code.length > 0
      ? record.code.replace(/[^a-z_]/g, "").slice(0, 64) || fallbackCode(status)
      : fallbackCode(status);
  const message =
    typeof record.message === "string" && record.message.trim()
      ? record.message
      : "Request failed.";
  const retryable =
    typeof record.retryable === "boolean"
      ? record.retryable
      : defaultRetryable(status, code);
  const details =
    record.details && typeof record.details === "object"
      ? (record.details as Record<string, unknown>)
      : undefined;
  const detailRetry =
    typeof details?.retry_after_ms === "number" && Number.isFinite(details.retry_after_ms)
      ? details.retry_after_ms
      : null;
  return new CaptureApiError({
    code,
    message,
    status,
    retryable,
    request_id:
      typeof record.request_id === "string" ? record.request_id : (requestId ?? null),
    retry_after_ms: retryAfterMs ?? detailRetry,
    details,
  });
}

export function captureErrorKey(error: unknown): CaptureMessageKey {
  const typed = toCaptureApiError(error);
  if (typed.recordingEnded && typed.code !== "video_duration_exceeded") {
    return "capture.error.videoRejected";
  }
  const status = typed.status;
  if (status === 401) return "capture.error.auth";
  if (status === 403) {
    return typed.code.includes("scope")
      ? "capture.error.forbiddenScope"
      : "capture.error.forbidden";
  }
  if (status === 404) return "capture.error.notFound";
  if (status === 409) return "capture.error.conflict";
  if (status === 413) return "capture.error.tooLarge";
  if (status === 415) return "capture.error.unsupportedMedia";
  if (status === 429) return "capture.error.rateLimited";
  if (status === 400 || status === 422) return "capture.error.validation";
  if (status !== null && status >= 500) return "capture.error.server";
  switch (typed.code) {
    case "network_error":
    case "offline":
    case "timeout":
      return "capture.error.network";
    case "auth_required":
    case "account_changed":
    case "session_expired":
      return "capture.error.auth";
    case "project_required":
      return "capture.error.projectRequired";
    case "source_required":
      return "capture.capture.selectSource";
    case "invalid_source":
      return "capture.capture.sourceChanged";
    case "region_required":
      return "capture.region.invalid";
    case "task_title_required":
      return "capture.receipt.taskTitleRequired";
    case "task_already_requested":
      return "capture.error.taskAlreadyRequested";
    case "task_id_required":
      return "capture.receipt.taskIdRequired";
    case "design_study_title_required":
      return "capture.designStudy.titleRequired";
    case "design_study_unavailable":
      return "capture.designStudy.unavailable";
    case "capture_backend_unavailable":
      return "capture.error.captureBackend";
    case "capture_failed":
      return "capture.capture.failed";
    case "capture_cancelled":
      return "capture.portal.cancelled";
    case "capture_timeout":
      return "capture.portal.timeout";
    case "capture_busy":
      return "capture.portal.busy";
    case "hotkey_unavailable":
    case "hotkey_conflict":
    case "invalid_hotkey":
      return "capture.error.hotkey";
    case "video_capture_unavailable":
      return "capture.error.videoUnavailable";
    case "video_already_recording":
      return "capture.error.videoBusy";
    case "video_not_recording":
      return "capture.error.videoEnded";
    case "consent_required":
      return "capture.error.videoConsent";
    case "video_limit_exceeded":
      return "capture.error.videoLimit";
    case "video_duration_exceeded":
      return "capture.error.videoDuration";
    case "offline_bundle_invalid":
      return "capture.error.offlineBundle";
    case "draft_changed":
      return "capture.error.draftChanged";
    case "draft_study_changed":
      return "capture.designStudy.restore";
    case "draft_study_pending":
      return "capture.designStudy.pending";
    case "draft_busy":
      return "capture.error.draftBusy";
    case "draft_media_changed":
      return "capture.error.draftMedia";
    case "draft_quota_exceeded":
      return "capture.error.draftQuota";
    case "draft_import_partial":
      return "capture.error.partialImport";
    case "invalid_server_response":
      return "capture.error.invalidResponse";
    case "draft_too_large":
    case "storage_error":
    case "draft_store_failed":
      return "capture.error.storage";
    case "malformed_request":
    case "validation_failed":
    case "invalid_request":
      return "capture.error.validation";
    default:
      return "capture.error.generic";
  }
}

export function captureErrorParams(error: unknown): CaptureMessageParams {
  const typed = toCaptureApiError(error);
  const seconds =
    typed.retryAfterMs !== null ? Math.max(1, Math.ceil(typed.retryAfterMs / 1000)) : 5;
  return { seconds };
}

export function captureErrorLabel(
  t: (key: CaptureMessageKey, params?: CaptureMessageParams) => string,
  error: unknown,
): string {
  return t(captureErrorKey(error), captureErrorParams(error));
}

/** Context-specific error label for the Capture → design-study create action. */
export function designStudyErrorKey(error: unknown): CaptureMessageKey {
  const typed = toCaptureApiError(error);
  if (typed.code === "study_replay_expired") return "capture.designStudy.expired";
  if (typed.code === "draft_changed") return "capture.designStudy.restore";
  if (typed.code.startsWith("draft_") || typed.code === "storage_error" ||
      typed.code === "invalid_server_response" || typed.code === "account_changed") {
    return captureErrorKey(typed);
  }
  if (typed.code === "design_study_title_required") return "capture.designStudy.titleRequired";
  if (typed.code === "design_study_unavailable") return "capture.designStudy.unavailable";
  if (typed.status === 404) return "capture.designStudy.sourceUnavailable";
  if (typed.status === 401) return "capture.error.auth";
  if (typed.status === 403) {
    return typed.code.includes("scope")
      ? "capture.error.forbiddenScope"
      : "capture.error.forbidden";
  }
  if (typed.status === 409) return "capture.error.conflict";
  if (typed.status === 429) return "capture.error.rateLimited";
  if (typed.status === 400 || typed.status === 422) return "capture.error.designStudyValidation";
  if (typed.status !== null && typed.status >= 500) return "capture.error.designStudyServer";
  if (
    typed.status === 0 ||
    typed.status === null ||
    typed.code === "network_error" ||
    typed.code === "offline" ||
    typed.code === "timeout"
  ) {
    return "capture.error.designStudyNetwork";
  }
  return "capture.error.designStudyGeneric";
}

export function designStudyErrorLabel(
  t: (key: CaptureMessageKey, params?: CaptureMessageParams) => string,
  error: unknown,
): string {
  return t(designStudyErrorKey(error), captureErrorParams(error));
}

export function isRetryableCaptureError(error: unknown): boolean {
  return toCaptureApiError(error).retryable;
}
