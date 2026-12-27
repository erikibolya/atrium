import { cn } from "@atrium/ui";
import type { HubMessageKey } from "./catalog";
import { useHubI18n } from "./i18n";
import type { FailureSummaryView, RunEventView } from "./types";

type RecoveryOutcome = "auto_takeover" | "merge_retry" | "budget_blocked" | "no_action";

const RECOVERY_LABEL_KEYS: Record<RecoveryOutcome, HubMessageKey> = {
  auto_takeover: "runs.recovery.auto_takeover",
  merge_retry: "runs.recovery.merge_retry",
  budget_blocked: "runs.recovery.budget_blocked",
  no_action: "runs.recovery.no_action",
};

const RECOVERY_NEXT_STEP_KEYS: Record<RecoveryOutcome, HubMessageKey> = {
  auto_takeover: "runs.failureNextStep.auto_takeover",
  merge_retry: "runs.failureNextStep.merge_retry",
  budget_blocked: "runs.failureNextStep.budget_blocked",
  no_action: "runs.failureNextStep.no_action",
};

const RECOVERY_EVENT_TYPES = new Set([
  "run.infrastructure_failure",
  "merge.lease_lost",
  "merge.retry_scheduled",
  "merge.failed",
]);

interface RecoveryEvent {
  eventType: string;
  payload: Record<string, unknown>;
}

function payloadText(payload: Record<string, unknown>, key: string): string | undefined {
  const value = payload[key];
  return typeof value === "string" && value.trim().length > 0 ? value : undefined;
}

function hasReplacementCommand(payload: Record<string, unknown>): boolean {
  return payload.next_command_id !== undefined && payload.next_command_id !== null;
}

function isConnectivityReason(reason: string | undefined): boolean {
  return reason === "lease_expired" || reason === "lease_lost" || reason === "worker_offline";
}

function eventPayload(event: RunEventView): Record<string, unknown> {
  return event.payload && typeof event.payload === "object"
    ? (event.payload as Record<string, unknown>)
    : {};
}

function eventTypeOf(event: RunEventView, payload: Record<string, unknown>): string {
  const type = payloadText(payload, "event_type") ?? event.type;
  // Only the server can lift the hold when publishing the verified lease.
  if (type === "merge.evidence_verified" && (event.type !== "run.event" || event.actor.kind !== "system")) return "";
  return type;
}

function configurationBlockedEvent(events: RunEventView[]): RecoveryEvent | null {
  let latest: (RecoveryEvent & { seq: number }) | null = null;
  let latestSupersedingSeq = Number.NEGATIVE_INFINITY;
  for (const event of events) {
    const payload = eventPayload(event);
    const eventType = eventTypeOf(event, payload);
    if (eventType === "run.configuration_blocked") {
      if (!latest || event.seq >= latest.seq) {
        latest = { seq: event.seq, eventType, payload };
      }
    } else if (isSupersedingEvent(eventType, payload) && event.seq > latestSupersedingSeq) {
      latestSupersedingSeq = event.seq;
    }
  }
  if (!latest || latestSupersedingSeq > latest.seq) return null;
  return latest;
}

function isProviderAuthFailure(
  failure: FailureSummaryView,
  events: RunEventView[],
): boolean {
  if (failure.reason === "provider_auth_required" || failure.provider_auth_required === true) {
    return true;
  }
  const blocked = configurationBlockedEvent(events);
  if (!blocked) return false;
  return (
    blocked.payload.provider_auth_required === true ||
    payloadText(blocked.payload, "attention_reason") === "provider_auth_required"
  );
}

function isRecoveryEvent(eventType: string, payload: Record<string, unknown>): boolean {
  if (!RECOVERY_EVENT_TYPES.has(eventType)) return false;
  if (
    eventType === "merge.failed" &&
    payload.failure_class !== "infrastructure" &&
    payload.attention_reason !== "merge_not_allowed" &&
    payload.infrastructure_budget_exhausted !== true
  ) {
    return false;
  }
  return true;
}

function isSupersedingEvent(eventType: string, payload: Record<string, unknown>): boolean {
  if (isRecoveryEvent(eventType, payload)) return false;
  if (
    eventType === "merge.completed" ||
    eventType === "merge.evidence_verified" ||
    eventType === "run.completed" ||
    eventType === "merge.conflict" ||
    eventType === "run.configuration_blocked"
  ) {
    return true;
  }
  if (eventType === "merge.failed") return true;
  if (eventType === "run.status_changed") {
    const toStatus = payloadText(payload, "to_status");
    return (
      toStatus === "succeeded" ||
      toStatus === "cancelled" ||
      toStatus === "waiting_for_approval"
    );
  }
  return false;
}

