import type { ApiErrorPayload } from "../runtime/types";

/** Typed Atrium API error; never carries credentials, tokens or raw request URLs. */
export class AtriumApiError extends Error {
  readonly code: string;
  readonly status: number | null;
  readonly retryable: boolean;
  readonly requestId: string | null;
  readonly details?: ApiErrorPayload["details"];

  constructor(payload: ApiErrorPayload) {
    super(payload.message || "Request failed.");
    this.name = "AtriumApiError";
    this.code = payload.code || "request_failed";
    this.status = payload.status ?? null;
    this.retryable = Boolean(payload.retryable);
    this.requestId = payload.request_id ?? null;
    this.details = conflictDetails(payload.status, payload.details);
  }

  toPayload(): ApiErrorPayload {
    return {
      code: this.code,
      message: this.message,
      status: this.status,
      retryable: this.retryable,
      request_id: this.requestId,
      ...(this.details && { details: this.details }),
    };
  }
}

export function isApiErrorPayload(value: unknown): value is ApiErrorPayload {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as { code?: unknown }).code === "string" &&
    typeof (value as { message?: unknown }).message === "string"
  );
}

/** Normalizes anything thrown by a Tauri command or transport into a typed API payload. */
export function toApiErrorPayload(error: unknown): ApiErrorPayload {
  if (error instanceof AtriumApiError) return error.toPayload();
  if (isApiErrorPayload(error)) {
    return {
      code: error.code,
      message: error.message,
      status: error.status ?? null,
      retryable: Boolean(error.retryable),
      request_id: error.request_id ?? null,
    };
  }
  if (error && typeof error === "object") {
    const candidate = error as {
      code?: unknown;
      message?: unknown;
      status?: unknown;
      retryable?: unknown;
    };
    if (typeof candidate.code === "string" && typeof candidate.message === "string") {
      return {
        code: candidate.code,
        message: candidate.message,
        status: typeof candidate.status === "number" ? candidate.status : null,
        retryable: Boolean(candidate.retryable),
        request_id: null,
      };
    }
  }
  return {
    code: "request_failed",
    message: "The request failed.",
    status: null,
    retryable: false,
    request_id: null,
  };
}

export function toAtriumApiError(error: unknown): AtriumApiError {
  return error instanceof AtriumApiError ? error : new AtriumApiError(toApiErrorPayload(error));
}

function cleanMessage(value: unknown, fallback: string): string {
  if (typeof value !== "string") return fallback;
  const cleaned = value
    .split("")
    .filter((character) => character >= " " && character !== "\u007f")
    .join("")
    .trim()
    .slice(0, 200);
  return cleaned || fallback;
}

// Never pass arbitrary diagnostics from the server through the shell.
function conflictDetails(status: number | null | undefined, value: unknown): ApiErrorPayload["details"] {
  if (status !== 409 || !value || typeof value !== "object") return undefined;
  const { reason_code, revision } = value as Record<string, unknown>;
  const details: NonNullable<ApiErrorPayload["details"]> = {};
  if (reason_code === "merge_started") details.reason_code = reason_code;
  if (typeof revision === "number" && Number.isSafeInteger(revision) && revision >= 0) details.revision = revision;
  return Object.keys(details).length ? details : undefined;
}

/** Parses the contract error envelope (`{ error: { code, message, ... } }`) with status fallback. */
export function parseErrorEnvelope(
  body: string,
  status: number,
  requestId?: string | null,
): ApiErrorPayload {
  let parsed: unknown = null;
  try {
    parsed = JSON.parse(body);
  } catch {
    parsed = null;
  }
  const envelope =
    parsed && typeof parsed === "object"
      ? ((parsed as { error?: unknown }).error as Record<string, unknown> | undefined)
      : undefined;
  const fallbackCode = (() => {
    if (status === 400) return "malformed_request";
    if (status === 401) return "session_expired";
    if (status === 403) return "forbidden";
    if (status === 404) return "not_found";
    if (status === 409) return "conflict";
    if (status === 413) return "payload_too_large";
    if (status === 415) return "unsupported_media_type";
    if (status === 429) return "rate_limited";
    if (status >= 500) return "internal_error";
    return "request_failed";
  })();
  const rawCode = typeof envelope?.code === "string" ? envelope.code : "";
  const code = rawCode.replace(/[^a-z_]/g, "").slice(0, 64) || fallbackCode;
  const message = cleanMessage(envelope?.message, "Request failed.");
  const retryable =
    typeof envelope?.retryable === "boolean"
      ? envelope.retryable
      : [429, 502, 503, 504].includes(status);
  const resolvedRequestId =
    typeof envelope?.request_id === "string" ? envelope.request_id : (requestId ?? null);
  const details = conflictDetails(status, envelope?.details);
  return {
    code,
    message,
    status,
    retryable,
    request_id: resolvedRequestId,
    ...(details && { details }),
  };
}
