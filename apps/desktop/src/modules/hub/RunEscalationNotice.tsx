import { Badge } from "@atrium/ui";
import type { HubMessageKey } from "./catalog";
import { useHubI18n } from "./i18n";
import type { RunEscalationView, RunEventView, RunView } from "./types";

const ESCALATION_REASON_KEYS: Record<string, HubMessageKey> = {
  new_hypothesis_after_substantive_failure:
    "runs.escalation.reason.new_hypothesis_after_substantive_failure",
};

const ESCALATION_SKIP_REASON_KEYS: Record<string, HubMessageKey> = {
  disabled: "runs.escalation.skip.disabled",
  already_escalated: "runs.escalation.skip.already_escalated",
  retry_limit_exhausted: "runs.escalation.skip.retry_limit_exhausted",
  not_substantive_failure: "runs.escalation.skip.not_substantive_failure",
  hypothesis_missing: "runs.escalation.skip.hypothesis_missing",
  hypothesis_repeated: "runs.escalation.skip.hypothesis_repeated",
  model_unavailable: "runs.escalation.skip.model_unavailable",
  capacity_unavailable: "runs.escalation.skip.capacity_unavailable",
  budget_insufficient: "runs.escalation.skip.budget_insufficient",
};

type EscalationPhase = "triggered" | "applied" | "invalidated";

interface EscalationSkipEvent {
  seq: number;
  reason: string;
  phase?: string;
}

function isRunId(value: unknown): value is string {
  return typeof value === "string" && value.trim().length > 0;
}

function eventPayload(event: RunEventView): Record<string, unknown> {
  return event.payload && typeof event.payload === "object"
    ? event.payload
    : {};
}

function latestEscalationSkipEvent(
  events: RunEventView[] | undefined,
  runId?: string,
): EscalationSkipEvent | null {
  if (!events || events.length === 0) return null;
  let latest: EscalationSkipEvent | null = null;
  for (const event of events) {
    if (runId && isRunId(event.run_id) && event.run_id !== runId) continue;
    const payload = eventPayload(event);
    const eventType =
      typeof payload.event_type === "string" ? payload.event_type : event.type;
    if (eventType !== "run.escalation_skipped") continue;
    const reason = typeof payload.reason === "string" ? payload.reason : "";
    const phase = typeof payload.phase === "string" ? payload.phase : undefined;
    if (!latest || event.seq >= latest.seq) {
      latest = { seq: event.seq, reason, phase };
    }
  }
  return latest;
}

function escalationPhase(
  escalation: RunEscalationView,
  runId: string | undefined,
  skip: EscalationSkipEvent | null,
): EscalationPhase {
  const isTriggeringRun =
    Boolean(runId) &&
    Boolean(escalation.trigger_run_id) &&
    escalation.trigger_run_id === runId;
  if (isTriggeringRun) {
    return skip ? "invalidated" : "triggered";
  }
  return "applied";
}

function skipReasonLabelKey(reason: string | undefined): HubMessageKey | undefined {
  if (!reason) return undefined;
  return ESCALATION_SKIP_REASON_KEYS[reason];
}

export function RunEscalationBadge({
  escalation,
  runId,
  events,
}: {
  escalation?: RunEscalationView;
  runId?: string;
  events?: RunEventView[];
}) {
  const { t } = useHubI18n();
  if (!escalation) return null;
  const skip = latestEscalationSkipEvent(events, runId);
  const phase = escalationPhase(escalation, runId, skip);
  const labelKey =
    phase === "applied"
      ? "runs.escalatedBadge"
      : phase === "invalidated"
        ? "runs.escalationSkippedBadge"
        : "runs.escalationRecordedBadge";
  return (
    <Badge
      variant={phase === "invalidated" ? "neutral" : "warning"}
      data-escalation-badge="true"
      data-run-escalated={phase === "applied" ? "true" : "false"}
      data-run-escalation-phase={phase}
      data-escalation-model={escalation.model}
    >
      {t(labelKey)}
    </Badge>
  );
}

