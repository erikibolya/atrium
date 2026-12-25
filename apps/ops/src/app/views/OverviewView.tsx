import {
  Activity,
  BellRing,
  Database,
  HardDrive,
  ListTree,
  Server,
  ShieldCheck,
} from "lucide-react";
import { useOpsI18n } from "../../lib/i18n";
import { useOpsQuery } from "../../lib/use-query";
import type { OpsViewProps } from "../view-types";
import {
  ErrorOrLoading,
  KeyValue,
  MetricTile,
  OpsPanel,
  StateBadge,
  statusLabel,
} from "../components";
import { MaintenancePanel } from "./MaintenancePanel";

export function OverviewView({
  api,
  permissions,
  refreshKey,
  onAuthError,
  onNavigate,
}: OpsViewProps) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatDuration, formatBytes, formatNumber, formatPercentFromBps } =
    i18n;
  const query = useOpsQuery(
    (signal) => api.getOverview(signal),
    [api, refreshKey],
    onAuthError,
  );

  return (
    <div data-testid="ops-overview" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-2">
      <div className="flex items-center justify-between gap-2">
        <h1 className="text-sm font-semibold text-primary">{t("overview.title")}</h1>
        {query.data ? (
          <span className="text-[11px] text-muted">
            {t("overview.snapshotTime", { time: formatDateTime(query.data.as_of) })}
          </span>
        ) : null}
      </div>
      <MaintenancePanel
        api={api}
        permissions={permissions}
        refreshKey={refreshKey}
        onAuthError={onAuthError}
      />
      <ErrorOrLoading
        loading={query.loading}
        error={query.error}
        onRetry={query.reload}
        loadingLabel={t("overview.loading")}
      >
        {query.data ? (
          <div className="grid min-h-0 grid-cols-1 gap-2 lg:grid-cols-2 2xl:grid-cols-3">
            <OpsPanel
              data-testid="overview-runtime"
              title={t("overview.runtime")}
              icon={<Server aria-hidden="true" />}
            >
              <dl className="m-0">
                <KeyValue label={t("overview.service")}>{query.data.runtime.service}</KeyValue>
                <KeyValue label={t("overview.version")} mono>
                  {query.data.runtime.version}
                </KeyValue>
                <KeyValue label={t("overview.buildCommit")} mono>
                  {query.data.runtime.build_commit ?? t("common.unknown")}
                </KeyValue>
                <KeyValue label={t("overview.expectedWorkerCommit")} mono>
                  {query.data.runtime.expected_worker_commit ?? t("common.none")}
                </KeyValue>
                <KeyValue label={t("overview.migrationVersion")}>
                  {query.data.runtime.migration_version ?? t("common.unknown")}
                </KeyValue>
                <KeyValue label={t("overview.startedAt")}>
                  {formatDateTime(query.data.runtime.started_at)}
                </KeyValue>
                <KeyValue label={t("overview.uptime")}>
                  {formatDuration(query.data.runtime.uptime_ms)}
                </KeyValue>
                <KeyValue label={t("overview.supervisor")}>
                  {query.data.runtime.config.supervisor_enabled
                    ? t("overview.enabled")
                    : t("overview.disabled")}
                </KeyValue>
              </dl>
            </OpsPanel>

            <OpsPanel
              data-testid="overview-readiness"
              title={t("overview.readiness")}
              icon={<ShieldCheck aria-hidden="true" />}
            >
              <div className="mb-2 flex items-center gap-2">
                <StateBadge
                  state={query.data.readiness.status === "ready" ? "ok" : "failed"}
                  label={
                    query.data.readiness.status === "ready"
                      ? t("app.status.ready")
                      : t("app.status.notReady")
                  }
                />
              </div>
              <dl className="m-0">
                <KeyValue label={t("overview.database")}>
                  <span className="inline-flex items-center gap-1.5">
                    <Database aria-hidden="true" className="size-3 text-muted" />
                    {statusLabel(t, query.data.readiness.checks.database)}
                  </span>
                </KeyValue>
                <KeyValue label={t("overview.migrations")}>
                  {statusLabel(t, query.data.readiness.checks.migrations)}
                </KeyValue>
                <KeyValue label={t("overview.artifactStore")}>
                  {statusLabel(t, query.data.readiness.checks.artifact_store)}
                </KeyValue>
                <KeyValue label={t("overview.dbLatency")}>
                  {query.data.readiness.db_latency_ms !== undefined
                    ? formatDuration(query.data.readiness.db_latency_ms)
                    : t("common.unknown")}
                </KeyValue>
                <KeyValue label={t("overview.artifactRootWritable")}>
                  {query.data.readiness.artifact_root_writable
                    ? t("common.yes")
                    : t("common.no")}
                </KeyValue>
              </dl>
            </OpsPanel>

            <OpsPanel
              data-testid="overview-alerts"
              title={t("overview.alerts")}
              icon={<BellRing aria-hidden="true" />}
              actions={
                onNavigate ? (
                  <button
                    type="button"
                    className="text-xs text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    onClick={() => onNavigate("alerts")}
                  >
                    {t("overview.openView", { view: t("app.nav.alerts") })}
                  </button>
                ) : null
              }
            >
              <div className="mb-2 flex flex-wrap items-center gap-2">
                <StateBadge
                  state={query.data.alerts.highest}
                  label={t(`alerts.state.${query.data.alerts.highest}`)}
                />
                <span className="text-xs text-secondary">
                  {t("overview.alertSummary", {
                    normal: query.data.alerts.normal,
                    warning: query.data.alerts.warning,
                    critical: query.data.alerts.critical,
                  })}
                </span>
              </div>
              <dl className="m-0">
                <KeyValue label={t("overview.alertHighest")}>
                  {t(`alerts.state.${query.data.alerts.highest}`)}
                </KeyValue>
                <KeyValue label={t("overview.alerts")}>
                  {formatNumber(query.data.alerts.total)}
                </KeyValue>
              </dl>
            </OpsPanel>

            <OpsPanel
              data-testid="overview-workers"
              title={t("overview.workers")}
              icon={<Activity aria-hidden="true" />}
              actions={
                onNavigate ? (
                  <button
                    type="button"
                    className="text-xs text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    onClick={() => onNavigate("workers")}
                  >
                    {t("overview.openView", { view: t("app.nav.workers") })}
                  </button>
                ) : null
              }
            >
              <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                <MetricTile
                  label={t("overview.workersRegistered")}
                  value={formatNumber(query.data.workers.registered)}
                />
                <MetricTile
                  label={t("overview.workersOnline")}
                  value={formatNumber(query.data.workers.online)}
                  tone="success"
                />
                <MetricTile
                  label={t("overview.workersOffline")}
                  value={formatNumber(query.data.workers.offline)}
                  tone={query.data.workers.offline > 0 ? "warning" : "default"}
                />
                <MetricTile
                  label={t("overview.workersStaleBuild")}
                  value={formatNumber(query.data.workers.stale_build)}
                  tone={query.data.workers.stale_build > 0 ? "warning" : "default"}
                />
                <MetricTile
                  label={t("overview.workersCapacity")}
                  value={formatNumber(query.data.workers.total_capacity_slots)}
                />
                <MetricTile
                  label={t("overview.workersUsed")}
                  value={formatNumber(query.data.workers.active_leases)}
                />
              </div>
            </OpsPanel>

            <OpsPanel
              data-testid="overview-queue"
              title={t("overview.queue")}
              icon={<ListTree aria-hidden="true" />}
              actions={
                onNavigate ? (
                  <button
                    type="button"
                    className="text-xs text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    onClick={() => onNavigate("queue")}
                  >
                    {t("overview.openView", { view: t("app.nav.queue") })}
                  </button>
                ) : null
              }
            >
              <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                <MetricTile
                  label={t("overview.commandsQueued")}
                  value={formatNumber(query.data.queue.commands.queued)}
                />
                <MetricTile
                  label={t("overview.commandsActive")}
                  value={formatNumber(
                    query.data.queue.commands.claimed + query.data.queue.commands.running,
                  )}
                />
                <MetricTile
                  label={t("overview.oldestQueued")}
                  value={
                    query.data.queue.oldest_queued_age_ms !== undefined
                      ? formatDuration(query.data.queue.oldest_queued_age_ms)
                      : t("common.none")
                  }
                />
                <MetricTile
                  label={t("overview.stuckRuns")}
                  value={formatNumber(query.data.queue.stuck_runs)}
                  tone={query.data.queue.stuck_runs > 0 ? "warning" : "default"}
                />
                <MetricTile
                  label={t("overview.expiredLeases")}
                  value={formatNumber(query.data.queue.expired_leases)}
                  tone={query.data.queue.expired_leases > 0 ? "danger" : "default"}
                />
                <MetricTile
                  label={t("overview.loops")}
                  value={t("overview.loopsSummary", {
                    active: query.data.queue.loops.active,
                    paused: query.data.queue.loops.paused,
                    draining: query.data.queue.loops.draining,
                    stopped: query.data.queue.loops.stopped,
                  })}
                />
                <MetricTile
                  label={t("overview.temporaryBoosts")}
                  value={formatNumber(query.data.temporary_boosts.active_boosts)}
                  tone={query.data.temporary_boosts.active_boosts > 0 ? "warning" : "default"}
                />
                <MetricTile
                  label={t("overview.temporaryAgents")}
                  value={formatNumber(query.data.temporary_boosts.active_agents)}
                  tone={query.data.temporary_boosts.active_agents > 0 ? "warning" : "default"}
                />
              </div>
            </OpsPanel>

            <OpsPanel
              data-testid="overview-runs"
              title={t("overview.runs")}
              icon={<ListTree aria-hidden="true" />}
            >
              <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                <MetricTile
                  label={t("overview.runsActive")}
                  value={formatNumber(query.data.runs.active)}
                />
                <MetricTile
                  label={t("overview.runsStuck")}
                  value={formatNumber(query.data.runs.stuck)}
                  tone={query.data.runs.stuck > 0 ? "warning" : "default"}
                />
                <MetricTile
                  label={t("overview.runsAwaiting")}
                  value={formatNumber(query.data.runs.awaiting_review)}
                />
                <MetricTile
                  label={t("overview.runsRecentFailed")}
                  value={formatNumber(query.data.runs.recent_failed)}
                  tone={query.data.runs.recent_failed > 0 ? "danger" : "default"}
                />
                <MetricTile
                  label={t("overview.expiredLeases")}
                  value={formatNumber(query.data.runs.expired_leases)}
                  tone={query.data.runs.expired_leases > 0 ? "danger" : "default"}
                />
              </div>
            </OpsPanel>

            <OpsPanel
              data-testid="overview-storage"
              title={t("overview.storage")}
              icon={<HardDrive aria-hidden="true" />}
              actions={
                onNavigate ? (
                  <button
                    type="button"
                    className="text-xs text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    onClick={() => onNavigate("storage")}
                  >
                    {t("overview.openView", { view: t("app.nav.storage") })}
                  </button>
                ) : null
              }
            >
              <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                <MetricTile
                  label={t("overview.storageActive")}
                  value={formatNumber(query.data.storage.active_artifacts)}
                />
                <MetricTile
                  label={t("overview.storageTotal")}
                  value={formatNumber(query.data.storage.total_artifacts)}
                />
                <MetricTile
                  label={t("overview.storageBytes")}
                  value={formatBytes(query.data.storage.total_metadata_bytes)}
                />
                <MetricTile
                  label={t("overview.storageQuota")}
                  value={
                    query.data.storage.total_quota.max_bytes !== undefined &&
                    query.data.storage.total_quota.max_bytes !== null
                      ? formatBytes(query.data.storage.total_quota.max_bytes)
                      : t("storage.quotaUnlimited")
                  }
                  hint={formatPercentFromBps(
                    query.data.storage.total_quota.max_bytes
                      ? Math.round(
                          (query.data.storage.total_metadata_bytes * 10_000) /
                            query.data.storage.total_quota.max_bytes,
                        )
                      : undefined,
                  )}
                />
                <MetricTile
                  label={t("storage.writable")}
                  value={
                    query.data.storage.artifact_root_writable
                      ? t("common.yes")
                      : t("common.no")
                  }
                  tone={query.data.storage.artifact_root_writable ? "success" : "danger"}
                />
              </div>
            </OpsPanel>

          </div>
        ) : null}
      </ErrorOrLoading>
    </div>
  );
}
