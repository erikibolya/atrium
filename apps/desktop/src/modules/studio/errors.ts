import type { StudioI18n } from "./catalog";
import { StudioApiError } from "./types";

export function isRevokedError(error: unknown): boolean {
  return (
    error instanceof StudioApiError &&
    (error.status === 401 ||
      error.code === "invalid_token" ||
      error.code === "session_expired" ||
      error.code === "auth_required")
  );
}

export function isNetworkError(error: unknown): boolean {
  return (
    (error instanceof StudioApiError && (error.code === "network_error" || error.status === 0)) ||
    (error instanceof TypeError && /fetch|network/i.test(error.message))
  );
}

export function isForbiddenError(error: unknown): boolean {
  return (
    error instanceof StudioApiError &&
    (error.status === 403 ||
      error.code === "forbidden" ||
      error.code === "insufficient_scope" ||
      error.code === "csrf_failed")
  );
}

export function isRevisionConflict(error: unknown): boolean {
  return error instanceof StudioApiError && error.code === "revision_conflict";
}

export function isNotFoundError(error: unknown): boolean {
  return error instanceof StudioApiError && (error.status === 404 || error.code === "not_found");
}

/** Project isolation deliberately masks some permission denials as missing studies. */
export function isStudyAccessLost(error: unknown): boolean {
  return isRevokedError(error) || isForbiddenError(error) || isNotFoundError(error);
}

export function localizedError(i18n: StudioI18n, error: unknown): string {
  if (error instanceof StudioApiError) {
    const { t } = i18n;
    if (error.code === "network_error" || error.status === 0) return t("common.error.network");
    if (
      error.status === 401 ||
      error.code === "invalid_token" ||
      error.code === "session_expired" ||
      error.code === "auth_required"
    ) {
      return t("common.error.revoked");
    }
    if (error.code === "csrf_failed" || error.code === "insufficient_scope") {
      return t("common.error.scope");
    }
    if (error.code === "forbidden") return t("common.error.forbidden");
    if (error.code === "revision_conflict" || error.code === "idempotency_conflict") {
      return t("common.error.conflict");
    }
    if (error.code === "validation_failed" || error.code === "malformed_request") {
      return t("common.error.validation");
    }
    if (
      error.code === "preview_unavailable" ||
      error.code === "preview_not_available" ||
      error.code === "artifact_missing" ||
      error.code === "live_preview_disabled"
    ) {
      return t("common.error.previewUnavailable");
    }
    if (error.status === 404 || error.code === "not_found") return t("common.error.notFound");
    return t("common.error.generic");
  }
  if (isNetworkError(error)) return i18n.t("common.error.network");
  return i18n.t("common.error.generic");
}