export function RunEscalationNotice({
  escalation,
  runId,
  events,
  usageSource,
}: {
  escalation: RunEscalationView;
  runId?: string;
  events?: RunEventView[];
  usageSource: Pick<RunView, "usage" | "usage_status">;
}) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const reasonKey = ESCALATION_REASON_KEYS[escalation.reason];
  const reasonLabel = reasonKey ? t(reasonKey) : escalation.reason;
  const skip = latestEscalationSkipEvent(events, runId);
  const phase = escalationPhase(escalation, runId, skip);
  const skipReason = skip?.reason;
  const skipKey = skipReasonLabelKey(skipReason);
  const skipReasonLabel = skipKey ? t(skipKey) : skipReason;
  const headingKey =
    phase === "applied"
      ? "runs.escalationApplied"
      : phase === "invalidated"
        ? "runs.escalationInvalidated"
        : "runs.escalationRecorded";
  const lifecycleNoteKey =
    phase === "applied"
      ? "runs.escalationAppliedNote"
      : phase === "invalidated"
        ? "runs.escalationInvalidatedNote"
        : "runs.escalationRecordedNote";
  const showTrigger =
    Boolean(escalation.trigger_run_id) && escalation.trigger_run_id !== runId;
  const costStatus = usageSource.usage_status?.cost_micros;
  const actualCostMicros = phase === "applied" && (costStatus == null || costStatus === "known")
    ? usageSource.usage?.cost_micros : undefined;

  return (
    <div
      data-run-escalation="true"
      data-escalation-phase={phase}
      data-escalation-reason={escalation.reason}
      data-escalation-model={escalation.model}
      data-escalation-cost-micros={escalation.estimated_cost_micros}
      data-escalation-skip-reason={skipReason || undefined}
      className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1.5 text-xs text-warning"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <h4
          className="font-semibold"
          data-run-escalation-heading={phase}
        >
          {t(headingKey)}
        </h4>
        <Badge variant="warning" data-run-escalation-reason-label="true">
          {reasonLabel}
        </Badge>
      </div>
      <p className="mt-1 text-[11px]" data-run-escalation-lifecycle={phase}>
        {t(lifecycleNoteKey)}
      </p>
      {phase === "invalidated" && skipReasonLabel ? (
        <p className="mt-1 text-[11px]" data-run-escalation-skip-note="true">
          <span className="font-semibold">{t("runs.escalationSkipReason")}</span>
          {": "}
          <span data-run-escalation-skip-reason-label="true">
            {skipReasonLabel}
          </span>
          {skipKey && skipReason ? (
            <> <span className="font-mono text-[10px] opacity-80">{skipReason}</span></>
          ) : null}
        </p>
      ) : null}
      <dl className="mt-1 grid gap-1 sm:grid-cols-2">
        <div className="min-w-0 sm:col-span-2">
          <dt className="text-[10px] uppercase tracking-wide opacity-80">
            {t("runs.escalationReason")}
          </dt>
          <dd className="break-words text-primary" data-run-escalation-reason-value="true">
            {reasonLabel}{" "}
            <span className="font-mono text-[10px] text-muted">{escalation.reason}</span>
          </dd>
        </div>
        <div className="min-w-0">
          <dt className="text-[10px] uppercase tracking-wide opacity-80">
            {t("runs.escalationModel")}
          </dt>
          <dd className="break-words font-mono text-primary" data-run-escalation-model="true">
            {escalation.model}
          </dd>
        </div>
        <div className="min-w-0">
          <dt className="text-[10px] uppercase tracking-wide opacity-80">
            {t("runs.escalationCost")}
          </dt>
          <dd className="text-primary" data-run-escalation-cost="true">
            {i18n.formatCost(escalation.estimated_cost_micros)}
          </dd>
        </div>
        {typeof actualCostMicros === "number" ? (
          <div className="min-w-0">
            <dt className="text-[10px] uppercase tracking-wide opacity-80">
              {t("runs.escalationActualCost")}
            </dt>
            <dd className="text-primary" data-run-escalation-actual-cost="true">
              {i18n.formatCost(actualCostMicros)}
            </dd>
          </div>
        ) : null}
        {escalation.failure_reason ? (
          <div className="min-w-0">
            <dt className="text-[10px] uppercase tracking-wide opacity-80">
              {t("runs.failureReason")}
            </dt>
            <dd className="break-words font-mono text-primary" data-run-escalation-failure="true">
              {escalation.failure_reason}
            </dd>
          </div>
        ) : null}
        <div className="min-w-0 sm:col-span-2">
          <dt className="text-[10px] uppercase tracking-wide opacity-80">
            {t("runs.escalationHypothesis")}
          </dt>
          <dd
            className="break-words font-mono text-[11px] text-primary"
            data-run-escalation-hypothesis="true"
          >
            {escalation.hypothesis}
          </dd>
        </div>
      </dl>
      {showTrigger ? (
        <p className="mt-1 font-mono text-[10px] text-secondary">
          {t("runs.escalationTriggeredBy", { id: escalation.trigger_run_id ?? "" })}
        </p>
      ) : null}
    </div>
  );
}

export function RunEscalationSkipNotice({
  runId,
  events,
}: {
  runId?: string;
  events?: RunEventView[];
}) {
  const { t } = useHubI18n();
  const skip = latestEscalationSkipEvent(events, runId);
  if (!skip) return null;
  const skipKey = skipReasonLabelKey(skip.reason);
  const skipReasonLabel = skipKey ? t(skipKey) : skip.reason;
  const dispatchPhase = skip.phase === "dispatch_revalidation";
  return (
    <div
      data-run-escalation-skipped="true"
      data-escalation-skip-reason={skip.reason}
      data-escalation-skip-phase={skip.phase}
      className="rounded-sm border border-subtle bg-panel-raised px-2 py-1.5 text-xs text-secondary"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <h4 className="font-semibold text-primary">
          {t(
            dispatchPhase
              ? "runs.escalationInvalidated"
              : "runs.escalationSkippedBadge",
          )}
        </h4>
        <Badge variant="neutral" data-run-escalation-skip-reason-label="true">
          {skipReasonLabel}
        </Badge>
        {skipKey && skip.reason ? (
          <span className="font-mono text-[10px] text-muted">{skip.reason}</span>
        ) : null}
      </div>
      <p className="mt-1 text-[11px]">
        {t(
          dispatchPhase
            ? "runs.escalationInvalidatedNote"
            : "runs.escalationSkippedNote",
        )}
      </p>
    </div>
  );
}
