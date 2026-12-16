import * as React from "react";
import { BarChart3, ExternalLink, RefreshCw } from "lucide-react";
import { Badge, Button } from "@atrium/ui";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubApi, ProjectMetricsView } from "./types";

export interface MetricsPanelProps {
  api: HubApi;
  projectId: string;
  onOpenModule?: (
    module: "design" | "capture" | "brief" | "ops" | "hub",
    context?: { taskId?: string; projectId?: string },
  ) => void;
}

export function MetricsPanel({ api, projectId, onOpenModule }: MetricsPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [metrics, setMetrics] = React.useState<ProjectMetricsView | null>(null);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .getMetrics(projectId)
      .then((result) => {
        if (cancelled) return;
        setMetrics(result);
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setError(caught);
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, reloadKey]);

  React.useEffect(() => {
    setMetrics(null);
  }, [projectId]);

  return (
    <section
      data-hub-view="metrics"
      aria-label={t("metrics.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <BarChart3 className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("metrics.title")}</h2>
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
              {t("metrics.error")} {localizedError(i18n, error)}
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
                        <thead className="text-[10px] uppercase tracking-wide text-muted">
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
                        <thead className="text-[10px] uppercase tracking-wide text-muted">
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
                      <h4 className="text-[10px] uppercase tracking-wide text-muted">{t("metrics.byReason")}</h4>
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

                <section className="rounded-md border border-subtle bg-panel p-3" aria-label={t("metrics.loop")}>
                  <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-secondary">
                    {t("metrics.loop")}
                  </h3>
                  <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs">
                    <StatRow label={t("metrics.loopState")} value={metrics.loop_summary.state} />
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
      <p className="text-[10px] uppercase tracking-wide text-muted">{label}</p>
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
