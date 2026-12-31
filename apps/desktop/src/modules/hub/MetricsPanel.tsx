import * as React from "react";
import { BarChart3, ExternalLink, RefreshCw } from "lucide-react";
import { Badge, Button, Input, Select } from "@atrium/ui";
import { isNetworkError, isRevokedError, localizedError, requireResponseMatch } from "./errors";
import { TeamFilter, type TeamFilterState, useRecheckTeam } from "./TeamFilter";
import { HubApiError } from "./types";
import { useHubI18n } from "./i18n";
import type { HubI18n, HubMessageKey } from "./catalog";
import type { HubApi, ProjectMetricsQuery, ProjectMetricsView } from "./types";

const UTC_TIMESTAMP_RE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{3})?Z$/;

const LOOP_STATE_KEYS: Record<string, HubMessageKey> = {
  active: "metrics.loopState.active",
  paused: "metrics.loopState.paused",
  draining: "metrics.loopState.draining",
  stopped: "metrics.loopState.stopped",
};

function loopStateLabel(t: HubI18n["t"], state: string): string {
  const key = LOOP_STATE_KEYS[state];
  return key ? t(key) : state;
}

function stopReasonLabel(t: HubI18n["t"], reason: string | undefined): string {
  if (!reason) return "";
  const key = `metrics.loopStopReason.${reason}` as HubMessageKey;
  return key in LOOP_STOP_REASON_KEYS ? t(key) : reason;
}

const LOOP_STOP_REASON_KEYS: Record<string, true> = {
  "metrics.loopStopReason.stopped_by_human": true,
  "metrics.loopStopReason.queue_empty": true,
  "metrics.loopStopReason.budget_exhausted": true,
  "metrics.loopStopReason.deadline": true,
  "metrics.loopStopReason.repeated_failure": true,
  "metrics.loopStopReason.no_progress": true,
  "metrics.loopStopReason.paused_by_human": true,
  "metrics.loopStopReason.paused_by_schedule": true,
  "metrics.loopStopReason.paused_for_deploy": true,
  "metrics.loopStopReason.opencode_unavailable": true,
  "metrics.loopStopReason.max_attempts": true,
  "metrics.loopStopReason.unexpected_error": true,
};

export interface MetricsPanelProps {
  teamFilter: TeamFilterState;
  api: HubApi;
  projectId: string;
  onOpenModule?: (
    module: "design" | "capture" | "brief" | "ops" | "hub",
    context?: { taskId?: string; projectId?: string },
  ) => void;
}

