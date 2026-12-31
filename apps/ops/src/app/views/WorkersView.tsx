import * as React from "react";
import { FolderPlus, RefreshCw, Search, Server } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
} from "@atrium/ui";
import { generateIdempotencyKey } from "../../lib/api";
import { localizedError } from "../../lib/errors";
import { useOpsI18n } from "../../lib/i18n";
import { useOpsQuery } from "../../lib/use-query";
import { OpsActionSlot } from "../../features/action-slot";
import { formatActionError } from "../../features/actions/errors";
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
import type {
  OpsActionCall,
  OpsActionReasonCode,
  OpsLoopItemView,
  OpsWorkerDetailView,
  OpsWorkerProjectAllowResponse,
  StaleBuildSnapshot,
  UpdateJobView,
  WorkerHealthStatus,
} from "../../lib/types";
import {
  OPS_ACTION_REASON_CODES,
  OPS_ACTION_REASON_LABEL_KEYS,
} from "../../features/actions/reason-codes";
import {
  ScheduleUpdateDialog,
  UpdateJobDetailDialog,
  WorkerUpdatesPanel,
} from "./WorkerUpdates";

const WORKER_STATUSES: WorkerHealthStatus[] = [
  "idle",
  "busy",
  "draining",
  "updating",
  "degraded",
  "offline",
  "revoked",
];

function parseOverrideInput(raw: string, max: number): number | null {
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const parsed = Number(trimmed);
  if (!Number.isSafeInteger(parsed) || parsed < 1 || parsed > max) return null;
  return parsed;
}

