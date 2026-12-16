import { BellRing } from "lucide-react";
import { useOpsI18n } from "../../lib/i18n";
import type { OpsMessageKey } from "../../lib/catalog";
import { useOpsQuery } from "../../lib/use-query";
import type { OpsAlertView } from "../../lib/types";
import type { OpsViewProps } from "../view-types";
import {
  EmptyState,
  ErrorOrLoading,
  MetricTile,
  OpsPanel,
  StateBadge,
} from "../components";

const ALERT_KIND_KEYS: Record<string, OpsMessageKey> = {
  workers_offline: "alerts.kind.workers_offline",
  workers_stale_build: "alerts.kind.workers_stale_build",
  queue_backlog: "alerts.kind.queue_backlog",
  queue_oldest_age: "alerts.kind.queue_oldest_age",
  stuck_runs: "alerts.kind.stuck_runs",
  failed_rate: "alerts.kind.failed_rate",
  database_not_ready: "alerts.kind.database_not_ready",
  artifact_root_unwritable: "alerts.kind.artifact_root_unwritable",
  artifact_quota_usage: "alerts.kind.artifact_quota_usage",
};

export function AlertsView({ api, refreshKey, onAuthError }: OpsViewProps) {
  const i18n = useOpsI18n();
  const { t, formatDateTime } = i18n;
  const query = useOpsQuery((signal) => api.getAlerts(signal), [api, refreshKey], onAuthError);

  const alertLabel = (alert: OpsAlertView): string => {
    const key = ALERT_KIND_KEYS[alert.kind];
    return key ? t(key) : alert.kind;
  };

  return (
    <div data-testid="ops-alerts" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-2">
      <h1 className="text-sm font-semibold text-primary">{t("alerts.title")}</h1>
      <ErrorOrLoading
        loading={query.loading}
        error={query.error}
        onRetry={query.reload}
        loadingLabel={t("alerts.loading")}
      >
        {query.data ? (
          <>
            <OpsPanel
              data-testid="alerts-summary"
              title={t("alerts.title")}
              icon={<BellRing aria-hidden="true" />}
            >
              <div className="mb-2 flex flex-wrap items-center gap-2">
                <StateBadge
                  state={query.data.summary.highest}
                  label={t(`alerts.state.${query.data.summary.highest}`)}
                />
                <span className="text-xs text-secondary">
                  {t("alerts.highest", {
                    state: t(`alerts.state.${query.data.summary.highest}`),
                  })}
                </span>
              </div>
              <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
                <MetricTile
                  label={t("alerts.state.normal")}
                  value={query.data.summary.normal}
                  tone="success"
                />
                <MetricTile
                  label={t("alerts.state.warning")}
                  value={query.data.summary.warning}
                  tone={query.data.summary.warning > 0 ? "warning" : "default"}
                />
                <MetricTile
                  label={t("alerts.state.critical")}
                  value={query.data.summary.critical}
                  tone={query.data.summary.critical > 0 ? "danger" : "default"}
                />
                <MetricTile label={t("alerts.total")} value={query.data.items.length} />
              </div>
            </OpsPanel>

            {query.data.items.length === 0 ? (
              <EmptyState message={t("alerts.empty")} />
            ) : (
              <OpsPanel
                data-testid="alerts-list"
                title={t("alerts.kind")}
                icon={<BellRing aria-hidden="true" />}
                bodyClassName="p-0"
              >
                <div className="overflow-auto">
                  <table data-slot="ops-table" aria-label={t("alerts.title")}>
                    <thead>
                      <tr>
                        <th>{t("alerts.kind")}</th>
                        <th>{t("alerts.state")}</th>
                        <th>{t("alerts.measured")}</th>
                        <th>{t("alerts.warningThreshold")}</th>
                        <th>{t("alerts.criticalThreshold")}</th>
                        <th>{t("alerts.since")}</th>
                        <th>{t("alerts.lastChanged")}</th>
                        <th>{t("alerts.description")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {query.data.items.map((alert) => (
                        <tr key={alert.kind} data-alert-kind={alert.kind} data-state={alert.state}>
                          <td>
                            <div className="text-xs font-medium text-primary">
                              {alertLabel(alert)}
                            </div>
                            <div className="font-mono text-[10px] text-muted">{alert.kind}</div>
                          </td>
                          <td>
                            <StateBadge
                              state={alert.state}
                              label={t(`alerts.state.${alert.state}`)}
                            />
                          </td>
                          <td className="whitespace-nowrap font-mono text-[11px]">
                            {i18n.formatMeasured(alert.measured_value, alert.unit)}
                          </td>
                          <td className="whitespace-nowrap font-mono text-[11px]">
                            {alert.warning_threshold !== undefined
                              ? i18n.formatMeasured(alert.warning_threshold, alert.unit)
                              : t("common.none")}
                          </td>
                          <td className="whitespace-nowrap font-mono text-[11px]">
                            {alert.critical_threshold !== undefined
                              ? i18n.formatMeasured(alert.critical_threshold, alert.unit)
                              : t("common.none")}
                          </td>
                          <td className="whitespace-nowrap text-[11px]">
                            {formatDateTime(alert.since)}
                          </td>
                          <td className="whitespace-nowrap text-[11px]">
                            {formatDateTime(alert.last_changed)}
                          </td>
                          <td className="max-w-80 text-[11px] text-secondary">
                            {alert.description}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </OpsPanel>
            )}
          </>
        ) : null}
      </ErrorOrLoading>
    </div>
  );
}
