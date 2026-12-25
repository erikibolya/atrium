import * as React from "react";
import { BarChart3 } from "lucide-react";
import { Button, Select } from "@atrium/ui";
import { useOpsI18n } from "../../lib/i18n";
import { useOpsQuery } from "../../lib/use-query";
import type {
  CostBucketView,
  OpsMetricsQuery,
  OpsMetricsView,
  ThroughputBucketView,
} from "../../lib/types";
import type { OpsViewProps } from "../view-types";
import {
  EmptyState,
  ErrorOrLoading,
  MetricTile,
  OpsPanel,
} from "../components";

type RangePreset = "24h" | "48h" | "7d";

export function rangeQuery(range: RangePreset, now = new Date()): OpsMetricsQuery {
  const bucket = range === "7d" ? "day" : "hour";
  const hours = range === "24h" ? 24 : range === "48h" ? 48 : 24 * 7;
  return {
    from: new Date(now.getTime() - hours * 3_600_000).toISOString(),
    to: now.toISOString(),
    bucket,
  };
}

export function MetricsView({ api, refreshKey, onAuthError }: OpsViewProps) {
  const { t } = useOpsI18n();
  const [range, setRange] = React.useState<RangePreset>("24h");
  const query = useOpsQuery(
    (signal) => api.getMetrics(rangeQuery(range), signal),
    [api, range, refreshKey],
    onAuthError,
  );

  return (
    <div data-testid="ops-metrics" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="text-sm font-semibold text-primary">{t("metrics.title")}</h1>
        <div className="flex items-center gap-2">
          <label className="flex items-center gap-1 text-[11px] text-muted">
            {t("metrics.range")}
            <Select
              aria-label={t("metrics.range")}
              value={range}
              onChange={(event) => setRange(event.target.value as RangePreset)}
              className="w-36"
            >
              <option value="24h">{t("metrics.range24h")}</option>
              <option value="48h">{t("metrics.range48h")}</option>
              <option value="7d">{t("metrics.range7d")}</option>
            </Select>
          </label>
        </div>
      </div>
      <ErrorOrLoading
        loading={query.loading}
        error={query.error}
        onRetry={query.reload}
        loadingLabel={t("metrics.loading")}
      >
        {query.data ? (
          <MetricsContent data={query.data} />
        ) : null}
      </ErrorOrLoading>
    </div>
  );
}

