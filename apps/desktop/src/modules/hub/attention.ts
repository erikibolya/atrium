import { acceptanceReason } from "./AcceptancePanel";
import type { HubMessageKey } from "./catalog";

const reasons: Record<string, HubMessageKey> = {
  blocked: "board.attention.reason.blocked",
  repeated_failure_signature: "board.attention.reason.repeated_failure_signature",
  same_signature: "board.attention.reason.same_signature",
  distinct_signature_limit: "board.attention.reason.distinct_signature_limit",
  multiple_blockers: "board.attention.reason.multiple_blockers",
  scope_budget_escalation: "board.attention.reason.scope_budget_escalation",
  external_dependency: "board.attention.reason.external_dependency",
  attempts_exhausted: "board.attention.reason.attempts_exhausted",
  max_attempts: "board.attention.reason.attempts_exhausted",
  agent_budget: "board.attention.reason.attempts_exhausted",
  budget_exhausted: "board.attention.reason.budget_exhausted",
  infrastructure_exhausted: "board.attention.reason.infrastructure_exhausted",
  configuration_failure: "board.attention.reason.configuration_failure",
  configuration_failed: "board.attention.reason.configuration_failed",
  reviewer_config_failed: "board.attention.reason.reviewer_config_failed",
  review_configuration_failure: "board.attention.reason.reviewer_config_failed",
  provider_auth_required: "board.attention.reason.provider_auth_required",
  provider_auth_revoked: "board.attention.reason.provider_auth_required",
  provider_auth_expired: "board.attention.reason.provider_auth_required",
  awaiting_human_review: "board.attention.reason.awaiting_human_review",
  proof_ready: "board.attention.reason.proof_ready",
  design_decision_pending: "board.attention.reason.design_decision_pending",
  merge_conflict: "board.attention.reason.merge_conflict",
  merge_not_allowed: "board.attention.reason.merge_not_allowed",
  merge_reconciliation_required: "board.attention.reason.merge_reconciliation_required",
  integration_render_attention: "board.attention.reason.integration_render_attention",
  needs_attention: "board.attention.reason.needs_attention",
  run_stopped: "task.runStopped",
};

/** Free-form server details are already human-readable. Only translate known codes. */
export function attentionLabel(t: (key: HubMessageKey) => string, reason?: string | null) {
  if (!reason) return undefined;
  const key = acceptanceReason(reason) ?? (Object.hasOwn(reasons, reason) ? reasons[reason] : undefined);
  return key ? t(key) : undefined;
}
