import * as React from "react";
import { BarChart3 } from "lucide-react";
import { Select } from "@atrium/ui";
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

type Usage = OpsMetricsView["cost"] | CostBucketView;

function coverage(row: Usage, series: "cost" | "token") {
  if (!row.entries) return "metrics.noEntries";
  if (!row[`known_${series}_entries`]) return "common.unknown";
  return row[`unknown_${series}_entries`] ? "metrics.partial" : null;
}

function MetricsContent({ data }: { data: OpsMetricsView }) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatNumber, formatDuration, formatCost } = i18n;

  const throughput = data.throughput;
  const costBuckets = data.cost.by_bucket;
  const costStatus = coverage(data.cost, "cost");
  const tokenStatus = coverage(data.cost, "token");
  const preciseCost = (micros: number) =>
    `${formatNumber(micros / 1_000_000, 6)} ${t("format.costUnit")}`;
  const cell = (status: ReturnType<typeof coverage>, value: string) =>
    status === "metrics.partial" ? `${t(status)}: ${value}` : status ? t(status) : value;
  const total = (status: ReturnType<typeof coverage>, value: string) => ({
    value: status && status !== "metrics.partial" ? t(status) : value,
    hint: status === "metrics.partial" ? t(status) : undefined,
  });
  const bucketKind = data.window.bucket === "day" ? t("metrics.bucket.day") : t("metrics.bucket.hour");

  return (
    <div className="flex min-w-0 flex-col gap-2 [&_.truncate]:whitespace-normal [&_.truncate]:[overflow-wrap:anywhere]">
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
          {...total(costStatus, data.cost.cost_micros < 100
            ? preciseCost(data.cost.cost_micros) : formatCost(data.cost.cost_micros))}
        />
        <MetricTile
          label={t("metrics.tokensIn")}
          {...total(tokenStatus, formatNumber(data.cost.tokens_in))}
        />
        <MetricTile
          label={t("metrics.tokensOut")}
          {...total(tokenStatus, formatNumber(data.cost.tokens_out))}
        />
        <MetricTile
          label={t("metrics.tokensTotal")}
          {...total(tokenStatus, formatNumber(data.cost.total_tokens))}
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
              <div className="overflow-auto" role="region" aria-label={t("metrics.throughputTable")} tabIndex={0}>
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
              <UsageChart buckets={costBuckets} formatCost={preciseCost} />
              <div className="overflow-auto" role="region" aria-label={t("metrics.costTable")} tabIndex={0}>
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
                        <td>{cell(coverage(bucket, "cost"), preciseCost(bucket.cost_micros))}</td>
                        <td>{cell(coverage(bucket, "token"), formatNumber(bucket.tokens_in))}</td>
                        <td>{cell(coverage(bucket, "token"), formatNumber(bucket.tokens_out))}</td>
                        <td>{cell(coverage(bucket, "token"), formatNumber(bucket.total_tokens))}</td>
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
  const groupWidth = (width - 20) / buckets.length;
  const stride = groupWidth / 3;
  const barWidth = stride - Math.min(1, stride / 3);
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
                x={x + stride}
                y={height - 14 - finishedHeight}
                width={barWidth}
                height={Math.max(1, finishedHeight)}
                className="ops-chart-success"
              />
              <rect
                x={x + stride * 2}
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

function UsageChart({ buckets, formatCost }: {
  buckets: CostBucketView[];
  formatCost: (micros: number) => string;
}) {
  const { t, formatNumber, formatDateTime } = useOpsI18n();
  const caption = React.useId();
  const step = 400 / buckets.length;
  const series = (kind: "cost" | "token") => {
    const cost = kind === "cost";
    const label = t(cost ? "metrics.costTotal" : "metrics.tokensTotal");
    const format = cost ? formatCost : formatNumber;
    const points = buckets.map(bucket => {
      const status = coverage(bucket, kind);
      const value = status && status !== "metrics.partial" ? null
        : cost ? bucket.cost_micros : bucket.total_tokens;
      return { time: bucket.bucket_start, status, value } as const;
    });
    const max = Math.max(0, ...points.map(point => point.value ?? 0));
    const scale = points.some(p => p.value !== null)
      ? `${max ? "0 – " : ""}${format(max)}`
      : t(points.some(p => p.status === "common.unknown") ? "common.unknown" : "metrics.noEntries");
    return (
      <>
        <div id={`${caption}-${kind}`}>{label}: {scale}</div>
        <svg data-testid={`${kind}-chart`} viewBox="0 0 420 90" className="h-24 w-full" preserveAspectRatio="none">
          <line x1="10" y1="76" x2="410" y2="76" className="ops-chart-axis" />
          {points.map(({ time, status, value }, i) => {
            const x = 10 + (i + 0.5) * step;
            const height = max && value ? 72 * value / max : 0;
            return (
              <g key={time} transform={`translate(${x} 76)`}>
                <title>{formatDateTime(time)} · {label}: {status ? t(status) : ""} {value === null ? "" : format(value)}</title>
                {height > 0 && (
                  <rect x={-step * 0.4} y={-height} width={step * 0.8} height={height}
                    className={cost ? "ops-chart-brand" : "ops-chart-info"} />
                )}
                <g stroke="currentColor" fill="none" strokeWidth="1.5">
                  {status === "common.unknown" && <path d="M-3 4l6 6m0-6l-6 6" />}
                  {status === "metrics.partial" && <path d="M0 3L3 10H-3Z" />}
                  {value === 0 && !status && <circle cy="7" r="3" />}
                </g>
              </g>
            );
          })}
        </svg>
      </>
    );
  };
  return (
    <figure className="m-0 text-[11px] text-secondary">
      <div role="img" aria-label={t("metrics.costChart")}
        aria-describedby={`${caption}-cost ${caption}-token ${caption}`}>
        {series("cost")}
        {series("token")}
      </div>
      <figcaption id={caption}>
        <div className="flex flex-wrap justify-between gap-1">
          <span>{formatDateTime(buckets[0]?.bucket_start)}</span>
          <span>– {formatDateTime(buckets.at(-1)?.bucket_end)}</span>
        </div>
        {t("metrics.seriesKey")}
      </figcaption>
    </figure>
  );
}