function activeRecoveryEvent(events: RunEventView[]): RecoveryEvent | null {
  let latest: (RecoveryEvent & { seq: number }) | null = null;
  let latestSupersedingSeq = Number.NEGATIVE_INFINITY;
  for (const event of events) {
    const payload = eventPayload(event);
    const eventType = eventTypeOf(event, payload);
    if (isRecoveryEvent(eventType, payload)) {
      if (!latest || event.seq >= latest.seq) {
        latest = { seq: event.seq, eventType, payload };
      }
    } else if (isSupersedingEvent(eventType, payload) && event.seq > latestSupersedingSeq) {
      latestSupersedingSeq = event.seq;
    }
  }
  if (!latest || latestSupersedingSeq > latest.seq) return null;
  return latest;
}

function inferOutcome(
  failure: FailureSummaryView | null,
  recoveryEvent: RecoveryEvent | null,
): RecoveryOutcome | undefined {
  const payload = recoveryEvent?.payload ?? {};
  const explicitOutcome = payload.outcome;
  if (
    explicitOutcome === "auto_takeover" ||
    explicitOutcome === "merge_retry" ||
    explicitOutcome === "budget_blocked" ||
    explicitOutcome === "no_action"
  ) {
    return explicitOutcome;
  }
  const failureClass =
    failure?.class ?? payloadText(payload, "failure_class") ?? undefined;
  const reason = failure?.reason ?? payloadText(payload, "failure_reason");
  const infrastructure =
    failureClass === "infrastructure" ||
    reason === "lease_expired" ||
    reason === "lease_lost" ||
    reason === "worker_offline";
  if (!infrastructure) return undefined;
  const eventTaskStatus = payloadText(payload, "task_status");
  const hasBudgetFlag =
    payload.infrastructure_budget_exhausted !== undefined ||
    payload.infra_budget_exhausted !== undefined;
  const budgetExhausted =
    payload.infrastructure_budget_exhausted === true ||
    payload.infra_budget_exhausted === true;
  if (budgetExhausted || (!hasBudgetFlag && eventTaskStatus === "blocked")) {
    return "budget_blocked";
  }
  const replacementQueued = hasReplacementCommand(payload);
  const recoveryType = recoveryEvent?.eventType;
  if (
    recoveryType === "merge.lease_lost" ||
    recoveryType === "merge.retry_scheduled" ||
    (eventTaskStatus === "review" && replacementQueued)
  ) {
    return "merge_retry";
  }
  if (
    eventTaskStatus !== undefined &&
    eventTaskStatus !== "ready" &&
    !replacementQueued
  ) {
    return "no_action";
  }
  if (
    recoveryType === "run.infrastructure_failure" ||
    eventTaskStatus === "ready" ||
    isConnectivityReason(reason) ||
    replacementQueued
  ) {
    return "auto_takeover";
  }
  return undefined;
}