export function MetricsPanel({ api, projectId, onOpenModule, teamFilter }: MetricsPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [metrics, setMetrics] = React.useState<ProjectMetricsView | null>(null);
  const [loading, setLoading] = React.useState(true);
  const [failure, setFailure] = React.useState<{ teamId?: string; error: unknown } | null>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [from, setFrom] = React.useState("");
  const [to, setTo] = React.useState("");
  const [bucket, setBucket] = React.useState<"" | "hour" | "day">("");
  const [roleKey, setRoleKey] = React.useState("");
  const [appliedQuery, setAppliedQuery] = React.useState<ProjectMetricsQuery | undefined>(
    undefined,
  );
  const [filterError, setFilterError] = React.useState<string | null>(null);

  const { teamId, blocked } = teamFilter;
  const error = failure?.teamId === teamId ? failure?.error : null;
  useRecheckTeam(teamFilter, error);
  React.useLayoutEffect(() => {
    let cancelled = false;
    setMetrics(null);
    setLoading(!blocked);
    setFailure(null);
    if (blocked) return;
    const query = teamId ? { ...appliedQuery, team_id: teamId } : appliedQuery;
    const request = query ? api.getMetrics(projectId, query) : api.getMetrics(projectId);
    request
      .then((result) => {
        if (cancelled) return;
        requireResponseMatch(result?.project_id === projectId);
        setMetrics(result);
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setFailure({ teamId, error: caught });
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, teamId, blocked, reloadKey, appliedQuery]);

  const applyFilters = () => {
    const nextFrom = from.trim();
    const nextTo = to.trim();
    if (nextFrom && !UTC_TIMESTAMP_RE.test(nextFrom)) {
      setFilterError(t("metrics.filterInvalid"));
      return;
    }
    if (nextTo && !UTC_TIMESTAMP_RE.test(nextTo)) {
      setFilterError(t("metrics.filterInvalid"));
      return;
    }
    if (nextFrom && nextTo && nextFrom >= nextTo) {
      setFilterError(t("metrics.filterInvalid"));
      return;
    }
    setFilterError(null);
    const query: ProjectMetricsQuery = {
      ...(nextFrom ? { from: nextFrom } : {}),
      ...(nextTo ? { to: nextTo } : {}),
      ...(bucket ? { bucket } : {}),
      ...(roleKey ? { role_key: roleKey } : {}),
    };
    setAppliedQuery(Object.keys(query).length > 0 ? query : undefined);
    setReloadKey((key) => key + 1);
  };

  const resetFilters = () => {
    setFrom("");
    setTo("");
    setBucket("");
    setRoleKey("");
    setFilterError(null);
    setAppliedQuery(undefined);
    setReloadKey((key) => key + 1);
  };

  return (
    <section
      data-hub-view="metrics"
      aria-label={t("metrics.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <BarChart3 className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("metrics.title")}</h2>
        <TeamFilter filter={teamFilter} />
        <span className="text-xs text-muted">{t("metrics.seriesNote")}</span>
        {onOpenModule ? (
          <Button
            variant="ghost"
            size="xs"
            className="ml-auto motion-reduce:transition-none"
            onClick={() => onOpenModule("ops", { projectId })}
          >
            <ExternalLink className="size-3.5" aria-hidden="true" />
            {t("metrics.openOps")}
          </Button>
        ) : null}
      </div>
      <div className="min-h-0 flex-1 overflow-auto p-3">
        <form
          aria-label={t("metrics.title")}
          className="mx-auto mb-3 grid max-w-6xl gap-2 rounded-md border border-subtle bg-panel p-2 sm:grid-cols-[repeat(4,minmax(0,1fr))_auto] sm:items-end"
          onSubmit={(event) => {
            event.preventDefault();
            applyFilters();
          }}
        >
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-metrics-from">
            {t("metrics.from")}
            <Input
              id="hub-metrics-from"
              placeholder="2026-12-14T12:00:00.000Z"
              value={from}
              onChange={(event) => setFrom(event.target.value)}
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-metrics-to">
            {t("metrics.to")}
            <Input
              id="hub-metrics-to"
              placeholder="2026-12-15T12:00:00.000Z"
              value={to}
              onChange={(event) => setTo(event.target.value)}
            />
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-metrics-bucket">
            {t("metrics.bucket")}
            <Select
              id="hub-metrics-bucket"
              value={bucket}
              onChange={(event) => setBucket(event.target.value as "" | "hour" | "day")}
            >
              <option value="">{t("metrics.bucket.default")}</option>
              <option value="hour">{t("metrics.bucket.hour")}</option>
              <option value="day">{t("metrics.bucket.day")}</option>
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-metrics-role">
            {t("metrics.roleFilter")}
            <Select
              id="hub-metrics-role"
              value={roleKey}
              onChange={(event) => setRoleKey(event.target.value)}
            >
              <option value="">{t("metrics.roleFilter.all")}</option>
              <option value="programmer">{t("knowledge.role.programmer")}</option>
              <option value="designer">{t("knowledge.role.designer")}</option>
              <option value="reviewer">{t("knowledge.role.reviewer")}</option>
              <option value="orchestrator">{t("knowledge.role.orchestrator")}</option>
              <option value="qa">{t("knowledge.role.qa")}</option>
            </Select>
          </label>
          <div className="flex items-center gap-1.5">
            <Button type="submit" variant="primary" size="xs" data-metrics-apply="true">
              {t("metrics.applyFilters")}
            </Button>
            <Button type="button" variant="ghost" size="xs" onClick={resetFilters}>
              {t("metrics.resetFilters")}
            </Button>
          </div>
          {filterError ? (
            <p role="alert" className="text-xs text-danger sm:col-span-5">
              {filterError}
            </p>
          ) : null}
        </form>
        {loading && !metrics ? (
          <div role="status" className="rounded-md border border-subtle bg-panel p-4 text-sm text-secondary">
            {t("metrics.loading")}
          </div>
        ) : null}
        {error ? (
          <div
            role="alert"
            data-hub-state={isNetworkError(error) ? "offline" : isRevokedError(error) ? "revoked" : "error"}
            className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-3 py-2 text-xs text-danger"
          >
            <span>
              {error instanceof HubApiError && error.status === 404 && !teamId && teamFilter.teams.length
                ? <span data-hub-team-hint="true">{t("teamFilter.metricsHint")}</span>
                : `${t("metrics.error")} ${localizedError(i18n, error)}`}
            </span>
            <Button
              variant="secondary"
              size="xs"
              onClick={() => setReloadKey((key) => key + 1)}
              className="motion-reduce:transition-none"
            >
              <RefreshCw className="size-3" aria-hidden="true" />
              {t("common.retry")}
            </Button>
          </div>
        ) : null}

        {metrics ? (
          <div className="mx-auto grid max-w-6xl gap-3">
            <div className="flex flex-wrap items-center gap-2 rounded-md border border-subtle bg-panel px-3 py-2 text-xs text-secondary">
              <Badge variant="outline">{t("metrics.window")}</Badge>
              <span>
                {t("metrics.from")}: {i18n.formatDate(metrics.window.from)}
              </span>
              <span>
                {t("metrics.to")}: {i18n.formatDate(metrics.window.to)}
              </span>
              <span>
                {t("metrics.bucket")}: {t(`metrics.bucket.${metrics.window.bucket}`)}
              </span>
              <span className="ml-auto text-muted">{t("metrics.errorsNote")}</span>
            </div>

            {metrics.runs.total_runs === 0 && metrics.tasks.total_tasks === 0 ? (
              <div
                data-hub-state="empty"
                className="rounded-md border border-dashed border-default bg-panel p-4 text-xs text-muted"
              >
                {t("metrics.noData")}
              </div>
            ) : null}

            {metrics.role_metrics && metrics.role_metrics.length > 0 ? (
              <section
                data-metrics-section="roles"
                aria-label={t("metrics.roleMetrics")}
                className="grid gap-2 rounded-md border border-subtle bg-panel p-3"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                    {t("metrics.roleMetrics")}
                  </h3>
                  {metrics.role_filter ? (
                    <Badge variant="brand" data-role-filter={metrics.role_filter}>
                      {t("metrics.roleFilter.active", { role: metrics.role_filter })}
                    </Badge>
                  ) : null}
                </div>
                <div className="grid gap-2 lg:grid-cols-2">
                  {metrics.role_metrics.map((role) => (
                    <article
                      key={role.role_key}
                      data-role-metric={role.role_key}
                      className="grid gap-2 rounded-md border border-subtle bg-panel-raised p-2 text-xs"
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <h4 className="font-mono text-sm font-semibold text-primary">
                          {role.role_key}
                        </h4>
                        <Badge
                          variant={
                            role.hiring_projection.recommendation === "hire"
                              ? "warning"
                              : "success"
                          }
                          data-hiring-recommendation={role.hiring_projection.recommendation}
                        >
                          {t(
                            role.hiring_projection.recommendation === "hire"
                              ? "metrics.hiring.hire"
                              : "metrics.hiring.no_hire",
                          )}
                        </Badge>
                      </div>
                      <div className="grid gap-2 sm:grid-cols-2">
                        <dl className="grid grid-cols-2 gap-x-2 gap-y-1">
                          <dt className="col-span-2 text-xs uppercase tracking-wide text-muted">
                            {t("metrics.capacity")}
                          </dt>
                          <StatRow
                            label={t("metrics.activeAgents")}
                            value={i18n.formatNumber(role.capacity.active_agents)}
                          />
                          <StatRow
                            label={t("metrics.disabledAgents")}
                            value={i18n.formatNumber(role.capacity.disabled_agents)}
                          />
                          <StatRow
                            label={t("metrics.activeRuns")}
                            value={i18n.formatNumber(role.capacity.active_runs)}
                          />
                          <StatRow
                            label={t("metrics.utilization")}
                            value={
                              role.capacity.utilization_percent !== null &&
                              role.capacity.utilization_percent !== undefined
                                ? `${i18n.formatNumber(role.capacity.utilization_percent)}%`
                                : "—"
                            }
                          />
                        </dl>
                        <dl className="grid grid-cols-2 gap-x-2 gap-y-1">
                          <dt className="col-span-2 text-xs uppercase tracking-wide text-muted">
                            {t("metrics.queue")}
                          </dt>
                          <StatRow
                            label={t("metrics.queueDepth")}
                            value={i18n.formatNumber(role.queue.queue_depth)}
                          />
                          <StatRow
                            label={t("metrics.roleQueueReady")}
                            value={i18n.formatNumber(role.queue.ready)}
                          />
                          <StatRow
                            label={t("metrics.roleQueueRunning")}
                            value={i18n.formatNumber(role.queue.running)}
                          />
                          <StatRow
                            label={t("metrics.roleQueueBlocked")}
                            value={i18n.formatNumber(role.queue.blocked)}
                          />
                          <StatRow
                            label={t("metrics.roleQueueDone")}
                            value={i18n.formatNumber(role.queue.done)}
                          />
                        </dl>
                      </div>
                      <dl className="grid grid-cols-3 gap-x-2 gap-y-1">
                        <dt className="col-span-3 text-xs uppercase tracking-wide text-muted">
                          {t("metrics.roleRuns")}
                        </dt>
                        <StatRow
                          label={t("metrics.roleRunsTotal")}
                          value={i18n.formatNumber(role.runs.total)}
                        />
                        <StatRow
                          label={t("metrics.roleRunsSucceeded")}
                          value={i18n.formatNumber(role.runs.succeeded)}
                        />
                        <StatRow
                          label={t("metrics.roleRunsFailed")}
                          value={i18n.formatNumber(role.runs.failed)}
                        />
                      </dl>
                      <div className="rounded-sm border border-subtle bg-panel p-2">
                        <h5 className="text-xs uppercase tracking-wide text-muted">
                          {t("metrics.hiringProjection")}
                        </h5>
                        <p className="mt-0.5 text-primary">
                          {t("metrics.rationale")}: {role.hiring_projection.rationale}
                        </p>
                        <dl className="mt-1 grid grid-cols-2 gap-x-2 gap-y-1">
                          <dt className="col-span-2 text-xs uppercase tracking-wide text-muted">
                            {t("metrics.evidence")}
                          </dt>
                          <StatRow
                            label={t("metrics.queueDepth")}
                            value={i18n.formatNumber(role.hiring_projection.evidence.queue_depth)}
                          />
                          <StatRow
                            label={t("metrics.activeAgents")}
                            value={i18n.formatNumber(role.hiring_projection.evidence.active_agents)}
                          />
                          <StatRow
                            label={t("metrics.activeRuns")}
                            value={i18n.formatNumber(role.hiring_projection.evidence.active_runs)}
                          />
                          <StatRow
                            label={t("metrics.roleQueueReady")}
                            value={i18n.formatNumber(role.hiring_projection.evidence.ready_tasks)}
                          />
                          <StatRow
                            label={t("metrics.hiring.extraAgents")}
                            value={i18n.formatNumber(role.hiring_projection.suggested_extra_agents)}
                          />
                          <StatRow
                            label={t("metrics.hiring.confidence")}
                            value={t(
                              role.hiring_projection.confidence === "high"
                                ? "metrics.hiring.confidence.high"
                                : role.hiring_projection.confidence === "medium"
                                  ? "metrics.hiring.confidence.medium"
                                  : "metrics.hiring.confidence.low",
                            )}
                          />
                        </dl>
                      </div>
                    </article>
                  ))}
                </div>
              </section>
            ) : null}

            <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
              <MetricCard label={t("metrics.totalRuns")} value={i18n.formatNumber(metrics.runs.total_runs)} />
              <MetricCard label={t("metrics.succeeded")} value={i18n.formatNumber(metrics.runs.by_status.succeeded)} />
              <MetricCard label={t("metrics.failed")} value={i18n.formatNumber(metrics.runs.by_status.failed)} />
              <MetricCard label={t("metrics.active")} value={i18n.formatNumber(metrics.runs.active_runs)} />
              <MetricCard label={t("metrics.retries")} value={i18n.formatNumber(metrics.runs.retry_runs)} />
              <MetricCard label={t("metrics.merged")} value={i18n.formatNumber(metrics.runs.merged_runs)} />
              <MetricCard
                label={t("metrics.verify")}
                value={t("metrics.verifyValue", {
                  passed: i18n.formatNumber(metrics.runs.verify.passed),
                  failed: i18n.formatNumber(metrics.runs.verify.failed),
                })}
              />
              <MetricCard
                label={t("metrics.avgDuration")}
                value={t("runs.duration", { ms: i18n.formatNumber(metrics.runs.durations.average_ms) })}
              />
            </div>

            <div className="grid gap-3 lg:grid-cols-2">
              <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("metrics.throughput")}>
                <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                  {t("metrics.throughput")}
                </h3>
                {metrics.throughput.length === 0 ? (
                  <p className="text-xs text-muted">{t("metrics.noData")}</p>
                ) : (
                  <>
                    <ThroughputChart metrics={metrics} />
                    <div className="mt-2 overflow-auto">
                      <table className="w-full border-collapse text-left text-xs">
                        <caption className="sr-only">{t("metrics.chartLabel")}</caption>
                        <thead className="text-xs uppercase tracking-wide text-muted">
                          <tr>
                            <th scope="col" className="px-1.5 py-1 font-semibold">
                              {t("metrics.bucketStart")}
                            </th>
                            <th scope="col" className="px-1.5 py-1 text-right font-semibold">
                              {t("metrics.started")}
                            </th>
                            <th scope="col" className="px-1.5 py-1 text-right font-semibold">
                              {t("metrics.finished")}
                            </th>
                            <th scope="col" className="px-1.5 py-1 text-right font-semibold">
                              {t("metrics.succeeded")}
                            </th>
                            <th scope="col" className="px-1.5 py-1 text-right font-semibold">
                              {t("metrics.failed")}
                            </th>
                          </tr>
                        </thead>
                        <tbody>
                          {metrics.throughput.map((bucket) => (
                            <tr key={bucket.bucket_start} className="border-t border-subtle">
                              <td className="px-1.5 py-1 text-secondary">{i18n.formatDate(bucket.bucket_start)}</td>
                              <td className="px-1.5 py-1 text-right font-mono text-primary">
                                {i18n.formatNumber(bucket.runs_started)}
                              </td>
                              <td className="px-1.5 py-1 text-right font-mono text-primary">
                                {i18n.formatNumber(bucket.runs_finished)}
                              </td>
                              <td className="px-1.5 py-1 text-right font-mono text-success">
                                {i18n.formatNumber(bucket.runs_succeeded)}
                              </td>
                              <td className="px-1.5 py-1 text-right font-mono text-danger">
                                {i18n.formatNumber(bucket.runs_failed)}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  </>
                )}
              </section>

              <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("metrics.tasks")}>
                <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                  {t("metrics.tasks")}
                </h3>
                <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs sm:grid-cols-3">
                  <StatRow label={t("metrics.totalTasks")} value={i18n.formatNumber(metrics.tasks.total_tasks)} />
                  <StatRow label={t("metrics.ready")} value={i18n.formatNumber(metrics.tasks.by_status.ready)} />
                  <StatRow label={t("metrics.running")} value={i18n.formatNumber(metrics.tasks.by_status.running)} />
                  <StatRow label={t("metrics.review")} value={i18n.formatNumber(metrics.tasks.by_status.review)} />
                  <StatRow label={t("metrics.done")} value={i18n.formatNumber(metrics.tasks.by_status.done)} />
                  <StatRow label={t("metrics.blocked")} value={i18n.formatNumber(metrics.tasks.by_status.blocked)} />
                  <StatRow
                    label={t("metrics.needsAttention")}
                    value={i18n.formatNumber(metrics.tasks.needs_attention_tasks)}
                  />
                  <StatRow
                    label={t("metrics.agentAttempts")}
                    value={i18n.formatNumber(metrics.tasks.agent_attempts_total)}
                  />
                  <StatRow
                    label={t("metrics.infraAttempts")}
                    value={i18n.formatNumber(metrics.tasks.infra_attempts_total)}
                  />
                </dl>
              </section>
            </div>

            <div className="grid gap-3 lg:grid-cols-2">
              <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("metrics.cost")}>
                <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                  {t("metrics.cost")}
                </h3>
                <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs sm:grid-cols-3">
                  <StatRow label={t("metrics.spend")} value={i18n.formatCost(metrics.cost.cost_micros)} />
                  <StatRow label={t("metrics.tokens")} value={i18n.formatNumber(metrics.cost.total_tokens)} />
                  <StatRow label={t("metrics.tokensIn")} value={i18n.formatNumber(metrics.cost.tokens_in)} />
                  <StatRow label={t("metrics.tokensOut")} value={i18n.formatNumber(metrics.cost.tokens_out)} />
                  <StatRow label={t("metrics.entries")} value={i18n.formatNumber(metrics.cost.entries)} />
                  <StatRow
                    label={t("metrics.unknownCost")}
                    value={i18n.formatNumber(metrics.cost.unknown_cost_entries)}
                  />
                </dl>
                {metrics.cost.by_bucket.length > 0 ? (
                  <>
                    <CostChart metrics={metrics} />
                    <div className="mt-2 overflow-auto">
                      <table className="w-full border-collapse text-left text-xs">
                        <caption className="sr-only">{t("metrics.perBucket")}</caption>
                        <thead className="text-xs uppercase tracking-wide text-muted">
                          <tr>
                            <th scope="col" className="px-1.5 py-1 font-semibold">
                              {t("metrics.bucketStart")}
                            </th>
                            <th scope="col" className="px-1.5 py-1 text-right font-semibold">
                              {t("metrics.entries")}
                            </th>
                            <th scope="col" className="px-1.5 py-1 text-right font-semibold">
                              {t("metrics.spend")}
                            </th>
                            <th scope="col" className="px-1.5 py-1 text-right font-semibold">
                              {t("metrics.tokens")}
                            </th>
                          </tr>
                        </thead>
                        <tbody>
                          {metrics.cost.by_bucket.map((bucket) => (
                            <tr key={bucket.bucket_start} className="border-t border-subtle">
                              <td className="px-1.5 py-1 text-secondary">{i18n.formatDate(bucket.bucket_start)}</td>
                              <td className="px-1.5 py-1 text-right font-mono text-primary">
                                {i18n.formatNumber(bucket.entries)}
                              </td>
                              <td className="px-1.5 py-1 text-right font-mono text-primary">
                                {i18n.formatCost(bucket.cost_micros)}
                              </td>
                              <td className="px-1.5 py-1 text-right font-mono text-primary">
                                {i18n.formatNumber(bucket.total_tokens)}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  </>
                ) : null}
              </section>

              <div className="grid content-start gap-3">
                <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("metrics.failures")}>
                  <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                    {t("metrics.failures")}
                  </h3>
                  <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs">
                    <StatRow
                      label={t("metrics.infraFailures")}
                      value={i18n.formatNumber(metrics.failures.infrastructure)}
                    />
                    <StatRow
                      label={t("metrics.taskFailures")}
                      value={i18n.formatNumber(metrics.failures.task_attributable)}
                    />
                    <StatRow
                      label={t("metrics.reviewRejections")}
                      value={i18n.formatNumber(metrics.failures.review_rejection)}
                    />
                    <StatRow
                      label={t("metrics.configFailures")}
                      value={i18n.formatNumber(metrics.failures.configuration)}
                    />
                  </dl>
                  {metrics.failures.by_reason.length > 0 ? (
                    <div className="mt-2">
                      <h4 className="text-xs uppercase tracking-wide text-muted">{t("metrics.byReason")}</h4>
                      <ul className="mt-1 grid gap-0.5 text-xs">
                        {metrics.failures.by_reason.map((entry) => (
                          <li key={entry.reason} className="flex justify-between gap-2">
                            <span className="font-mono text-secondary">{entry.reason}</span>
                            <span className="text-primary">{i18n.formatNumber(entry.count)}</span>
                          </li>
                        ))}
                      </ul>
                    </div>
                  ) : null}
                </section>

                <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("metrics.reviews")}>
                  <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                    {t("metrics.reviews")}
                  </h3>
                  <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs">
                    <StatRow
                      label={t("metrics.reviewDecisions")}
                      value={i18n.formatNumber(metrics.reviews.total_decisions)}
                    />
                    <StatRow
                      label={t("metrics.humanReviews")}
                      value={i18n.formatNumber(metrics.reviews.human)}
                    />
                    <StatRow
                      label={t("metrics.agentReviews")}
                      value={i18n.formatNumber(metrics.reviews.reviewer_agent)}
                    />
                  </dl>
                </section>

                <section
                  className="rounded-md border border-subtle bg-panel p-3"
                  aria-label={t("metrics.design")}
                  data-metrics-section="design"
                >
                  <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                    {t("metrics.design")}
                  </h3>
                  <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs">
                    <StatRow
                      label={t("metrics.designStudies")}
                      value={i18n.formatNumber(metrics.design.studies_total)}
                    />
                    <StatRow
                      label={t("metrics.designVariants")}
                      value={i18n.formatNumber(metrics.design.variants_total)}
                    />
                    <StatRow
                      label={t("metrics.designDecisions")}
                      value={i18n.formatNumber(metrics.design.decisions_total)}
                    />
                    <StatRow
                      label={t("metrics.designRenderJobs")}
                      value={i18n.formatNumber(metrics.design.render_jobs_total)}
                    />
                    <StatRow
                      label={t("metrics.designRenderFailed")}
                      value={i18n.formatNumber(metrics.design.render_jobs_failed)}
                    />
                  </dl>
                </section>

                <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("metrics.loop")}>
                  <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                    {t("metrics.loop")}
                  </h3>
                  <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs">
                    <StatRow
                      label={t("metrics.loopState")}
                      value={loopStateLabel(t, metrics.loop_summary.state)}
                    />
                    {metrics.loop_summary.stop_reason ? (
                      <StatRow
                        label={t("metrics.stopReason")}
                        value={stopReasonLabel(t, metrics.loop_summary.stop_reason)}
                      />
                    ) : null}
                    {metrics.loop_summary.stop_detail ? (
                      <StatRow
                        label={t("metrics.stopDetail")}
                        value={metrics.loop_summary.stop_detail}
                      />
                    ) : null}
                    {metrics.loop_summary.deadline_at ? (
                      <StatRow
                        label={t("metrics.deadline")}
                        value={i18n.formatDate(metrics.loop_summary.deadline_at)}
                      />
                    ) : null}
                    <StatRow
                      label={t("metrics.readyTasks")}
                      value={i18n.formatNumber(metrics.loop_summary.ready_tasks)}
                    />
                    <StatRow
                      label={t("metrics.queuedCommands")}
                      value={i18n.formatNumber(metrics.loop_summary.queued_commands)}
                    />
                    <StatRow
                      label={t("metrics.activeCommands")}
                      value={i18n.formatNumber(metrics.loop_summary.active_commands)}
                    />
                  </dl>
                </section>
              </div>
            </div>
          </div>
        ) : null}
      </div>
    </section>
  );
}

function MetricCard({ label, value }: { label: string; value: string }) {
  return (
    <div data-metric-card={label} className="rounded-md border border-subtle bg-panel px-3 py-2">
      <p className="text-xs uppercase tracking-wide text-muted">{label}</p>
      <p className="mt-0.5 text-base font-semibold text-primary">{value}</p>
    </div>
  );
}

function StatRow({ label, value }: { label: string; value: string }) {
  return (
    <>
      <dt className="text-muted">{label}</dt>
      <dd className="text-right font-medium text-primary">{value}</dd>
    </>
  );
}

function ThroughputChart({ metrics }: { metrics: ProjectMetricsView }) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const max = Math.max(1, ...metrics.throughput.map((bucket) => bucket.runs_started));
  return (
    <div
      role="img"
      aria-label={t("metrics.chartLabel")}
      data-metrics-chart="throughput"
      className="flex h-28 items-end gap-1 rounded-sm border border-subtle bg-canvas p-2"
    >
      {metrics.throughput.map((bucket) => {
        const height = Math.max(2, Math.round((bucket.runs_started / max) * 100));
        return (
          <div key={bucket.bucket_start} className="flex h-full min-w-0 flex-1 flex-col justify-end">
            <div
              data-throughput-bar={bucket.bucket_start}
              data-value={bucket.runs_started}
              title={`${i18n.formatDate(bucket.bucket_start)}: ${bucket.runs_started}`}
              style={{ height: `${height}%` }}
              className="w-full rounded-t-sm bg-brand motion-reduce:transition-none"
            />
          </div>
        );
      })}
    </div>
  );
}

function CostChart({ metrics }: { metrics: ProjectMetricsView }) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const max = Math.max(1, ...metrics.cost.by_bucket.map((bucket) => bucket.cost_micros));
  return (
    <div
      role="img"
      aria-label={t("metrics.costChartLabel")}
      data-metrics-chart="cost"
      className="mt-2 flex h-20 items-end gap-1 rounded-sm border border-subtle bg-canvas p-2"
    >
      {metrics.cost.by_bucket.map((bucket) => {
        const height = Math.max(2, Math.round((bucket.cost_micros / max) * 100));
        return (
          <div key={bucket.bucket_start} className="flex h-full min-w-0 flex-1 flex-col justify-end">
            <div
              data-cost-bar={bucket.bucket_start}
              data-value={bucket.cost_micros}
              title={`${i18n.formatDate(bucket.bucket_start)}: ${i18n.formatCost(bucket.cost_micros)}`}
              style={{ height: `${height}%` }}
              className="w-full rounded-t-sm bg-info motion-reduce:transition-none"
            />
          </div>
        );
      })}
    </div>
  );
}
