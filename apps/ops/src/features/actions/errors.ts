import { OpsApiError } from "../../lib/api";
import type { OpsI18n, OpsMessageKey } from "../../lib/catalog";

const CONFLICT_REASON_KEYS: Record<string, OpsMessageKey> = {
  active_lease: "actions.error.reason.active_lease",
  run_active: "actions.error.reason.run_active",
  run_not_failed: "actions.error.reason.run_not_failed",
  run_not_active: "actions.error.reason.run_not_active",
  task_status_conflict: "actions.error.reason.task_status_conflict",
  worker_revoked: "actions.error.reason.worker_revoked",
  worker_token_binding_missing: "actions.error.reason.worker_token_binding_missing",
  worker_token_binding_ambiguous: "actions.error.reason.worker_token_binding_ambiguous",
  agent_token_revoked: "actions.error.reason.agent_token_revoked",
  agent_token_expired: "actions.error.reason.agent_token_expired",
  agent_token_invalid_scopes: "actions.error.reason.agent_token_invalid_scopes",
  agent_token_missing_claim_scope: "actions.error.reason.agent_token_missing_claim_scope",
  agent_token_team_restricted: "actions.error.reason.agent_token_team_restricted",
  project_not_active: "actions.error.reason.project_not_active",
  loop_not_paused: "actions.error.reason.loop_not_paused",
  confirmation_mismatch: "actions.error.reason.confirmation_mismatch",
};

export interface ActionErrorView {
  message: string;
  conflictReason?: string;
  requestId?: string;
}

/**
 * Localizes typed Ops action errors by stable code/details, never by raw server message.
 * Covers conflicts (active lease/run-state), idempotency/revision conflicts, rate limits,
 * CSRF/scope/forbidden and revoked sessions.
 */
export function formatActionError(i18n: OpsI18n, error: unknown): ActionErrorView {
  const { t } = i18n;
  if (typeof error === "string") return { message: error };
  if (!(error instanceof OpsApiError)) return { message: t("common.error.generic") };

  let message: string;
  let conflictReason: string | undefined;
  if (error.code === "network_error" || error.status === 0) {
    message = t("common.error.network");
  } else if (
    error.status === 401 ||
    error.code === "auth_required" ||
    error.code === "session_expired" ||
    error.code === "invalid_token"
  ) {
    message = t("common.error.revoked");
  } else if (error.code === "csrf_failed") {
    message = t("common.error.csrf");
  } else if (error.code === "insufficient_scope") {
    message = t("common.error.scope");
  } else if (error.code === "forbidden") {
    message = t("common.error.forbidden");
  } else if (error.code === "idempotency_conflict") {
    message = t("actions.error.idempotencyConflict");
  } else if (error.code === "revision_conflict") {
    message = t("actions.error.revisionConflict");
  } else if (error.code === "conflict" || error.status === 409) {
    const rawReason = error.details?.reason_code;
    if (typeof rawReason === "string") {
      conflictReason = rawReason;
      const key = CONFLICT_REASON_KEYS[rawReason];
      message = key ? t(key) : t("actions.error.conflict");
    } else {
      message = t("actions.error.conflict");
    }
  } else if (error.code === "rate_limited" || error.status === 429) {
    const rawRetry = error.details?.retry_after_ms;
    const retryMs =
      typeof rawRetry === "number"
        ? rawRetry
        : typeof rawRetry === "string" && rawRetry.trim() !== ""
          ? Number(rawRetry)
          : undefined;
    if (retryMs !== undefined && Number.isFinite(retryMs) && retryMs > 0) {
      const seconds = i18n.formatNumber(Math.max(1, Math.ceil(retryMs / 1000)));
      message = t("actions.error.rateLimited", { seconds });
    } else {
      message = t("actions.error.rateLimitedNoDelay");
    }
  } else if (error.code === "validation_failed" || error.code === "malformed_request") {
    message = t("common.error.validation");
  } else if (error.status === 404 || error.code === "not_found") {
    message = t("common.error.notFound");
  } else {
    message = t("common.error.generic");
  }

  return {
    message,
    ...(conflictReason !== undefined ? { conflictReason } : {}),
    ...(error.requestId ? { requestId: error.requestId } : {}),
  };
}