function MetricsContent({ data }: { data: OpsMetricsView }) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatNumber, formatDuration, formatCost } = i18n;

  const throughput = data.throughput;
  const costBuckets = data.cost.by_bucket;
  const bucketKind = data.window.bucket === "day" ? t("metrics.bucket.day") : t("metrics.bucket.hour");

  return (
    <div className="flex flex-col gap-2">
      <div className="text-[11px] text-muted">
        {t("metrics.window", {
          from: formatDateTime(data.window.from),
          to: formatDateTime(data.window.to),
          bucket: bucketKind,
        })}
      </div>

      <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4 xl:grid-cols-6">
        <MetricTile
          label={t("metrics.runsTotal")}
          value={formatNumber(data.runs.total_runs)}
        />
        <MetricTile
          label={t("metrics.runsActive")}
          value={formatNumber(data.runs.active_runs)}
        />
        <MetricTile
          label={t("metrics.runsCompleted")}
          value={formatNumber(data.runs.completed_runs)}
        />
        <MetricTile
          label={t("metrics.retries")}
          value={formatNumber(data.runs.retry_runs)}
        />
        <MetricTile
          label={t("metrics.avgDuration")}
          value={formatDuration(data.runs.durations.average_ms)}
        />
        <MetricTile
          label={t("metrics.maxDuration")}
          value={formatDuration(data.runs.durations.max_ms)}
        />
        <MetricTile
          label={t("metrics.verifyPassed")}
          value={formatNumber(data.runs.verify.passed)}
          tone="success"
        />
        <MetricTile
          label={t("metrics.verifyFailed")}
          value={formatNumber(data.runs.verify.failed)}
          tone={data.runs.verify.failed > 0 ? "danger" : "default"}
        />
        <MetricTile
          label={t("metrics.verifyNotRun")}
          value={formatNumber(data.runs.verify.not_run)}
        />
        <MetricTile
          label={t("metrics.costTotal")}
          value={formatCost(data.cost.cost_micros)}
        />
        <MetricTile
          label={t("metrics.tokensIn")}
          value={formatNumber(data.cost.tokens_in)}
        />
        <MetricTile
          label={t("metrics.tokensOut")}
          value={formatNumber(data.cost.tokens_out)}
        />
        <MetricTile
          label={t("metrics.tokensTotal")}
          value={formatNumber(data.cost.total_tokens)}
        />
        <MetricTile
          label={t("metrics.unknownCost")}
          value={formatNumber(data.cost.unknown_cost_entries)}
          tone={data.cost.unknown_cost_entries > 0 ? "warning" : "default"}
        />
        <MetricTile
          label={t("metrics.unknownTokens")}
          value={formatNumber(data.cost.unknown_token_entries)}
          tone={data.cost.unknown_token_entries > 0 ? "warning" : "default"}
        />
        <MetricTile
          label={t("metrics.timedRuns")}
          value={formatNumber(data.runs.durations.timed_runs)}
        />
      </div>

      <div className="grid grid-cols-1 gap-2 xl:grid-cols-2">
        <OpsPanel
          data-testid="metrics-throughput-panel"
          title={t("metrics.throughputChart")}
          icon={<BarChart3 aria-hidden="true" />}
        >
          {throughput.length === 0 ? (
            <EmptyState message={t("metrics.noData")} />
          ) : (
            <div className="flex flex-col gap-2">
              <ThroughputChart buckets={throughput} />
              <div className="overflow-auto">
                <table
                  data-slot="ops-table"
                  data-testid="metrics-throughput-table"
                  aria-label={t("metrics.throughputTable")}
                >
                  <caption className="sr-only">{t("metrics.throughputTable")}</caption>
                  <thead>
                    <tr>
                      <th>{t("metrics.bucket")}</th>
                      <th>{t("metrics.started")}</th>
                      <th>{t("metrics.finished")}</th>
                      <th>{t("metrics.succeeded")}</th>
                      <th>{t("metrics.failed")}</th>
                      <th>{t("metrics.cancelled")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {throughput.map((bucket) => (
                      <tr key={bucket.bucket_start}>
                        <td className="whitespace-nowrap font-mono text-[10px]">
                          {formatDateTime(bucket.bucket_start)}
                        </td>
                        <td>{formatNumber(bucket.runs_started)}</td>
                        <td>{formatNumber(bucket.runs_finished)}</td>
                        <td>{formatNumber(bucket.runs_succeeded)}</td>
                        <td>{formatNumber(bucket.runs_failed)}</td>
                        <td>{formatNumber(bucket.runs_cancelled)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </OpsPanel>

        <OpsPanel
          data-testid="metrics-cost-panel"
          title={t("metrics.costChart")}
          icon={<BarChart3 aria-hidden="true" />}
        >
          {costBuckets.length === 0 ? (
            <EmptyState message={t("metrics.noData")} />
          ) : (
            <div className="flex flex-col gap-2">
              <TokenChart buckets={costBuckets} />
              <div className="overflow-auto">
                <table
                  data-slot="ops-table"
                  data-testid="metrics-cost-table"
                  aria-label={t("metrics.costTable")}
                >
                  <caption className="sr-only">{t("metrics.costTable")}</caption>
                  <thead>
                    <tr>
                      <th>{t("metrics.bucket")}</th>
                      <th>{t("metrics.entries")}</th>
                      <th>{t("metrics.costTotal")}</th>
                      <th>{t("metrics.tokensIn")}</th>
                      <th>{t("metrics.tokensOut")}</th>
                      <th>{t("metrics.tokensTotal")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {costBuckets.map((bucket) => (
                      <tr key={bucket.bucket_start}>
                        <td className="whitespace-nowrap font-mono text-[10px]">
                          {formatDateTime(bucket.bucket_start)}
                        </td>
                        <td>{formatNumber(bucket.entries)}</td>
                        <td>{formatCost(bucket.cost_micros)}</td>
                        <td>{formatNumber(bucket.tokens_in)}</td>
                        <td>{formatNumber(bucket.tokens_out)}</td>
                        <td>{formatNumber(bucket.total_tokens)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </OpsPanel>

        <OpsPanel
          data-testid="metrics-failures-panel"
          title={t("metrics.failures")}
          icon={<BarChart3 aria-hidden="true" />}
        >
          <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
            <MetricTile
              label={t("metrics.infrastructure")}
              value={formatNumber(data.failures.infrastructure)}
            />
            <MetricTile
              label={t("metrics.taskAttributable")}
              value={formatNumber(data.failures.task_attributable)}
            />
            <MetricTile
              label={t("metrics.reviewRejection")}
              value={formatNumber(data.failures.review_rejection)}
            />
            <MetricTile
              label={t("metrics.configuration")}
              value={formatNumber(data.failures.configuration)}
            />
            <MetricTile
              label={t("runs.recentFailed")}
              value={formatNumber(data.failures.classified_failures)}
            />
            <MetricTile
              label={t("metrics.verifyFailed")}
              value={formatNumber(data.failures.non_infrastructure)}
            />
          </div>
          <div className="mt-2">
            <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
              {t("metrics.byReason")}
            </h2>
            {data.failures.by_reason.length === 0 ? (
              <EmptyState message={t("common.empty")} />
            ) : (
              <table data-slot="ops-table" aria-label={t("metrics.byReason")}>
                <thead>
                  <tr>
                    <th>{t("runs.failureReason")}</th>
                    <th>{t("metrics.failed")}</th>
                  </tr>
                </thead>
                <tbody>
                  {data.failures.by_reason.map((item) => (
                    <tr key={item.reason}>
                      <td className="font-mono text-[11px]">{item.reason}</td>
                      <td>{formatNumber(item.count)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </OpsPanel>

        <OpsPanel
          data-testid="metrics-tasks-panel"
          title={t("queue.tasks")}
          icon={<BarChart3 aria-hidden="true" />}
        >
          <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
            <MetricTile label={t("queue.tasks")} value={formatNumber(data.tasks.total)} />
            <MetricTile label={t("queue.ready")} value={formatNumber(data.tasks.ready)} />
            <MetricTile label={t("queue.running")} value={formatNumber(data.tasks.running)} />
            <MetricTile label={t("queue.review")} value={formatNumber(data.tasks.review)} />
            <MetricTile label={t("queue.done")} value={formatNumber(data.tasks.done)} />
            <MetricTile label={t("queue.blocked")} value={formatNumber(data.tasks.blocked)} />
            <MetricTile label={t("queue.backlog")} value={formatNumber(data.tasks.backlog)} />
            <MetricTile
              label={t("queue.cancelled")}
              value={formatNumber(data.tasks.cancelled)}
            />
          </div>
          <div className="mt-2 grid grid-cols-2 gap-1.5">
            <MetricTile
              label={t("queue.queuedCommands")}
              value={formatNumber(data.queue.commands.queued)}
            />
            <MetricTile
              label={t("queue.expiredLeases")}
              value={formatNumber(data.queue.expired_leases)}
              tone={data.queue.expired_leases > 0 ? "danger" : "default"}
            />
          </div>
          <div className="mt-2 text-[11px] text-muted">
            {t("overview.workersStaleBuild")}: {formatNumber(data.workers.stale_build)} ·{" "}
            {t("overview.workersOffline")}: {formatNumber(data.workers.offline)}
          </div>
        </OpsPanel>
      </div>
    </div>
  );
}

function ThroughputChart({ buckets }: { buckets: ThroughputBucketView[] }) {
  const i18n = useOpsI18n();
  const { t, formatNumber } = i18n;
  const width = 420;
  const height = 120;
  const max = Math.max(
    1,
    ...buckets.map((bucket) => Math.max(bucket.runs_started, bucket.runs_finished, bucket.runs_failed)),
  );
  const barWidth = Math.max(2, Math.floor((width - 20) / Math.max(1, buckets.length) / 3) - 1);
  const groupWidth = Math.max(3, barWidth * 3 + 2);
  const ticks = [buckets[0], buckets[Math.floor(buckets.length / 2)], buckets[buckets.length - 1]];
  return (
    <figure className="m-0">
      <svg
        role="img"
        aria-label={t("metrics.throughputChart")}
        data-testid="throughput-chart"
        viewBox={`0 0 ${width} ${height}`}
        className="h-32 w-full overflow-visible"
        preserveAspectRatio="none"
      >
        <title>{t("metrics.throughputChart")}</title>
        <line
          x1="10"
          y1={height - 14}
          x2={width - 10}
          y2={height - 14}
          className="ops-chart-axis"
          strokeWidth="1"
        />
        {buckets.map((bucket, index) => {
          const x = 10 + index * groupWidth;
          const startedHeight = (bucket.runs_started / max) * (height - 26);
          const finishedHeight = (bucket.runs_finished / max) * (height - 26);
          const failedHeight = (bucket.runs_failed / max) * (height - 26);
          return (
            <g key={bucket.bucket_start}>
              <rect
                x={x}
                y={height - 14 - startedHeight}
                width={barWidth}
                height={Math.max(1, startedHeight)}
                className="ops-chart-brand"
              />
              <rect
                x={x + barWidth + 1}
                y={height - 14 - finishedHeight}
                width={barWidth}
                height={Math.max(1, finishedHeight)}
                className="ops-chart-success"
              />
              <rect
                x={x + (barWidth + 1) * 2}
                y={height - 14 - failedHeight}
                width={barWidth}
                height={Math.max(1, failedHeight)}
                className="ops-chart-danger"
              />
            </g>
          );
        })}
      </svg>
      <figcaption className="flex flex-wrap items-center justify-between gap-2 text-[10px] text-muted">
        <span data-testid="throughput-legend">
          {t("metrics.legend")}: {t("metrics.started")} · {t("metrics.finished")} ·{" "}
          {t("metrics.failed")} (max {formatNumber(max)})
        </span>
        <span>
          {ticks[0]?.bucket_start.slice(11, 16)}
          {ticks[1] ? ` – ${ticks[1].bucket_start.slice(11, 16)}` : ""}
          {ticks[2] ? ` – ${ticks[2].bucket_start.slice(11, 16)}` : ""}
        </span>
      </figcaption>
    </figure>
  );
}

function TokenChart({ buckets }: { buckets: CostBucketView[] }) {
  const { t, formatNumber } = useOpsI18n();
  const width = 420;
  const height = 120;
  const max = Math.max(1, ...buckets.map((bucket) => bucket.total_tokens));
  const barWidth = Math.max(2, Math.floor((width - 20) / Math.max(1, buckets.length)) - 2);
  return (
    <figure className="m-0">
      <svg
        role="img"
        aria-label={t("metrics.costChart")}
        data-testid="cost-chart"
        viewBox={`0 0 ${width} ${height}`}
        className="h-32 w-full overflow-visible"
        preserveAspectRatio="none"
      >
        <title>{t("metrics.costChart")}</title>
        <line
          x1="10"
          y1={height - 14}
          x2={width - 10}
          y2={height - 14}
          className="ops-chart-axis"
          strokeWidth="1"
        />
        {buckets.map((bucket, index) => {
          const x = 10 + index * (barWidth + 2);
          const barHeight = (bucket.total_tokens / max) * (height - 26);
          return (
            <rect
              key={bucket.bucket_start}
              x={x}
              y={height - 14 - barHeight}
              width={barWidth}
              height={Math.max(1, barHeight)}
              className="ops-chart-info"
            />
          );
        })}
      </svg>
      <figcaption className="text-[10px] text-muted">
        {t("metrics.legend")}: {t("metrics.tokensTotal")} (max {formatNumber(max)})
      </figcaption>
    </figure>
  );
}