function useCapacityDrafts(api: OpsViewProps["api"], accountId?: string, workerId?: string) {
  const [capacity, setCapacity] = React.useState<string>();
  const [build, setBuild] = React.useState<string>();
  const [busy, setBusy] = React.useState(false);
  const pending = React.useRef<symbol | undefined>(undefined);

  React.useLayoutEffect(() => {
    setCapacity(undefined);
    setBuild(undefined);
    setBusy(false);
    return () => { pending.current = undefined; };
  }, [api, accountId, workerId]);

  return { capacity, setCapacity, build, setBuild, busy, setBusy, pending };
}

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
  // Reloading the list temporarily unmounts WorkerDetail, even during a save.
  const drafts = useCapacityDrafts(api, permissions.accountId, selectedId);
  const selectedRow = React.useRef<HTMLButtonElement>(null);
  const backToList = React.useRef<HTMLButtonElement>(null);
  const dialogTrigger = React.useRef<HTMLButtonElement | null>(null);
  const dialogObserver = React.useRef<MutationObserver | null>(null);

  React.useEffect(() => () => dialogObserver.current?.disconnect(), []);

  // Worker dialogs are opened programmatically, without a Radix DialogTrigger.
  // React focus events from its portal still reach the originating view.
  function trackDialogFocus(event: React.FocusEvent<HTMLDivElement>) {
    const target = event.target;
    if (event.currentTarget.contains(target)) {
      dialogTrigger.current = target instanceof HTMLButtonElement ? target : null;
      return;
    }
    const trigger = dialogTrigger.current;
    const dialog = target.closest('[role="dialog"]');
    if (!trigger || !dialog?.parentNode || dialogObserver.current) return;
    const observer = new MutationObserver(() => {
      if (dialog.isConnected) return;
      observer.disconnect();
      dialogObserver.current = null;
      dialogTrigger.current = null;
      if (document.activeElement === document.body) {
        // Recovery removes the active-job button from the refreshed detail.
        (trigger.isConnected ? trigger : backToList.current)?.focus();
      }
    });
    dialogObserver.current = observer;
    observer.observe(dialog.parentNode, { childList: true });
  }
  const [updatesReloadKey, setUpdatesReloadKey] = React.useState(0);
  const [detailReloadKey, setDetailReloadKey] = React.useState(0);
  const [inspection, setInspection] = React.useState<{
    api: typeof api;
    job: Pick<UpdateJobView, "worker_id" | "job_id">;
    accountId: typeof permissions.accountId;
  }>();
  const inspectJob = (job: Pick<UpdateJobView, "worker_id" | "job_id">) =>
    setInspection({ api, job, accountId: permissions.accountId });
  const currentInspection = inspection?.api === api && inspection.accountId === permissions.accountId;
  React.useLayoutEffect(() => {
    if (!currentInspection) setInspection(undefined);
  }, [currentInspection]);
  const [scheduleTarget, setScheduleTarget] = React.useState<{
    workerIds: string[];
    expectedCommit?: string;
  } | null>(null);
  const [staleOverride, setStaleOverride] = React.useState<StaleBuildSnapshot | undefined>(
    undefined,
  );
  const [refreshingStale, setRefreshingStale] = React.useState(false);
  const [staleActionError, setStaleActionError] = React.useState<unknown>(undefined);

  const listQuery = useOpsQuery(
    (signal) => api.getWorkers(signal),
    [api, refreshKey],
    onAuthError,
  );
  const jobsQuery = useOpsQuery(
    (signal) => api.listUpdateJobs({ limit: 50 }, signal),
    [api, refreshKey, updatesReloadKey],
    onAuthError,
  );
  const staleQuery = useOpsQuery(
    (signal) => api.getStaleBuilds(signal),
    [api, refreshKey, updatesReloadKey],
    onAuthError,
  );
  const staleSnapshot = staleOverride ?? staleQuery.data;

  const refreshStale = async () => {
    if (!permissions.canManageUpdates || refreshingStale) return;
    setRefreshingStale(true);
    setStaleActionError(undefined);
    try {
      const snapshot = await api.refreshStaleBuilds();
      setStaleOverride(snapshot);
      setUpdatesReloadKey((key) => key + 1);
    } catch (caught) {
      if (onAuthError(caught)) return;
      setStaleActionError(caught);
    } finally {
      setRefreshingStale(false);
    }
  };

  const openScheduleForSelected = () => {
    const snapshot = staleSnapshot;
    setScheduleTarget({
      workerIds: [],
      ...(snapshot?.expected_commit ? { expectedCommit: snapshot.expected_commit } : {}),
    });
  };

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
    if (selectedId && listQuery.data && !workers.some((w) => w.worker_id === selectedId)) {
      setSelectedId(undefined);
    }
  }, [listQuery.data, workers, selectedId]);

  React.useLayoutEffect(() => {
    if (selectedId) backToList.current?.focus();
  }, [selectedId]);

  return (
    <div data-testid="ops-workers" onFocusCapture={trackDialogFocus} className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="text-sm font-semibold text-primary">{t("workers.title")}</h1>
        <Button
          type="button"
          variant="primary"
          size="xs"
          disabled={!permissions.canManageUpdates}
          title={!permissions.canManageUpdates ? t("access.locked.scope") : undefined}
          onClick={openScheduleForSelected}
        >
          <RefreshCw aria-hidden="true" className="size-3" />
          {t("workers.updates.schedule")}
        </Button>
      </div>
      <ErrorOrLoading
        loading={listQuery.loading}
        error={listQuery.error}
        onRetry={listQuery.reload}
        loadingLabel={t("workers.loading")}
      >
        {listQuery.data ? (
          <div className="flex flex-col gap-2">
          <div className="grid min-h-[24rem] grid-cols-1 gap-2 max-xl:shrink-0 xl:grid-cols-[minmax(0,1fr)_22rem]">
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
                  <table
                    data-slot="ops-table"
                    aria-label={t("workers.title")}
                    onFocus={(event) => {
                      // Native Tab navigation can leave a partly visible action clipped.
                      if (event.currentTarget.contains(event.target)) {
                        event.target.scrollIntoView?.({ block: "nearest", inline: "nearest" });
                      }
                    }}
                  >
                    <thead>
                      <tr>
                        <th>{t("workers.name")}</th>
                        <th>{t("workers.status")}</th>
                        <th>{t("workers.staleBuild")}</th>
                        <th>{t("workers.heartbeat")}</th>
                        <th>{t("workers.version")}</th>
                        <th>{t("workers.commit")}</th>
                        <th>{t("workers.opencode")}</th>
                        <th>{t("workers.platform")}</th>
                        <th>{t("workers.capacity")}</th>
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
                                ref={selected ? selectedRow : undefined}
                                onClick={() => {
                                  if (selected) backToList.current?.focus();
                                  else setSelectedId(worker.worker_id);
                                }}
                                className="max-w-48 text-left text-xs font-medium text-link [overflow-wrap:anywhere] hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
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
                            <td>
                              <StateBadge
                                state={worker.stale_build ? "warning" : "normal"}
                                label={worker.stale_build ? t("common.yes") : t("common.no")}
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
                              <div>
                                {formatNumber(worker.used_slots)} / {formatNumber(worker.capacity_slots)}
                                {worker.capacity_override !== undefined
                                  ? ` (${t("workers.capacityOverride")} ${formatNumber(worker.capacity_override)})`
                                  : ""}
                              </div>
                              {worker.active_leases > worker.used_slots && (
                                <div className="text-[11px] text-secondary">
                                  {t("workers.gitCheckouts", {
                                    count: formatNumber(worker.active_leases - worker.used_slots),
                                  })}
                                </div>
                              )}
                              <div className="text-[10px] text-muted">
                                {t("workers.recommendedCapacity")} {formatNumber(worker.recommended_capacity_slots ?? worker.capacity_slots)}
                                {" · "}
                                {t("workers.buildCapacity")} {formatNumber(worker.build_capacity_slots)}
                              </div>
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
              {selectedId && (
                <Button
                  type="button"
                  size="xs"
                  className="mb-2"
                  ref={backToList}
                  onClick={() => selectedRow.current?.focus()}
                >
                  {t("workers.backToList")}
                </Button>
              )}
              {!selectedId ? (
                <EmptyState message={t("workers.detailEmpty")} />
              ) : (
                <WorkerDetail
                  key={JSON.stringify([permissions.accountId, selectedId])}
                  drafts={drafts}
                  api={api}
                  workerId={selectedId}
                  canMutate={permissions.canMutate}
                  canAllowWorkerProjects={permissions.canAllowWorkerProjects}
                  canManageUpdates={permissions.canManageUpdates}
                  updateJobs={jobsQuery.data?.items ?? []}
                  detailReloadKey={detailReloadKey}
                  onInspectJob={inspectJob}
                  refreshKey={refreshKey}
                  onAuthError={onAuthError}
                  onCapacityChanged={listQuery.reload}
                  renderAction={renderAction}
                  onRequestUpdate={(detail) =>
                    setScheduleTarget({
                      workerIds: [detail.worker_id],
                      ...(detail.expected_commit
                        ? { expectedCommit: detail.expected_commit }
                        : {}),
                    })
                  }
                />
              )}
            </OpsPanel>
          </div>
          <WorkerUpdatesPanel
            api={api}
            refreshKey={refreshKey}
            onAuthError={onAuthError}
            permissions={permissions}
            workers={listQuery.data.workers}
            jobsQuery={jobsQuery}
            staleQuery={staleQuery}
            staleSnapshot={staleSnapshot}
            refreshingStale={refreshingStale}
            staleActionError={staleActionError}
            onRefreshStale={() => void refreshStale()}
            onInspectJob={inspectJob}
          />
          </div>
        ) : null}
      </ErrorOrLoading>
      {scheduleTarget ? (
        <ScheduleUpdateDialog
          api={api}
          workers={listQuery.data?.workers ?? []}
          initialWorkerIds={scheduleTarget.workerIds}
          {...(scheduleTarget.expectedCommit ? { expectedCommit: scheduleTarget.expectedCommit } : {})}
          onClose={() => setScheduleTarget(null)}
          onScheduled={() => setUpdatesReloadKey((key) => key + 1)}
          onAuthError={onAuthError}
        />
      ) : null}
      {currentInspection ? (
        <UpdateJobDetailDialog
          key={`${inspection.job.job_id}:${permissions.canManageUpdates}:${refreshKey}`}
          api={api}
          jobId={inspection.job.job_id}
          workerId={inspection.job.worker_id}
          canManage={permissions.canManageUpdates}
          onRefreshJobs={() => {
            jobsQuery.reload();
            setDetailReloadKey((key) => key + 1);
          }}
          onClose={() => setInspection(undefined)}
          onAuthError={onAuthError}
        />
      ) : null}
    </div>
  );
}

