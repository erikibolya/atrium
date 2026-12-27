import type { HubI18n } from "./catalog";
import { HubApiError } from "./types";

export function isActionDenied(error: unknown): boolean {
  return error instanceof HubApiError && [401, 403, 404].includes(error.status);
}

// A mismatched reply does not tell us whether the requested write committed.
export function blocksResubmission(error: unknown): boolean {
  return isActionDenied(error) || (error instanceof HubApiError && error.code === "invalid_server_response");
}

export function requireResponseMatch(matches: boolean): asserts matches {
  if (!matches) throw new HubApiError(502, { code: "invalid_server_response" });
}

export function isUnavailableError(error: unknown): boolean {
  return (
    error instanceof HubApiError &&
    (error.status === 404 ||
      error.status === 405 ||
      error.code === "not_found" ||
      error.code === "method_not_allowed")
  );
}

export function isRevokedError(error: unknown): boolean {
  return (
    error instanceof HubApiError &&
    (error.status === 401 ||
      error.code === "invalid_token" ||
      error.code === "session_expired" ||
      error.code === "auth_required")
  );
}

export function isNetworkError(error: unknown): boolean {
  return (
    (error instanceof HubApiError && (error.code === "network_error" || error.status === 0)) ||
    (error instanceof TypeError && /fetch|network/i.test(error.message))
  );
}

export function localizedError(i18n: HubI18n, error: unknown): string {
  if (error instanceof HubApiError) {
    const { t } = i18n;
    if (error.code === "invalid_server_response") return t("common.error.unverified");
    if (error.code === "deployment_incomplete") return t("environments.deploy.incomplete");
    if (error.code === "network_error" || error.status === 0) return t("common.error.network");
    if (
      error.status === 401 ||
      error.code === "invalid_token" ||
      error.code === "session_expired" ||
      error.code === "auth_required"
    ) {
      return t("common.error.revoked");
    }
    if (error.code === "csrf_failed") return t("common.error.scope");
    if (error.code === "insufficient_scope") return t("common.error.scope");
    if (error.code === "forbidden") return t("common.error.forbidden");
    if (error.code === "revision_conflict") return t("common.error.conflict");
    if (error.code === "conflict") {
      if (error.details?.reason_code === "merge_started") return t("common.error.mergeStarted");
      if (error.details?.reason_code === "rule_capacity") return t("knowledge.ruleCapacity");
      const message = error.message ?? "";
      if (/desk/i.test(message)) return t("common.error.deskConflict");
      if (/capacity/i.test(message)) return t("common.error.capacity");
      if (/human_approval|human approval|human-review/i.test(message)) {
        return t("common.error.humanApprovalRequired");
      }
      if (/archived/i.test(message)) return t("common.error.archivedReadOnly");
      if (/team|default|in use/i.test(message)) return t("common.error.teamConflict");
      return t("common.error.conflictState");
    }
    if (error.code === "validation_failed" || error.code === "malformed_request") {
      return t("common.error.validation");
    }
    if (error.status === 404 || error.code === "not_found") return t("common.error.notFound");
    return t("common.error.generic");
  }
  if (isNetworkError(error)) return i18n.t("common.error.network");
  return i18n.t("common.error.generic");
}
