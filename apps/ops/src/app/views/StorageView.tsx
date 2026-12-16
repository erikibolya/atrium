import { HardDrive, ShieldCheck } from "lucide-react";
import { useOpsI18n } from "../../lib/i18n";
import { useOpsQuery } from "../../lib/use-query";
import { OpsActionSlot } from "../../features/action-slot";
import type { OpsViewProps } from "../view-types";
import {
  EmptyState,
  ErrorOrLoading,
  KeyValue,
  MetricTile,
  OpsPanel,
  StateBadge,
} from "../components";

export function StorageView({
  api,
  permissions,
  refreshKey,
  onAuthError,
  renderAction,
}: OpsViewProps) {
  const i18n = useOpsI18n();
  const { t, formatBytes, formatDateTime, formatDuration, formatNumber, formatPercentFromBps } =
    i18n;
  const query = useOpsQuery((signal) => api.getStorage(signal), [api, refreshKey], onAuthError);

  return (
    <div data-testid="ops-storage" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-2">
      <h1 className="text-sm font-semibold text-primary">{t("storage.title")}</h1>
      <ErrorOrLoading
        loading={query.loading}
        error={query.error}
        onRetry={query.reload}
        loadingLabel={t("storage.loading")}
      >
        {query.data ? (
          <div className="grid grid-cols-1 gap-2 xl:grid-cols-2">
            <OpsPanel
              data-testid="storage-summary"
              title={t("storage.summary")}
              icon={<HardDrive aria-hidden="true" />}
            >
              <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                <MetricTile
                  label={t("storage.writable")}
                  value={
                    query.data.summary.artifact_root_writable
                      ? t("common.yes")
                      : t("common.no")
                  }
                  tone={query.data.summary.artifact_root_writable ? "success" : "danger"}
                />
                <MetricTile
                  label={t("storage.active")}
                  value={formatNumber(query.data.summary.active_artifacts)}
                />
                <MetricTile
                  label={t("storage.softDeleted")}
                  value={formatNumber(query.data.summary.soft_deleted_artifacts)}
                />
                <MetricTile
                  label={t("storage.purged")}
                  value={formatNumber(query.data.summary.purged_artifacts)}
                />
                <MetricTile
                  label={t("storage.total")}
                  value={formatNumber(query.data.summary.total_artifacts)}
                />
                <MetricTile
                  label={t("storage.bytes")}
                  value={formatBytes(query.data.summary.total_metadata_bytes)}
                />
                <MetricTile
                  label={t("storage.quota")}
                  value={
                    query.data.summary.total_quota.max_bytes !== undefined &&
                    query.data.summary.total_quota.max_bytes !== null
                      ? formatBytes(query.data.summary.total_quota.max_bytes)
                      : t("storage.quotaUnlimited")
                  }
                  hint={
                    query.data.summary.total_quota.max_count !== undefined &&
                    query.data.summary.total_quota.max_count !== null
                      ? `${t("storage.artifacts")}: ${formatNumber(
                          query.data.summary.total_quota.max_count,
                        )}`
                      : undefined
                  }
                />
              </div>
              <dl className="m-0 mt-2">
                <KeyValue label={t("storage.lastCleanup")}>
                  {query.data.last_cleanup_at
                    ? formatDateTime(query.data.last_cleanup_at)
                    : t("common.never")}
                </KeyValue>
                <KeyValue label={t("common.snapshotTime")}>
                  {formatDateTime(query.data.as_of)}
                </KeyValue>
              </dl>
            </OpsPanel>

            <OpsPanel
              data-testid="storage-retention"
              title={t("storage.retention")}
              icon={<HardDrive aria-hidden="true" />}
            >
              <dl className="m-0">
                <KeyValue label={t("storage.softDeleteGrace")}>
                  {formatDuration(query.data.retention.soft_delete_grace_seconds * 1000)}
                </KeyValue>
                <KeyValue label={t("storage.tombstoneRetention")}>
                  {formatDuration(query.data.retention.tombstone_retention_seconds * 1000)}
                </KeyValue>
                <KeyValue label={t("storage.defaultRetention")}>
                  {query.data.retention.default_retention_seconds !== undefined &&
                  query.data.retention.default_retention_seconds !== null
                    ? formatDuration(query.data.retention.default_retention_seconds * 1000)
                    : t("storage.quotaUnlimited")}
                </KeyValue>
                <KeyValue label={t("storage.orphanTempAge")}>
                  {formatDuration(query.data.retention.orphan_temp_max_age_seconds * 1000)}
                </KeyValue>
              </dl>
            </OpsPanel>

            <OpsPanel
              data-testid="storage-backup"
              title={t("storage.backup")}
              icon={<ShieldCheck aria-hidden="true" />}
              actions={
                renderAction ? (
                  <OpsActionSlot
                    target={{ kind: "backup", id: "storage-backup" }}
                    canMutate={permissions.canMutate}
                    renderAction={renderAction}
                  />
                ) : undefined
              }
            >
              <div className="mb-2 flex flex-wrap items-center gap-2">
                <StateBadge
                  state={query.data.backup_verification.healthy ? "normal" : "critical"}
                  label={
                    query.data.backup_verification.healthy
                      ? t("storage.backupHealthy")
                      : t("storage.backupUnhealthy")
                  }
                />
                <span className="text-[11px] text-muted">
                  {t("storage.verifiedAt")}:{" "}
                  {formatDateTime(query.data.backup_verification.verified_at)}
                </span>
              </div>
              <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
                <MetricTile
                  label={t("storage.referencedBlobs")}
                  value={formatNumber(query.data.backup_verification.referenced_blobs)}
                />
                <MetricTile
                  label={t("storage.verifiedBlobs")}
                  value={formatNumber(query.data.backup_verification.verified_blobs)}
                  tone="success"
                />
                <MetricTile
                  label={t("storage.missingBlobs")}
                  value={formatNumber(query.data.backup_verification.missing_blobs)}
                  tone={query.data.backup_verification.missing_blobs > 0 ? "danger" : "default"}
                />
                <MetricTile
                  label={t("storage.hashMismatches")}
                  value={formatNumber(query.data.backup_verification.hash_mismatches)}
                  tone={
                    query.data.backup_verification.hash_mismatches > 0 ? "danger" : "default"
                  }
                />
                <MetricTile
                  label={t("storage.sizeMismatches")}
                  value={formatNumber(query.data.backup_verification.size_mismatches)}
                  tone={
                    query.data.backup_verification.size_mismatches > 0 ? "danger" : "default"
                  }
                />
                <MetricTile
                  label={t("storage.unsafeBlobs")}
                  value={formatNumber(query.data.backup_verification.unsafe_blobs)}
                  tone={query.data.backup_verification.unsafe_blobs > 0 ? "danger" : "default"}
                />
                <MetricTile
                  label={t("storage.storedBlobs")}
                  value={formatNumber(query.data.backup_verification.stored_blobs)}
                />
                <MetricTile
                  label={t("storage.storedBytes")}
                  value={formatBytes(query.data.backup_verification.stored_bytes)}
                />
                <MetricTile
                  label={t("storage.orphanBlobs")}
                  value={formatNumber(query.data.backup_verification.orphan_blobs)}
                />
                <MetricTile
                  label={t("storage.orphanBytes")}
                  value={formatBytes(query.data.backup_verification.orphan_bytes)}
                />
                <MetricTile
                  label={t("storage.tempFiles")}
                  value={formatNumber(query.data.backup_verification.temp_files)}
                />
              </div>
              <p className="mb-0 mt-2 text-[11px] text-muted">{t("storage.noBackupFake")}</p>
            </OpsPanel>

            <OpsPanel
              data-testid="storage-projects"
              title={t("storage.projects")}
              icon={<HardDrive aria-hidden="true" />}
              bodyClassName="p-0"
            >
              {query.data.projects.length === 0 ? (
                <EmptyState message={t("storage.projectsEmpty")} />
              ) : (
                <div className="overflow-auto">
                  <table data-slot="ops-table" aria-label={t("storage.projects")}>
                    <thead>
                      <tr>
                        <th>{t("storage.project")}</th>
                        <th>{t("storage.artifacts")}</th>
                        <th>{t("storage.usage")}</th>
                        <th>{t("storage.quotaColumn")}</th>
                        <th>{t("storage.usagePercent")}</th>
                        <th>{t("common.status")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {query.data.projects.map((project) => (
                        <tr key={project.project_id}>
                          <td>
                            <div className="text-xs font-medium text-primary">
                              {project.project_name}
                            </div>
                            <div className="font-mono text-[10px] text-muted">
                              {project.project_id}
                            </div>
                          </td>
                          <td>{formatNumber(project.artifact_count)}</td>
                          <td>{formatBytes(project.total_bytes)}</td>
                          <td>
                            {project.quota.max_bytes !== undefined &&
                            project.quota.max_bytes !== null
                              ? formatBytes(project.quota.max_bytes)
                              : t("storage.quotaUnlimited")}
                          </td>
                          <td className="font-mono text-[11px]">
                            {formatPercentFromBps(project.bytes_usage_bps)}
                          </td>
                          <td>
                            <StateBadge
                              state={project.over_quota ? "denied" : "normal"}
                              label={
                                project.over_quota
                                  ? t("storage.overQuota")
                                  : t("storage.withinQuota")
                              }
                            />
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </OpsPanel>
          </div>
        ) : null}
      </ErrorOrLoading>
    </div>
  );
}