function AllowWorkerProjectDialog({
  api,
  workerId,
  workerName,
  existingProjectIds,
  onClose,
  onAllowed,
  onAuthError,
}: {
  api: OpsViewProps["api"];
  workerId: string;
  workerName: string;
  existingProjectIds: string[];
  onClose: () => void;
  onAllowed: (call: OpsActionCall<OpsWorkerProjectAllowResponse>) => void;
  onAuthError: (error: unknown) => boolean;
}) {
  const i18n = useOpsI18n();
  const { t } = i18n;
  const [loops, setLoops] = React.useState<OpsLoopItemView[]>([]);
  const [loopsLoading, setLoopsLoading] = React.useState(true);
  const [loopsError, setLoopsError] = React.useState<unknown>(undefined);
  const [loopsReloadKey, setLoopsReloadKey] = React.useState(0);
  const [selectedProjectId, setSelectedProjectId] = React.useState("");
  const [confirmProject, setConfirmProject] = React.useState("");
  const [confirmWorker, setConfirmWorker] = React.useState("");
  const [reason, setReason] = React.useState<OpsActionReasonCode>("maintenance");
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<unknown>(undefined);
  const idempotencyKeyRef = React.useRef(generateIdempotencyKey());
  const authRef = React.useRef(onAuthError);
  authRef.current = onAuthError;
  const existingKey = existingProjectIds.join(",");

  const existing = React.useMemo(
    () => new Set(existingKey ? existingKey.split(",") : []),
    [existingKey],
  );
  const available = React.useMemo(
    () =>
      loops.filter(
        (project) =>
          project.project_status === "active" &&
          (project.state === "paused" || project.state === "stopped") &&
          !existing.has(project.project_id),
      ),
    [loops, existing],
  );

  // Walk every cursor page so the only eligible project can be found even when a full first
  // page contains no paused/stopped candidate.
  React.useEffect(() => {
    const controller = new AbortController();
    let cancelled = false;
    setLoopsLoading(true);
    setLoopsError(undefined);
    void (async () => {
      const collected: OpsLoopItemView[] = [];
      const seenCursors = new Set<string>();
      let cursor: string | undefined;
      try {
        for (;;) {
          const page = await api.getLoops(
            { limit: 200, ...(cursor ? { cursor } : {}) },
            controller.signal,
          );
          if (cancelled) return;
          collected.push(...page.items);
          const nextCursor = page.has_more ? page.next_cursor : undefined;
          if (!nextCursor || seenCursors.has(nextCursor)) break;
          seenCursors.add(nextCursor);
          cursor = nextCursor;
        }
        if (cancelled) return;
        setLoops(collected);
        setLoopsLoading(false);
      } catch (caught) {
        if (cancelled) return;
        if (authRef.current(caught)) {
          setLoopsLoading(false);
          return;
        }
        setLoopsError(caught);
        setLoopsLoading(false);
      }
    })();
    return () => {
      cancelled = true;
      controller.abort();
    };
  }, [api, existingKey, loopsReloadKey]);
  const selectedProject = available.find((project) => project.project_id === selectedProjectId);
  const confirmationsMatch =
    selectedProject !== undefined &&
    confirmProject.trim() === selectedProject.project_name &&
    confirmWorker.trim() === workerName;
  const errorView =
    error !== null && error !== undefined ? formatActionError(i18n, error) : null;

  const submit = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy || !selectedProject || !confirmationsMatch) return;
    setBusy(true);
    setError(undefined);
    try {
      const call = await api.allowWorkerProject(
        workerId,
        {
          reason_code: reason,
          project_id: selectedProject.project_id,
          confirm_project_name: confirmProject.trim(),
          confirm_worker_name: confirmWorker.trim(),
        },
        { idempotencyKey: idempotencyKeyRef.current },
      );
      onAllowed(call);
    } catch (caught) {
      if (onAuthError(caught)) {
        onClose();
        return;
      }
      setError(caught);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!next && !busy) onClose();
      }}
    >
      <DialogContent
        data-testid="allow-worker-project-dialog"
        aria-busy={busy ? "true" : "false"}
        showCloseButton={!busy}
        closeLabel={t("common.close")}
        className="max-w-lg"
      >
        <DialogHeader>
          <div className="flex items-start gap-2">
            <FolderPlus aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-brand" />
            <div className="grid gap-1">
              <DialogTitle>{t("workers.projectAllowTitle")}</DialogTitle>
              <DialogDescription>{t("workers.projectAllowDescription")}</DialogDescription>
            </div>
          </div>
        </DialogHeader>
        <form className="grid gap-2" onSubmit={(event) => void submit(event)}>
          <p className="m-0 rounded-sm border border-default bg-panel px-2.5 py-2 text-xs text-primary">
            {t("workers.projectAllowHint")}
          </p>
          {loopsLoading ? (
            <p role="status" className="m-0 text-xs text-secondary">
              {t("workers.projectAllowLoading")}
            </p>
          ) : loopsError ? (
            <div role="alert" className="grid gap-1 text-xs text-danger">
              <span>{t("workers.projectAllowLoadError")}</span>
              <Button
                type="button"
                size="xs"
                variant="secondary"
                onClick={() => setLoopsReloadKey((key) => key + 1)}
              >
                {t("app.retry")}
              </Button>
            </div>
          ) : available.length === 0 ? (
            <p className="m-0 text-xs text-muted">{t("workers.projectAllowNoAvailable")}</p>
          ) : (
            <label className="flex flex-col gap-1 text-[11px] text-muted">
              {t("workers.projectAllowSelect")}
              <Select
                aria-label={t("workers.projectAllowSelect")}
                value={selectedProjectId}
                disabled={busy}
                onChange={(event) => {
                  setSelectedProjectId(event.target.value);
                  setConfirmProject("");
                  setError(undefined);
                }}
              >
                <option value="">{t("workers.projectAllowSelectPlaceholder")}</option>
                {available.map((project) => (
                  <option key={project.project_id} value={project.project_id}>
                    {`${project.project_name} · ${statusLabel(t, project.state)} · ${project.project_id}`}
                  </option>
                ))}
              </Select>
            </label>
          )}
          {selectedProject ? (
            <>
              <p data-testid="allow-worker-project-names" className="m-0 text-xs text-secondary">
                {t("workers.projectAllowNames", {
                  project: selectedProject.project_name,
                  worker: workerName,
                })}
              </p>
              <p
                data-testid="allow-worker-project-id"
                className="m-0 font-mono text-[11px] text-muted"
              >
                {t("workers.projectAllowProjectId", { id: selectedProject.project_id })}
              </p>
              <label className="flex flex-col gap-1 text-[11px] text-muted">
                {t("workers.projectAllowConfirmProject")}
                <Input
                  aria-label={t("workers.projectAllowConfirmProject")}
                  value={confirmProject}
                  disabled={busy}
                  autoComplete="off"
                  onChange={(event) => setConfirmProject(event.target.value)}
                />
              </label>
              <label className="flex flex-col gap-1 text-[11px] text-muted">
                {t("workers.projectAllowConfirmWorker")}
                <Input
                  aria-label={t("workers.projectAllowConfirmWorker")}
                  value={confirmWorker}
                  disabled={busy}
                  autoComplete="off"
                  onChange={(event) => setConfirmWorker(event.target.value)}
                />
              </label>
              <label className="flex flex-col gap-1 text-[11px] text-muted">
                {t("workers.projectAllowReason")}
                <Select
                  aria-label={t("workers.projectAllowReason")}
                  value={reason}
                  disabled={busy}
                  onChange={(event) => setReason(event.target.value as OpsActionReasonCode)}
                >
                  {OPS_ACTION_REASON_CODES.map((code) => (
                    <option key={code} value={code}>
                      {t(OPS_ACTION_REASON_LABEL_KEYS[code])}
                    </option>
                  ))}
                </Select>
              </label>
            </>
          ) : null}
          {errorView ? (
            <div role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2.5 py-2 text-xs text-danger">
              {errorView.message}
            </div>
          ) : null}
          <DialogFooter>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              disabled={busy}
              onClick={onClose}
            >
              {t("actions.cancel")}
            </Button>
            <Button
              type="submit"
              variant="primary"
              size="sm"
              data-testid="allow-worker-project-submit"
              disabled={busy || !selectedProject || !confirmationsMatch}
            >
              {busy ? t("workers.projectAllowSubmitting") : t("workers.projectAllowSubmit")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function BuildReason({ reason }: { reason: unknown }) {
  const { t } = useOpsI18n();
  if (typeof reason === "string") return <li>{reason}</li>;
  if (!reason || typeof reason !== "object") return <li>{t("common.unknown")}</li>;
  const { code, component, expected, actual } = reason as Record<string, unknown>;
  const label = code === "build_commit_mismatch"
    ? t("workers.commitMismatch")
    : typeof code === "string" ? code : t("common.unknown");
  return (
    <li>
      <strong>{label}</strong>
      {typeof component === "string" && ` · ${component}`}
      {typeof actual === "string" && <div>{t("workers.reasonActual")}: <code>{actual}</code></div>}
      {typeof expected === "string" && <div>{t("workers.reasonExpected")}: <code>{expected}</code></div>}
    </li>
  );
}

function WorkerDetail({
  api,
  drafts,
  workerId,
  canMutate,
  canAllowWorkerProjects,
  canManageUpdates,
  updateJobs,
  detailReloadKey,
  onInspectJob,
  refreshKey,
  onAuthError,
  onCapacityChanged,
  renderAction,
  onRequestUpdate,
}: {
  api: OpsViewProps["api"];
  drafts: ReturnType<typeof useCapacityDrafts>;
  workerId: string;
  canMutate: boolean;
  canAllowWorkerProjects: boolean;
  canManageUpdates: boolean;
  updateJobs: UpdateJobView[];
  detailReloadKey: number;
  onInspectJob: (job: Pick<UpdateJobView, "worker_id" | "job_id">) => void;
  refreshKey: number;
  onAuthError: (error: unknown) => boolean;
  onCapacityChanged?: () => void;
  renderAction?: OpsViewProps["renderAction"];
  onRequestUpdate?: (detail: OpsWorkerDetailView) => void;
}) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatDuration, formatNumber, formatBytes } = i18n;
  const detailQuery = useOpsQuery(
    (signal) => api.getWorkerDetail(workerId, signal),
    [api, workerId, refreshKey, detailReloadKey],
    onAuthError,
  );
  const [capacityReason, setCapacityReason] = React.useState<OpsActionReasonCode>("maintenance");
  const capacityBusy = drafts.busy;
  const [capacityError, setCapacityError] = React.useState<unknown>(undefined);
  const [capacityNotice, setCapacityNotice] = React.useState<string | undefined>(undefined);
  const [allowProjectOpen, setAllowProjectOpen] = React.useState(false);
  const [allowProjectNotice, setAllowProjectNotice] = React.useState<string | undefined>(undefined);
  const detail = detailQuery.data;
  const disk = detail?.capabilities?.disk;
  const savedCapacity = String(detail?.capacity_override ?? "");
  const savedBuild = String(detail?.build_capacity_override ?? "");
  const capacityInput = drafts.capacity ?? savedCapacity;
  const buildCapacityInput = drafts.build ?? savedBuild;
  const submitCapacity = async (patch: {
    capacity_override?: number | null;
    build_capacity_override?: number | null;
  }) => {
    if (!canMutate || !detail || detail.worker_id !== workerId || drafts.pending.current) return;
    const request = Symbol();
    drafts.pending.current = request;
    drafts.setBusy(true);
    setCapacityError(undefined);
    setCapacityNotice(undefined);
    try {
      const call = await api.updateWorkerCapacity(detail.worker_id, {
        reason_code: capacityReason,
        ...patch,
      });
      if (drafts.pending.current !== request) return;
      if ("capacity_override" in patch) drafts.setCapacity(undefined);
      if ("build_capacity_override" in patch) drafts.setBuild(undefined);
      setCapacityNotice(
        call.idempotentReplay || call.data.replayed
          ? t("workers.capacityUpdatedReplay")
          : t("workers.capacityUpdated"),
      );
      detailQuery.reload();
      onCapacityChanged?.();
    } catch (caught) {
      if (drafts.pending.current === request && !onAuthError(caught)) setCapacityError(caught);
    } finally {
      if (drafts.pending.current === request) {
        drafts.pending.current = undefined;
        drafts.setBusy(false);
      }
    }
  };
  if (detailQuery.loading) return <LoadingState label={t("workers.detailLoading")} />;
  if (detailQuery.error) {
    return (
      <div role="alert" className="p-2 text-xs text-danger">
        {localizedError(i18n, detailQuery.error)}
      </div>
    );
  }
  if (!detail) return <EmptyState message={t("workers.detailEmpty")} />;
  const activeJobId = detail.worker_id === workerId ? detail.active_update_job_id : undefined;
  const latestJob = [...updateJobs]
    .filter((job) => job.worker_id === detail.worker_id)
    .sort((left, right) => right.created_at.localeCompare(left.created_at))[0];
  const requestLocked =
    !canManageUpdates || detail.status === "revoked"
      ? detail.status === "revoked"
        ? t("workers.updates.workerLocked")
        : t("access.locked.scope")
      : undefined;
  return (
    <div data-testid="worker-detail" className="flex min-w-0 flex-col gap-2 [overflow-wrap:anywhere]">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <div className="text-xs font-semibold text-primary">{detail.name}</div>
          <div className="font-mono text-[10px] text-muted">{detail.worker_id}</div>
        </div>
        {detail.stale_build && (
          <p className="m-0 text-xs text-secondary">{t("workers.staleHint")}</p>
        )}
        {detail.status === "draining" && (
          <p className="m-0 text-xs text-secondary">{t("workers.drainHint")}</p>
        )}
        <div className="flex flex-wrap items-center gap-1">
          <Button
            type="button"
            variant="primary"
            size="xs"
            data-testid="request-worker-update"
            disabled={Boolean(requestLocked)}
            title={requestLocked}
            onClick={() => {
              if (!requestLocked) onRequestUpdate?.(detail);
            }}
          >
            <RefreshCw aria-hidden="true" className="size-3" />
            {t("workers.updates.request")}
          </Button>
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
        {requestLocked && (
          <p className="m-0 text-xs text-muted">{t("workers.updates.request")}: {requestLocked}</p>
        )}
      </div>
      {activeJobId && (
        <Button
          type="button"
          size="xs"
          className="h-auto flex-col whitespace-normal py-1"
          aria-label={`${t("workers.updates.inspect")}: ${activeJobId}`}
          onClick={() => onInspectJob({ worker_id: workerId, job_id: activeJobId })}
        >
          {t("workers.updates.inspect")}
          <span className="max-w-full font-mono text-[10px]">{activeJobId}</span>
        </Button>
      )}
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
          {detail.active_leases > detail.used_slots && (
            <span className="text-secondary">
              {" · "}
              {t("workers.gitCheckouts", {
                count: formatNumber(detail.active_leases - detail.used_slots),
              })}
            </span>
          )}
        </KeyValue>
        <KeyValue label={t("workers.staleBuild")}>
          <StateBadge
            state={detail.stale_build ? "warning" : "normal"}
            label={detail.stale_build ? t("common.yes") : t("common.no")}
          />
        </KeyValue>
        <KeyValue label={t("workers.usedSlots")}>{formatNumber(detail.used_slots)}</KeyValue>
      </dl>
      {detail.desired_state === "update" && detail.active_leases > 0 && (
        <p className="m-0 text-xs text-secondary">{t("workers.updateWaiting")}</p>
      )}

      <section
        aria-label={t("workers.capacityControls")}
        data-testid="worker-capacity-controls"
        className="rounded-sm border border-subtle p-2"
      >
        <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
          {t("workers.capacityControls")}
        </h2>
        <dl className="m-0">
          <KeyValue label={t("workers.recommendedCapacity")}>
            {formatNumber(detail.recommended_capacity_slots ?? detail.capacity_slots)}
          </KeyValue>
          <KeyValue label={t("workers.buildCapacity")}>
            {formatNumber(detail.build_capacity_slots)}
          </KeyValue>
          <KeyValue label={t("workers.capacityOverride")}>
            {detail.capacity_override !== undefined
              ? formatNumber(detail.capacity_override)
              : t("workers.overrideNone")}
          </KeyValue>
          <KeyValue label={t("workers.buildCapacityOverride")}>
            {detail.build_capacity_override !== undefined
              ? formatNumber(detail.build_capacity_override)
              : t("workers.overrideNone")}
          </KeyValue>
        </dl>
        <p className="mb-2 mt-1 text-[11px] text-muted">{t("workers.capacityControlsHint")}</p>
        <div className="flex flex-col gap-2">
          <label className="flex max-w-48 flex-col gap-1 text-[11px] text-muted">
            {t("actions.reason.label")}
            <Select
              aria-label={`${t("workers.capacityControls")} ${t("actions.reason.label")}`}
              value={capacityReason}
              disabled={!canMutate || capacityBusy}
              onChange={(event) => setCapacityReason(event.target.value as OpsActionReasonCode)}
            >
              {OPS_ACTION_REASON_CODES.map((code) => (
                <option key={code} value={code}>
                  {t(OPS_ACTION_REASON_LABEL_KEYS[code])}
                </option>
              ))}
            </Select>
          </label>
          <div className="flex flex-wrap items-end gap-2">
            <label className="flex w-32 flex-col gap-1 text-[11px] text-muted">
              {t("workers.capacityOverride")}
              <Input
                type="number"
                min={1}
                max={64}
                step={1}
                aria-label={t("workers.capacityOverride")}
                placeholder={t("workers.overrideNone")}
                value={capacityInput}
                disabled={!canMutate || capacityBusy}
                onChange={({ target }) => drafts.setCapacity(target.value === savedCapacity ? undefined : target.value)}
              />
            </label>
            <Button
              type="button"
              size="xs"
              data-testid="worker-capacity-set"
              disabled={
                !canMutate ||
                capacityBusy ||
                parseOverrideInput(capacityInput, 64) === null
              }
              title={!canMutate ? t("access.locked.scope") : undefined}
              onClick={() => {
                const parsed = parseOverrideInput(capacityInput, 64);
                if (parsed !== null) void submitCapacity({ capacity_override: parsed });
              }}
            >
              {t("workers.overrideSet")}
            </Button>
            <Button
              type="button"
              size="xs"
              data-testid="worker-capacity-clear"
              disabled={!canMutate || capacityBusy}
              title={!canMutate ? t("access.locked.scope") : undefined}
              onClick={() => void submitCapacity({ capacity_override: null })}
            >
              {t("workers.overrideClear")}
            </Button>
          </div>
          <div className="flex flex-wrap items-end gap-2">
            <label className="flex w-32 flex-col gap-1 text-[11px] text-muted">
              {t("workers.buildCapacityOverride")}
              <Input
                type="number"
                min={1}
                max={12}
                step={1}
                aria-label={t("workers.buildCapacityOverride")}
                placeholder={t("workers.overrideNone")}
                value={buildCapacityInput}
                disabled={!canMutate || capacityBusy}
                onChange={({ target }) => drafts.setBuild(target.value === savedBuild ? undefined : target.value)}
              />
            </label>
            <Button
              type="button"
              size="xs"
              data-testid="worker-build-capacity-set"
              disabled={
                !canMutate ||
                capacityBusy ||
                parseOverrideInput(buildCapacityInput, 12) === null
              }
              title={!canMutate ? t("access.locked.scope") : undefined}
              onClick={() => {
                const parsed = parseOverrideInput(buildCapacityInput, 12);
                if (parsed !== null) {
                  void submitCapacity({ build_capacity_override: parsed });
                }
              }}
            >
              {t("workers.overrideSet")}
            </Button>
            <Button
              type="button"
              size="xs"
              data-testid="worker-build-capacity-clear"
              disabled={!canMutate || capacityBusy}
              title={!canMutate ? t("access.locked.scope") : undefined}
              onClick={() => void submitCapacity({ build_capacity_override: null })}
            >
              {t("workers.overrideClear")}
            </Button>
          </div>
          {capacityError ? (
            <div role="alert" className="text-xs text-danger">
              {localizedError(i18n, capacityError)}
            </div>
          ) : null}
          {capacityNotice ? (
            <div role="status" className="text-xs text-success">
              {capacityNotice}
            </div>
          ) : null}
        </div>
      </section>

      {disk && (
        <section aria-label={t("workers.disk")} data-testid="worker-disk" className="rounded-sm border border-subtle p-2">
          <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
            {t("workers.disk")}
          </h2>
          <dl className="m-0">
            <KeyValue label={t("workers.status")}>
              <StateBadge state={disk.pressure === "normal" ? "normal" : "warning"} label={t(`workers.disk.${disk.pressure}`)} />
            </KeyValue>
            <KeyValue label={t("workers.disk.local")}>
              {disk.local_free_bytes === undefined ? t("common.unknown") : formatBytes(disk.local_free_bytes)}
            </KeyValue>
            {disk.host_required && (
              <KeyValue label={t("workers.disk.host")}>
                {disk.host_free_bytes === undefined ? t("common.unknown") : formatBytes(disk.host_free_bytes)}
              </KeyValue>
            )}
            <KeyValue label={t("workers.disk.removed")}>
              {disk.cleanup_enabled ? formatBytes(disk.removed_bytes) : t("workers.disk.cleanupOff")}
            </KeyValue>
            <KeyValue label={t("workers.disk.cache")}>
              {disk.cache_gib ? `${formatNumber(disk.cache_gib)} GiB` : t("workers.disk.disabled")}
            </KeyValue>
          </dl>
        </section>
      )}

      <section
        aria-label={t("workers.opencodeLive")}
        data-testid="worker-opencode-live"
        className="rounded-sm border border-subtle p-2"
      >
        <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
          {t("workers.opencodeLive")}
        </h2>
        {detail.capabilities?.opencode_live ? (
          <dl className="m-0">
            <KeyValue label={t("workers.status")}>
              <StateBadge
                state={detail.capabilities.opencode_live.online ? "normal" : "warning"}
                label={
                  detail.capabilities.opencode_live.online
                    ? t("workers.online")
                    : t("workers.offline")
                }
              />
            </KeyValue>
            <KeyValue label={t("workers.liveVersion")} mono>
              {detail.capabilities.opencode_live.version ?? t("common.unknown")}
            </KeyValue>
            <KeyValue label={t("workers.liveMessage")}>
              {detail.capabilities.opencode_live.message}
            </KeyValue>
            <KeyValue label={t("workers.liveProbedAt")}>
              {formatDateTime(detail.capabilities.opencode_live.probed_at)}
            </KeyValue>
            <KeyValue label={t("workers.liveSessions")}>
              {(detail.capabilities.opencode_live.sessions ?? []).length > 0 ? (
                <ul className="m-0 grid gap-1 p-0">
                  {(detail.capabilities.opencode_live.sessions ?? []).map((session) => (
                    <li key={session.session_id} data-live-session={session.session_id}>
                      <span className="font-mono">{session.session_id}</span>
                      {session.status ? ` · ${session.status}` : ""}
                      {session.title ? ` · ${session.title}` : ""}
                    </li>
                  ))}
                </ul>
              ) : (
                t("workers.liveNoSessions")
              )}
            </KeyValue>
          </dl>
        ) : (
          <p className="m-0 text-[11px] text-muted">{t("workers.liveNotProbed")}</p>
        )}
      </section>

      <section
        aria-label={t("workers.hardware")}
        data-testid="worker-hardware"
        className="rounded-sm border border-subtle p-2"
      >
        <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
          {t("workers.hardware")}
        </h2>
        {detail.capabilities?.hardware ? (
          <dl className="m-0">
            <KeyValue label={t("workers.logicalCores")}>
              {detail.capabilities.hardware.logical_cores !== undefined
                ? formatNumber(detail.capabilities.hardware.logical_cores)
                : t("workers.hardwareUnknown")}
            </KeyValue>
            <KeyValue label={t("workers.physicalCores")}>
              {detail.capabilities.hardware.physical_cores !== undefined
                ? formatNumber(detail.capabilities.hardware.physical_cores)
                : t("workers.hardwareUnknown")}
            </KeyValue>
            <KeyValue label={t("workers.totalRam")}>
              {detail.capabilities.hardware.total_ram_bytes
                ? formatBytes(detail.capabilities.hardware.total_ram_bytes)
                : t("workers.hardwareUnknown")}
            </KeyValue>
          </dl>
        ) : (
          <p className="m-0 text-[11px] text-muted">{t("workers.hardwareUnknown")}</p>
        )}
      </section>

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

      <section
        aria-label={t("workers.projectAllowlist")}
        data-testid="worker-project-allowlist"
        className="rounded-sm border border-subtle p-2"
      >
        <div className="mb-1 flex flex-wrap items-center justify-between gap-2">
          <h2 className="m-0 text-[11px] font-semibold uppercase tracking-wide text-secondary">
            {t("workers.projectAllowlist")}
          </h2>
          <Button
            type="button"
            size="xs"
            data-testid="worker-allow-project"
            disabled={!canAllowWorkerProjects}
            title={!canAllowWorkerProjects ? t("workers.projectAllowLocked") : undefined}
            onClick={() => {
              setAllowProjectNotice(undefined);
              setAllowProjectOpen(true);
            }}
          >
            <FolderPlus aria-hidden="true" className="size-3" />
            {t("workers.projectAllowAction")}
          </Button>
        </div>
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
        <p className="mb-0 mt-1 text-[11px] text-muted">{t("workers.projectAllowHint")}</p>
        {allowProjectNotice ? (
          <div role="status" data-testid="worker-allow-project-notice" className="mt-1 text-xs text-success">
            {allowProjectNotice}
          </div>
        ) : null}
        {allowProjectOpen ? (
          <AllowWorkerProjectDialog
            api={api}
            workerId={detail.worker_id}
            workerName={detail.name}
            existingProjectIds={detail.project_allowlist.map((project) => project.project_id)}
            onClose={() => setAllowProjectOpen(false)}
            onAllowed={(call) => {
              setAllowProjectNotice(
                call.idempotentReplay || call.data.replayed
                  ? t("workers.projectAllowReplay")
                  : t("workers.projectAllowAdded"),
              );
              setAllowProjectOpen(false);
              detailQuery.reload();
            }}
            onAuthError={onAuthError}
          />
        ) : null}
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
              {detail.build_status.reasons?.length ? (
                <ul className="m-0 grid grid-cols-1 list-none gap-2 p-0 [overflow-wrap:anywhere]">
                  {detail.build_status.reasons.map((reason, index) => (
                    <BuildReason key={index} reason={reason} />
                  ))}
                </ul>
              ) : t("common.none")}
            </KeyValue>
          </dl>
        ) : (
          <p className="m-0 text-xs text-muted">{t("workers.buildStatusUnavailable")}</p>
        )}
      </section>

      <section
        aria-label={t("workers.updates.latestStatus")}
        data-testid="worker-latest-update"
        className="rounded-sm border border-subtle p-2"
      >
        <h2 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-secondary">
          {t("workers.updates.latestStatus")}
        </h2>
        {latestJob ? (
          <dl className="m-0">
            <KeyValue label={t("workers.updates.jobId")} mono>
              {latestJob.job_id}
            </KeyValue>
            <KeyValue label={t("workers.updates.status")}>
              <StateBadge state={latestJob.status} label={statusLabel(t, latestJob.status)} />
            </KeyValue>
            <KeyValue label={t("workers.updates.targetVersion")} mono>
              {latestJob.target_version}
            </KeyValue>
            <KeyValue label={t("workers.updates.updated")}>
              {formatDateTime(latestJob.updated_at)}
            </KeyValue>
          </dl>
        ) : (
          <p className="m-0 text-xs text-muted">{t("workers.updates.latestNone")}</p>
        )}
      </section>
    </div>
  );
}
