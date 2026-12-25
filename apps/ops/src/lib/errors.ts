import type { OpsI18n } from "./catalog";
import { OpsApiError } from "./api";

export function isAbortError(error: unknown): boolean {
  return (
    (error instanceof DOMException && error.name === "AbortError") ||
    (error instanceof Error && error.name === "AbortError")
  );
}

export function isRevokedError(error: unknown): boolean {
  return (
    error instanceof OpsApiError &&
    (error.status === 401 ||
      error.code === "auth_required" ||
      error.code === "session_expired" ||
      error.code === "invalid_token" ||
      error.code === "invalid_credentials")
  );
}

export function isForbiddenError(error: unknown): boolean {
  return (
    error instanceof OpsApiError &&
    (error.status === 403 || error.code === "forbidden" || error.code === "insufficient_scope")
  );
}

export function isNetworkError(error: unknown): boolean {
  return (
    (error instanceof OpsApiError && (error.code === "network_error" || error.status === 0)) ||
    (error instanceof TypeError && /fetch|network/i.test(error.message))
  );
}

export function localizedError(i18n: OpsI18n, error: unknown): string {
  const { t } = i18n;
  if (error instanceof OpsApiError) {
    if (error.code === "network_error" || error.status === 0) {
      return t("common.error.network");
    }
    if (
      error.status === 401 ||
      error.code === "auth_required" ||
      error.code === "session_expired" ||
      error.code === "invalid_token"
    ) {
      return t("common.error.revoked");
    }
    if (error.code === "csrf_failed") return t("common.error.csrf");
    if (error.code === "insufficient_scope") return t("common.error.scope");
    if (error.code === "forbidden") return t("common.error.forbidden");
    if (error.code === "validation_failed" || error.code === "malformed_request") {
      return t("common.error.validation");
    }
    if (error.status === 404 || error.code === "not_found") return t("common.error.notFound");
    return t("common.error.generic");
  }
  if (isNetworkError(error)) return t("common.error.network");
  return t("common.error.generic");
}
