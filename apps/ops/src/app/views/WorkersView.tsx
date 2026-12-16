import * as React from "react";
import { Search, Server } from "lucide-react";
import { Badge, Input, Select } from "@atrium/ui";
import { localizedError } from "../../lib/errors";
import { useOpsI18n } from "../../lib/i18n";
import { useOpsQuery } from "../../lib/use-query";
import { OpsActionSlot } from "../../features/action-slot";
import type { OpsViewProps } from "../view-types";
import {
  EmptyState,
  ErrorOrLoading,
  KeyValue,
  LoadingState,
  OpsPanel,
  StateBadge,
  statusLabel,
} from "../components";
import type { OpsWorkerDetailView, WorkerHealthStatus } from "../../lib/types";

const WORKER_STATUSES: WorkerHealthStatus[] = [
  "idle",
  "busy",
  "draining",
  "updating",
  "degraded",
  "offline",
  "revoked",
];

export function WorkersView({
  api,
  permissions,
  refreshKey,
  onAuthError,
  renderAction,
}: OpsViewProps) {
  const i18n = useOpsI18n();
  const { t, formatDuration, formatDateTime, formatNumber } = i18n;
  const [statusFilter, setStatusFilter] = React.useState<string>("all");
  const [nameFilter, setNameFilter] = React.useState("");
  const [selectedId, setSelectedId] = React.useState<string | undefined>(undefined);

  const listQuery = useOpsQuery(
    (signal) => api.getWorkers(signal),
    [api, refreshKey],
    onAuthError,
  );

  const workers = React.useMemo(() => {
    const items = listQuery.data?.workers ?? [];
    const needle = nameFilter.trim().toLowerCase();
    return items.filter((worker) => {
      if (statusFilter !== "all" && worker.status !== statusFilter) return false;
      if (!needle) return true;
      return (
        worker.name.toLowerCase().includes(needle) ||
        worker.build_commit.toLowerCase().includes(needle) ||
        worker.worker_id.toLowerCase().includes(needle)
      );
    });
  }, [listQuery.data, statusFilter, nameFilter]);

  React.useEffect(() => {
    if (selectedId && listQuery.data && !listQuery.data.workers.some((w) => w.worker_id === selectedId)) {
      setSelectedId(undefined);
    }
  }, [listQuery.data, selectedId]);

  return (
    <div data-testid="ops-workers" className="flex min-h-0 flex-1 flex-col gap-2 overflow-hidden p-2">
      <h1 className="text-sm font-semibold text-primary">{t("workers.title")}</h1>
      <ErrorOrLoading
        loading={listQuery.loading}
        error={listQuery.error}
        onRetry={listQuery.reload}
        loadingLabel={t("workers.loading")}
      >
        {listQuery.data ? (
          <div className="grid min-h-0 flex-1 grid-cols-1 gap-2 xl:grid-cols-[minmax(0,1fr)_22rem]">
            <OpsPanel
              title={t("workers.title")}
              icon={<Server aria-hidden="true" />}
              actions={
                listQuery.data.summary ? (
                  <span className="text-[11px] text-muted">
                    {t("overview.workersOnline")}: {formatNumber(listQuery.data.summary.online)} /{" "}
                    {formatNumber(listQuery.data.summary.registered)}
                  </span>
                ) : null
              }
              bodyClassName="p-0"
            >
              <div className="flex flex-wrap items-end gap-2 border-b border-subtle p-2">
                <label className="flex min-w-40 flex-col gap-1 text-[11px] text-muted">
                  {t("workers.filterStatus")}
                  <Select
                    aria-label={t("workers.filterStatus")}
                    value={statusFilter}
                    onChange={(event) => setStatusFilter(event.target.value)}
                  >
                    <option value="all">{t("common.all")}</option>
                    {WORKER_STATUSES.map((status) => (
                      <option key={status} value={status}>
                        {statusLabel(t, status)}
                      </option>
                    ))}
                  </Select>
                </label>
                <label className="flex min-w-48 flex-1 flex-col gap-1 text-[11px] text-muted">
                  {t("workers.filterName")}
                  <span className="relative">
                    <Search
                      aria-hidden="true"
                      className="pointer-events-none absolute left-2 top-1/2 size-3 -translate-y-1/2 text-muted"
                    />
                    <Input
                      aria-label={t("workers.filterName")}
                      className="pl-7"
                      placeholder={t("workers.filterPlaceholder")}
                      value={nameFilter}
                      onChange={(event) => setNameFilter(event.target.value)}
                    />
                  </span>
                </label>
              </div>
              {workers.length === 0 ? (
                <EmptyState
                  message={
                    listQuery.data.workers.length === 0
                      ? t("workers.empty")
                      : t("common.noResults")
                  }
                />
              ) : (
                <div className="overflow-auto">
                  <table data-slot="ops-table" aria-label={t("workers.title")}>
                    <thead>
                      <tr>
                        <th>{t("workers.name")}</th>
                        <th>{t("workers.status")}</th>
                        <th>{t("workers.heartbeat")}</th>
                        <th>{t("workers.version")}</th>
                        <th>{t("workers.commit")}</th>
                        <th>{t("workers.opencode")}</th>
                        <th>{t("workers.platform")}</th>
                        <th>{t("workers.capacity")}</th>
                        <th>{t("workers.staleBuild")}</th>
                        {renderAction ? <th>{t("common.actions")}</th> : null}
                      </tr>
                    </thead>
                    <tbody>
                      {workers.map((worker) => {
                        const selected = worker.worker_id === selectedId;
                        return (
                          <tr key={worker.worker_id} data-selected={selected ? "true" : "false"}>
                            <td>
                              <button
                                type="button"
                                aria-label={`${t("workers.select")}: ${worker.name}`}
                                aria-pressed={selected}
                                onClick={() => setSelectedId(worker.worker_id)}
                                className="text-left text-xs font-medium text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                              >
                                {worker.name}
                              </button>
                              <div className="font-mono text-[10px] text-muted">{worker.worker_id}</div>
                            </td>
                            <td>
                              <StateBadge
                                state={worker.status}
                                label={statusLabel(t, worker.status)}
                              />
                            </td>
                            <td className="whitespace-nowrap">
                              {formatDuration(worker.last_heartbeat_age_ms)}
                            </td>
                            <td className="font-mono text-[11px]">{worker.version}</td>
                            <td className="font-mono text-[11px]">{worker.build_commit}</td>
                            <td className="font-mono text-[11px]">
                              {worker.opencode_version ?? t("common.unknown")}
                            </td>
                            <td className="whitespace-nowrap">
                              {worker.platform}
                              {worker.arch ? ` / ${worker.arch}` : ""}
                            </td>
                            <td className="whitespace-nowrap font-mono text-[11px]">
                              {formatNumber(worker.used_slots)} / {formatNumber(worker.capacity_slots)}
                            </td>
                            <td>
                              <StateBadge
                                state={worker.stale_build ? "warning" : "normal"}
                                label={worker.stale_build ? t("common.yes") : t("common.no")}
                              />
                            </td>
                            {renderAction ? (
                              <td>
                                <OpsActionSlot
                                  target={{
                                    kind: "worker",
                                    id: worker.worker_id,
                                    name: worker.name,
                                    status: worker.status,
                                  }}
                                  canMutate={permissions.canMutate}
                                  renderAction={renderAction}
                                />
                              </td>
                            ) : null}
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </OpsPanel>

            <OpsPanel title={t("workers.detailTitle")} icon={<Server aria-hidden="true" />}>
              {!selectedId ? (
                <EmptyState message={t("workers.detailEmpty")} />
              ) : (
                <WorkerDetail
                  api={api}
                  workerId={selectedId}
                  canMutate={permissions.canMutate}
                  refreshKey={refreshKey}
                  onAuthError={onAuthError}
                  renderAction={renderAction}
                />
              )}
            </OpsPanel>
          </div>
        ) : null}
      </ErrorOrLoading>
    </div>
  );
}

function WorkerDetail({
  api,
  workerId,
  canMutate,
  refreshKey,
  onAuthError,
  renderAction,
}: {
  api: OpsViewProps["api"];
  workerId: string;
  canMutate: boolean;
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  renderAction?: OpsViewProps["renderAction"];
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatDuration, formatNumber } = i18n;
  const detailQuery = useOpsQuery(
    (signal) => api.getWorkerDetail(workerId, signal),
    [api, workerId, refreshKey],
    onAuthError,
  );
  if (detailQuery.loading) return <LoadingState label={t("workers.detailLoading")} />;
  if (detailQuery.error) {
    return (
      <div role="alert" className="p-2 text-xs text-danger">
        {localizedError(i18n, detailQuery.error)}
      </div>
    );
  }
  if (!detailQuery.data) return <EmptyState message={t("workers.detailEmpty")} />;
  const detail: OpsWorkerDetailView = detailQuery.data;
  return (
    <div data-testid="worker-detail" className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-xs font-semibold text-primary">{detail.name}</div>
          <div className="font-mono text-[10px] text-muted">{detail.worker_id}</div>
        </div>
        <OpsActionSlot
          target={{
            kind: "worker",
            id: detail.worker_id,
            name: detail.name,
            status: detail.status,
          }}
          canMutate={canMutate}
          renderAction={renderAction}
        />
      </div>
      <dl className="m-0">
        <KeyValue label={t("workers.status")}>
          <StateBadge state={detail.status} label={statusLabel(t, detail.status)} />
        </KeyValue>
        <KeyValue label={t("workers.lastHeartbeatAt")}>
          {detail.last_heartbeat_at ? formatDateTime(detail.last_heartbeat_at) : t("common.never")}
        </KeyValue>
        <KeyValue label={t("workers.heartbeat")}>
          {formatDuration(detail.last_heartbeat_age_ms)}
        </KeyValue>
        <KeyValue label={t("workers.expectedCommit")} mono>
          {detail.expected_commit ?? t("common.none")}
        </KeyValue>
        <KeyValue label={t("workers.commit")} mono>
          {detail.build_commit}
        </KeyValue>
        <KeyValue label={t("workers.version")} mono>
          {detail.version}
        </KeyValue>
        <KeyValue label={t("workers.protocol")} mono>
          {formatNumber(detail.protocol_version)}
        </KeyValue>
        <KeyValue label={t("workers.desiredState")}>{detail.desired_state}</KeyValue>
        <KeyValue label={t("workers.registered")}>
          {formatDateTime(detail.registered_at)}
        </KeyValue>
        <KeyValue label={t("workers.capacity")}>
          {formatNumber(detail.used_slots)} / {formatNumber(detail.capacity_slots)}
        </KeyValue>
        <KeyValue label={t("workers.activeLeases")}>
          {formatNumber(detail.active_leases)}
        </KeyValue>
        <KeyValue label={t("workers.staleBuild")}>
          <StateBadge
            state={detail.stale_build ? "warning" : "normal"}
            label={detail.stale_build ? t("common.yes") : t("common.no")}
          />
        </KeyValue>
        <KeyValue label={t("workers.usedSlots")}>{formatNumber(detail.used_slots)}</KeyValue>
      </dl>

      <section aria-label={t("workers.capabilities")} className="rounded-sm border border-subtle p-2">
        <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
          {t("workers.capabilities")}
        </h2>
        <dl className="m-0">
          <KeyValue label={t("workers.commandKinds")}>
            <span className="flex flex-wrap gap-1">
              {(detail.capabilities?.command_kinds ?? []).length > 0
                ? (detail.capabilities?.command_kinds ?? []).map((kind) => (
                    <Badge key={kind} variant="neutral">
                      {kind}
                    </Badge>
                  ))
                : t("common.none")}
            </span>
          </KeyValue>
          <KeyValue label={t("workers.sandboxes")}>
            <span className="flex flex-wrap gap-1">
              {(detail.capabilities?.sandboxes ?? []).length > 0
                ? (detail.capabilities?.sandboxes ?? []).map((sandbox) => (
                    <Badge key={sandbox} variant="neutral">
                      {sandbox}
                    </Badge>
                  ))
                : t("common.none")}
            </span>
          </KeyValue>
          <KeyValue label={t("workers.opencode")} mono>
            {detail.capabilities?.opencode?.version ?? detail.opencode_version ?? t("common.unknown")}
          </KeyValue>
          <KeyValue label={t("workers.renderers")}>
            {(detail.capabilities?.renderers ?? []).length > 0
              ? (detail.capabilities?.renderers ?? [])
                  .map((renderer) => `${renderer.name ?? "renderer"} ${renderer.adapter_version ?? ""}`.trim())
                  .join(", ")
              : t("common.none")}
          </KeyValue>
          <KeyValue label={t("workers.capacityLabels")}>
            {(detail.capacity_labels ?? []).length > 0
              ? (detail.capacity_labels ?? []).join(", ")
              : t("common.none")}
          </KeyValue>
          <KeyValue label={t("workers.toolchains")}>
            {(detail.toolchains ?? []).length > 0 ? (
              <ul className="m-0 list-none space-y-0.5 p-0 font-mono text-[11px]">
                {(detail.toolchains ?? []).map((toolchain) => (
                  <li key={`${toolchain.name}-${toolchain.version}`}>
                    {toolchain.name} {toolchain.version}
                  </li>
                ))}
              </ul>
            ) : (
              t("common.none")
            )}
          </KeyValue>
        </dl>
      </section>

      <section aria-label={t("workers.projectAllowlist")} className="rounded-sm border border-subtle p-2">
        <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
          {t("workers.projectAllowlist")}
        </h2>
        {detail.project_allowlist.length === 0 ? (
          <p className="m-0 text-xs text-muted">{t("access.tokens.noProjects")}</p>
        ) : (
          <ul className="m-0 list-none space-y-1 p-0 text-xs">
            {detail.project_allowlist.map((project) => (
              <li key={project.project_id} className="flex items-center justify-between gap-2">
                <span className="min-w-0 truncate">{project.name}</span>
                <StateBadge
                  state={project.status === "active" ? "active" : "paused"}
                  label={statusLabel(t, project.status)}
                />
              </li>
            ))}
          </ul>
        )}
      </section>

      <section aria-label={t("workers.buildStatus")} className="rounded-sm border border-subtle p-2">
        <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
          {t("workers.buildStatus")}
        </h2>
        {detail.build_status ? (
          <dl className="m-0">
            <KeyValue label={t("workers.buildStatus")}>
              <StateBadge
                state={detail.build_status.degraded ? "warning" : "normal"}
                label={detail.build_status.build_status}
              />
            </KeyValue>
            <KeyValue label={t("workers.staleRenderer")}>
              {detail.build_status.stale_renderer ? t("common.yes") : t("common.no")}
            </KeyValue>
            <KeyValue label={t("workers.designRenderAllowed")}>
              {detail.build_status.design_render_allowed ? t("common.yes") : t("common.no")}
            </KeyValue>
            <KeyValue label={t("alerts.evaluatedAt")}>
              {formatDateTime(detail.build_status.evaluated_at)}
            </KeyValue>
            <KeyValue label={t("workers.reasons")}>
              {(detail.build_status.reasons ?? []).length > 0
                ? JSON.stringify(detail.build_status.reasons)
                : t("common.none")}
            </KeyValue>
          </dl>
        ) : (
          <p className="m-0 text-xs text-muted">{t("workers.buildStatusUnavailable")}</p>
        )}
      </section>
    </div>
  );
}