function resolveNotice(
  failure: FailureSummaryView | null,
  events: RunEventView[],
): {
  failure: FailureSummaryView;
  outcome?: RecoveryOutcome;
  nextStepKey: HubMessageKey;
} | null {
  const recoveryEvent = activeRecoveryEvent(events);
  let resolvedFailure = failure;
  if (!resolvedFailure && recoveryEvent) {
    const payload = recoveryEvent.payload;
    const reason = payloadText(payload, "failure_reason");
    if (reason) {
      resolvedFailure = {
        class: payloadText(payload, "failure_class") ?? "infrastructure",
        reason,
        message:
          payloadText(payload, "message") ??
          payloadText(payload, "summary"),
      };
    }
  }
  if (!resolvedFailure) {
    const blocked = configurationBlockedEvent(events);
    const payload = blocked?.payload;
    const reason = payload ? payloadText(payload, "failure_reason") : undefined;
    if (payload && reason) {
      resolvedFailure = {
        class: payloadText(payload, "failure_class") ?? "configuration",
        reason,
        message:
          payloadText(payload, "message") ??
          payloadText(payload, "summary"),
        provider_auth_required:
          payload.provider_auth_required === true ||
          payloadText(payload, "attention_reason") === "provider_auth_required",
      };
    }
  }
  if (!resolvedFailure) return null;
  // The event page can end before the final failure (or contain an earlier
  // scheduled retry). Prefer the server's determination for this exact run.
  const mergeFailure = recoveryEvent?.eventType === "merge.failed" ? recoveryEvent.payload : null;
  const unconfirmed = resolvedFailure.merge_reconciliation_required ??
    (mergeFailure?.failure_class === "infrastructure" &&
      (mergeFailure.outcome === "budget_blocked" || mergeFailure.outcome === "project_archived" ||
        mergeFailure.attention_reason === "merge_reconciliation_required" ||
        mergeFailure.outcome === "merge_not_allowed"));
  if (unconfirmed) {
    const exhausted = mergeFailure?.outcome === "budget_blocked";
    return {
      failure: resolvedFailure,
      outcome: exhausted ? "budget_blocked" : "no_action",
      nextStepKey: exhausted ? "runs.failureNextStep.merge_budget_blocked" : "task.attentionNextStep.merge_reconciliation_required",
    };
  }
  if (mergeFailure?.attention_reason === "merge_not_allowed" && resolvedFailure.class === "configuration") {
    return { failure: resolvedFailure, outcome: "no_action", nextStepKey: "task.attentionNextStep.merge_not_allowed" };
  }
  const outcome = inferOutcome(resolvedFailure, recoveryEvent);
  const connectivity = isConnectivityReason(resolvedFailure.reason);
  const replacementQueued =
    recoveryEvent !== null && hasReplacementCommand(recoveryEvent.payload);
  let nextStepKey: HubMessageKey;
  if (outcome === "auto_takeover") {
    if (connectivity) {
      nextStepKey = replacementQueued
        ? "runs.failureNextStep.auto_takeover"
        : "runs.failureNextStep.lease_expired";
    } else {
      nextStepKey = replacementQueued
        ? "runs.failureNextStep.auto_takeover_infrastructure"
        : "runs.failureNextStep.infrastructure";
    }
  } else if (outcome === "merge_retry") {
    nextStepKey = connectivity
      ? "runs.failureNextStep.merge_retry"
      : "runs.failureNextStep.merge_retry_infrastructure";
  } else if (outcome) {
    nextStepKey = RECOVERY_NEXT_STEP_KEYS[outcome];
  } else if (resolvedFailure.reason === "worker_offline") {
    nextStepKey = "runs.failureNextStep.worker_offline";
  } else if (isProviderAuthFailure(resolvedFailure, events)) {
    nextStepKey = "runs.failureNextStep.provider_auth_required";
  } else if (resolvedFailure.class === "infrastructure") {
    nextStepKey = "runs.failureNextStep.infrastructure";
  } else if (resolvedFailure.class === "configuration") {
    nextStepKey = "runs.failureNextStep.configuration";
  } else {
    nextStepKey = "runs.failureNextStep.task";
  }
  return { failure: resolvedFailure, outcome, nextStepKey };
}

export function RunFailureNotice({
  failure,
  events = [],
  mergeHeldAt,
  className,
}: {
  failure?: FailureSummaryView | null;
  events?: RunEventView[];
  mergeHeldAt?: string;
  className?: string;
}) {
  const { t } = useHubI18n();
  if (mergeHeldAt) {
    return (
      <div role="status" data-merge-hold={mergeHeldAt}
        className={cn("rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-warning", className)}>
        <p className="font-semibold">{t("runs.mergeHold")}</p>
        <p>{t("runs.mergeHoldStep")}</p>
      </div>
    );
  }
  const notice = resolveNotice(failure ?? null, events);
  if (!notice) return null;
  const { failure: resolved, outcome, nextStepKey } = notice;
  const classLabel =
    resolved.class === "infrastructure"
      ? t("runs.failureInfra")
      : resolved.class === "configuration"
        ? t("runs.failureConfiguration")
        : t("runs.failureTask");
  return (
    <div
      data-run-failure={resolved.class}
      data-run-failure-reason={resolved.reason}
      data-run-recovery={outcome ?? "none"}
      className={cn(
        "rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-danger",
        className,
      )}
    >
      <p>
        <span className="font-semibold">
          {t("runs.failure")}: {classLabel}
        </span>
      </p>
      <p data-run-failure-reason-code="true">
        <span className="font-semibold">{t("runs.failureReason")}:</span>{" "}
        <span className="font-mono">{resolved.reason}</span>
      </p>
      {resolved.message ? <p>{resolved.message}</p> : null}
      {outcome ? (
        <p data-run-recovery-label={outcome}>
          <span className="font-semibold">{t("runs.recoveryOutcome")}:</span>{" "}
          {t(RECOVERY_LABEL_KEYS[outcome])}
        </p>
      ) : null}
      <p data-run-failure-next-step="true">
        <span className="font-semibold">{t("runs.failureNextStep")}:</span>{" "}
        {t(nextStepKey)}
      </p>
    </div>
  );
}
