import * as React from "react";
import { ListTree } from "lucide-react";
import { Button, Select } from "@atrium/ui";
import { localizedError } from "../../lib/errors";
import { useOpsI18n } from "../../lib/i18n";
import { useOpsQuery } from "../../lib/use-query";
import { OpsActionSlot } from "../../features/action-slot";
import { isBuiltInOpsActionRenderer } from "../../features/actions";
import type { OpsI18n } from "../../lib/catalog";
import type { OpsRunCategory, OpsRunView, OpsRunSummaryView } from "../../lib/types";
import type { OpsViewProps } from "../view-types";
import {
  EmptyState,
  ErrorState,
  KeyValue,
  LoadingState,
  MetricTile,
  OpsPanel,
  StateBadge,
  statusLabel,
} from "../components";

const CATEGORIES: Array<OpsRunCategory | "all"> = [
  "all",
  "active",
  "stuck",
  "awaiting_review",
  "recent_failed",
];

function loopStopReasonLabel(t: OpsI18n["t"], reason: string): string {
  switch (reason) {
    case "stopped_by_human":
      return t("queue.loopStopReason.stopped_by_human");
    case "queue_empty":
      return t("queue.loopStopReason.queue_empty");
    case "budget_exhausted":
      return t("queue.loopStopReason.budget_exhausted");
    case "deadline":
      return t("queue.loopStopReason.deadline");
    case "repeated_failure":
      return t("queue.loopStopReason.repeated_failure");
    case "no_progress":
      return t("queue.loopStopReason.no_progress");
    case "paused_by_human":
      return t("queue.loopStopReason.paused_by_human");
    case "paused_by_schedule":
      return t("queue.loopStopReason.paused_by_schedule");
    case "paused_for_deploy":
      return t("queue.loopStopReason.paused_for_deploy");
    case "opencode_unavailable":
      return t("queue.loopStopReason.opencode_unavailable");
    case "max_attempts":
      return t("queue.loopStopReason.max_attempts");
    case "unexpected_error":
      return t("queue.loopStopReason.unexpected_error");
    default:
      return reason;
  }
}

interface RunsState {
  items: OpsRunView[];
  sequence?: number;
  summary?: OpsRunSummaryView;
  stuckCriteria?: string;
  nextCursor?: string;
  hasMore: boolean;
  loading: boolean;
  loadingMore: boolean;
  error?: unknown;
}

export function QueueRunsView({
  initialProjectId = "",
  api,
  permissions,
  refreshKey,
  onAuthError,
  renderAction,
}: OpsViewProps & { initialProjectId?: string }) {
  const i18n = useOpsI18n();
  const { t, formatNumber, formatDuration, formatDateTime } = i18n;
  const [category, setCategory] = React.useState<OpsRunCategory | "all">("all");
  const [projectId, setProjectId] = React.useState(initialProjectId);
  const [selectedRunId, setSelectedRunId] = React.useState<string | undefined>(undefined);
  const selectedButton = React.useRef<HTMLButtonElement>(null);
  const backButton = React.useRef<HTMLButtonElement>(null);
  React.useLayoutEffect(() => {
    if (selectedRunId) backButton.current?.focus();
  }, [selectedRunId]);
  const queueQuery = useOpsQuery((signal) => api.getQueue(signal), [api, refreshKey], onAuthError);

  const [runs, setRuns] = React.useState<RunsState>({
    items: [],
    hasMore: false,
    loading: true,
    loadingMore: false,
  });
  const runsRequestRef = React.useRef(0);

  const loadRuns = React.useCallback(
    async (cursor: string | undefined, append: boolean, signal?: AbortSignal) => {
      const requestId = ++runsRequestRef.current;
      setRuns((previous) => ({
        ...(append ? previous : { items: [], hasMore: false }),
        loading: !append,
        loadingMore: append,
        error: undefined,
      }));
      try {
        const page = await api.getRuns(
          {
            ...(category !== "all" ? { category } : {}),
            ...(projectId ? { project_id: projectId } : {}),
            limit: 50,
            ...(cursor ? { cursor } : {}),
          },
          signal,
        );
        if (requestId !== runsRequestRef.current) return;
        setRuns((previous) => {
          // A moving cursor can return a run again. Keep its position and latest action state.
          const older = append && page.as_of_seq < (previous.sequence ?? 0);
          const items = new Map((append ? previous.items : []).map(run => [run.run_id, run]));
          for (const run of page.items) {
            if (!older || !items.has(run.run_id)) items.set(run.run_id, run);
          }
          return {
            items: [...items.values()],
            sequence: older ? previous.sequence : page.as_of_seq,
            summary: older ? previous.summary : page.summary,
            stuckCriteria: older ? previous.stuckCriteria : page.stuck_criteria,
            nextCursor: page.next_cursor,
            hasMore: page.has_more,
            loading: false,
            loadingMore: false,
          };
        });
      } catch (error) {
        if (signal?.aborted || (error instanceof Error && error.name === "AbortError")) return;
        if (requestId !== runsRequestRef.current) return;
        if (onAuthError(error)) {
          setRuns((previous) => ({ ...previous, loading: false, loadingMore: false }));
          return;
        }
        setRuns((previous) => ({
          ...previous,
          loading: false,
          loadingMore: false,
          error,
        }));
      }
    },
    [api, category, projectId, onAuthError],
  );

  React.useEffect(() => {
    const controller = new AbortController();
    void loadRuns(undefined, false, controller.signal);
    return () => controller.abort();
  }, [loadRuns, refreshKey]);

  const selectedRun = runs.items.find((run) => run.run_id === selectedRunId);
  const projects = queueQuery.data?.projects ?? [];
  const loopRenderer = isBuiltInOpsActionRenderer(renderAction) ? renderAction : undefined;

  return (
    <div data-testid="ops-queue-runs" className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-2 max-2xl:[&>[data-slot=panel]]:shrink-0">
      <h1 className="text-sm font-semibold text-primary">{t("queue.title")}</h1>
      <ErrorStateBoundary
        loading={queueQuery.loading}
        error={queueQuery.error}
        onRetry={queueQuery.reload}
        loadingLabel={t("queue.loading")}
      >
        {queueQuery.data ? (
          <OpsPanel
            data-testid="queue-health"
            title={t("queue.health")}
            icon={<ListTree aria-hidden="true" />}
          >
            <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4 xl:grid-cols-6 [&_.truncate]:whitespace-normal [&_.truncate]:wrap-anywhere">
              <MetricTile
                label={t("queue.commands")}
                value={formatNumber(queueQuery.data.health.commands.total)}
                hint={`${t("queue.queued")} ${formatNumber(queueQuery.data.health.commands.queued)} · ${t("queue.running")} ${formatNumber(
                  queueQuery.data.health.commands.claimed + queueQuery.data.health.commands.running,
                )}`}
              />
              <MetricTile
                label={t("queue.activeLeases")}
                value={formatNumber(queueQuery.data.health.active_leases)}
              />
              <MetricTile
                label={t("queue.expiredLeases")}
                value={formatNumber(queueQuery.data.health.expired_leases)}
                tone={queueQuery.data.health.expired_leases > 0 ? "danger" : "default"}
              />
              <MetricTile
                label={t("queue.pendingRecovery")}
                value={formatNumber(queueQuery.data.health.pending_recovery)}
                tone={queueQuery.data.health.pending_recovery > 0 ? "warning" : "default"}
              />
              <MetricTile
                label={t("queue.oldestQueued")}
                value={
                  queueQuery.data.health.oldest_queued_age_ms !== undefined
                    ? formatDuration(queueQuery.data.health.oldest_queued_age_ms)
                    : t("common.none")
                }
              />
              <MetricTile
                label={t("queue.stuckRuns")}
                value={formatNumber(queueQuery.data.health.stuck_runs)}
                tone={queueQuery.data.health.stuck_runs > 0 ? "warning" : "default"}
              />
              <MetricTile
                label={t("queue.tasks")}
                value={formatNumber(queueQuery.data.health.tasks.total)}
                hint={`${t("queue.ready")} ${formatNumber(queueQuery.data.health.tasks.ready)} · ${t("queue.running")} ${formatNumber(
                  queueQuery.data.health.tasks.running,
                )} · ${t("queue.blocked")} ${formatNumber(queueQuery.data.health.tasks.blocked)}`}
              />
              <MetricTile
                label={t("queue.loops")}
                value={t("overview.loopsSummary", {
                  active: queueQuery.data.health.loops.active,
                  paused: queueQuery.data.health.loops.paused,
                  draining: queueQuery.data.health.loops.draining,
                  stopped: queueQuery.data.health.loops.stopped,
                })}
              />
            </div>

            <div className="mt-2 overflow-auto focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus-ring"
              role="region" aria-label={t("queue.projects")} tabIndex={0}>
              <table data-slot="ops-table" aria-label={t("queue.projects")}>
                <caption className="sr-only">{t("queue.projects")}</caption>
                <thead>
                  <tr>
                    <th>{t("queue.project")}</th>
                    <th>{t("queue.loopState")}</th>
                    <th>{t("queue.readyTasks")}</th>
                    <th>{t("queue.runningTasks")}</th>
                    <th>{t("queue.blockedTasks")}</th>
                    <th>{t("queue.needsAttention")}</th>
                    <th>{t("queue.queuedCommands")}</th>
                    <th>{t("queue.activeCommands")}</th>
                    <th>{t("queue.activeRuns")}</th>
                    {loopRenderer ? <th>{t("common.actions")}</th> : null}
                  </tr>
                </thead>
                <tbody>
                  {queueQuery.data.projects.map((project) => (
                    <tr key={project.project_id}>
                      <td className="min-w-36 max-w-64 wrap-anywhere">
                        <div className="text-xs font-medium text-primary">{project.project_name}</div>
                        <div className="font-mono text-[10px] text-muted">{project.project_id}</div>
                      </td>
                      <td>
                        <StateBadge
                          state={project.loop_state}
                          label={t(`queue.loop.${project.loop_state}`)}
                        />
                        {project.loop_stop_reason || project.loop_stop_detail ? (
                          <div
                            data-testid="loop-stop-detail"
                            className="mt-0.5 max-w-xs wrap-anywhere text-xs text-muted"
                          >
                            {project.loop_stop_reason ? (
                              <span>
                                {t("queue.loopStopReason")}:{" "}
                                {loopStopReasonLabel(t, project.loop_stop_reason)}
                              </span>
                            ) : null}
                            {project.loop_stop_detail ? (
                              <span>
                                {project.loop_stop_reason ? " · " : null}
                                {project.loop_stop_detail}
                              </span>
                            ) : null}
                          </div>
                        ) : null}
                      </td>
                      <td>{formatNumber(project.ready_tasks)}</td>
                      <td>{formatNumber(project.running_tasks)}</td>
                      <td>{formatNumber(project.blocked_tasks)}</td>
                      <td>{formatNumber(project.needs_attention_tasks)}</td>
                      <td>{formatNumber(project.queued_commands)}</td>
                      <td>{formatNumber(project.active_commands)}</td>
                      <td>{formatNumber(project.active_runs)}</td>
                      {loopRenderer ? (
                        <td>
                          <OpsActionSlot
                            target={{
                              kind: "loop",
                              id: project.project_id,
                              name: project.project_name,
                              state: project.loop_state,
                              projectStatus: project.project_status,
                              revision: project.loop_revision,
                            }}
                            canMutate={permissions.canMutate}
                            renderAction={loopRenderer}
                          />
                        </td>
                      ) : null}
                    </tr>
                  ))}
                </tbody>
              </table>
              {queueQuery.data.projects.length === 0 ? (
                <EmptyState message={t("common.empty")} />
              ) : null}
            </div>
          </OpsPanel>
        ) : null}
      </ErrorStateBoundary>

      <OpsPanel
        data-testid="runs-panel"
        className="[&>[data-slot=panel-header]]:min-h-10"
        title={t("runs.title")}
        icon={<ListTree aria-hidden="true" />}
        bodyClassName="p-0"
        actions={
          <div className="grid items-center gap-2 md:grid-cols-[10rem_12rem]">
            <Select
              aria-label={t("runs.category")}
              className="w-40"
              value={category}
              onChange={(event) => setCategory(event.target.value as OpsRunCategory | "all")}
            >
              {CATEGORIES.map((value) => (
                <option key={value} value={value}>
                  {t(`runs.category.${value}`)}
                </option>
              ))}
            </Select>
            <Select
              aria-label={t("runs.projectFilter")}
              className="w-48"
              value={projectId}
              onChange={(event) => setProjectId(event.target.value)}
            >
              <option value="">{t("runs.projectAll")}</option>
              {projectId && !projects.some(project => project.project_id === projectId) && (
                <option value={projectId}>{projectId}</option>
              )}
              {projects.map((project) => (
                <option key={project.project_id} value={project.project_id}>
                  {project.project_name}
                </option>
              ))}
            </Select>
          </div>
        }
      >
        <div className="flex flex-wrap gap-2 border-b border-subtle p-2 text-xs">
          <StateBadge
            state="running"
            label={`${t("runs.active")} ${formatNumber(runs.summary?.active ?? 0)}`}
          />
          <StateBadge
            state="warning"
            label={`${t("runs.stuck")} ${formatNumber(runs.summary?.stuck ?? 0)}`}
          />
          <StateBadge
            state="warning"
            label={`${t("runs.awaitingReview")} ${formatNumber(runs.summary?.awaiting_review ?? 0)}`}
          />
          <StateBadge
            state="failed"
            label={`${t("runs.recentFailed")} ${formatNumber(runs.summary?.recent_failed ?? 0)}`}
          />
          <StateBadge
            state={runs.summary?.expired_leases ? "failed" : "normal"}
            label={`${t("runs.expiredLeases")} ${formatNumber(runs.summary?.expired_leases ?? 0)}`}
          />
        </div>
        {runs.stuckCriteria ? (
          <p className="m-0 border-b border-subtle px-2 py-1 text-[11px] text-muted">
            {t("runs.stuckCriteria")}: {runs.stuckCriteria}
          </p>
        ) : null}

        {runs.loading ? (
          <LoadingState label={t("runs.loading")} />
        ) : runs.error ? (
          <ErrorState
            message={localizedError(i18n, runs.error)}
            onRetry={() => void loadRuns(undefined, false)}
          />
        ) : runs.items.length === 0 ? (
          <EmptyState message={t("runs.empty")} />
        ) : (
          <div className="grid min-h-0 grid-cols-1 gap-2 p-2 2xl:grid-cols-[minmax(0,1fr)_24rem]">
            <div className="min-w-0 overflow-auto focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-focus-ring"
              role="region" aria-label={t("runs.title")} tabIndex={0}>
              <table data-slot="ops-table" aria-label={t("runs.title")}>
                <thead>
                  <tr>
                    <th>{t("runs.run")}</th>
                    <th>{t("runs.status")}</th>
                    <th>{t("runs.task")}</th>
                    <th>{t("runs.project")}</th>
                    <th>{t("runs.worker")}</th>
                    <th>{t("runs.attempt")}</th>
                    <th>{t("runs.lease")}</th>
                    <th>{t("runs.lastEvent")}</th>
                  </tr>
                </thead>
                <tbody>
                  {runs.items.map((run) => {
                    const selected = run.run_id === selectedRunId;
                    return (
                      <tr key={run.run_id} data-selected={selected ? "true" : "false"}>
                        <td>
                          <button
                            type="button"
                            aria-label={`${t("runs.showDetail")}: ${run.run_id}`}
                            aria-pressed={selected}
                            ref={selected ? selectedButton : undefined}
                            onClick={() => selected ? backButton.current?.focus() : setSelectedRunId(run.run_id)}
                            className="font-mono text-[11px] text-link hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                          >
                            {run.run_id.slice(0, 8)}…{run.run_id.slice(-4)}
                          </button>
                          <div className="font-mono text-[10px] text-muted">{run.run_id}</div>
                        </td>
                        <td>
                          <div className="flex flex-wrap gap-1">
                            <StateBadge
                              state={run.status}
                              label={statusLabel(t, run.status)}
                            />
                            {run.stuck ? (
                              <StateBadge state="warning" label={t("runs.stuck")} />
                            ) : null}
                            {run.awaiting_review ? (
                              <StateBadge state="warning" label={t("runs.awaitingReview")} />
                            ) : null}
                          </div>
                        </td>
                        <td>
                          <div className="max-w-56 truncate text-xs">{run.task_title}</div>
                          <div className="font-mono text-[10px] text-muted">{run.task_id}</div>
                        </td>
                        <td>
                          <div className="max-w-40 truncate text-xs">{run.project_name}</div>
                          <div className="font-mono text-[10px] text-muted">{run.project_id}</div>
                        </td>
                        <td>
                          {run.worker_name ?? t("common.none")}
                          {run.worker_heartbeat_age_ms !== undefined ? (
                            <div className="text-[10px] text-muted">
                              {formatDuration(run.worker_heartbeat_age_ms)}
                            </div>
                          ) : null}
                        </td>
                        <td className="font-mono text-[11px]">{formatNumber(run.attempt_number)}</td>
                        <td className="whitespace-nowrap">
                          {run.lease_id ? (
                            <>
                              <span className="font-mono text-[11px]">{run.lease_id.slice(0, 8)}…</span>
                              {run.lease_expired ? (
                                <div>
                                  <StateBadge state="failed" label={t("runs.leaseExpired")} />
                                </div>
                              ) : run.lease_expires_at ? (
                                <div className="text-[10px] text-muted">
                                  {formatDateTime(run.lease_expires_at)}
                                </div>
                              ) : null}
                            </>
                          ) : (
                            t("common.none")
                          )}
                        </td>
                        <td>
                          <div className="text-xs">{run.last_event_type ?? t("common.none")}</div>
                          {run.last_event_at ? (
                            <div className="text-[10px] text-muted">
                              {formatDateTime(run.last_event_at)}
                            </div>
                          ) : null}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              <div className="flex items-center justify-between gap-2 pt-2 text-xs text-muted">
                <span>{runs.hasMore ? "" : t("runs.noMore")}</span>
                {runs.hasMore && runs.nextCursor ? (
                  <Button
                    variant="secondary"
                    size="xs"
                    disabled={runs.loadingMore}
                    onClick={() => void loadRuns(runs.nextCursor, true)}
                  >
                    {runs.loadingMore ? t("common.loadingMore") : t("runs.loadMore")}
                  </Button>
                ) : null}
              </div>
            </div>

            <aside
              aria-label={t("runs.detailTitle")}
              className="min-w-0 self-start rounded-sm border border-subtle bg-panel p-2"
            >
              {selectedRun ? (
                <Button ref={backButton} variant="secondary" size="xs" className="mb-2"
                  onClick={() => selectedButton.current?.focus()}>
                  {t("runs.backToList")}
                </Button>
              ) : null}
              <div className="mb-1 flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-[11px] font-semibold uppercase tracking-wide text-secondary">
                  {t("runs.detailTitle")}
                </h2>
                {selectedRun ? (
                  <OpsActionSlot
                    key={JSON.stringify([selectedRun.run_id, selectedRun.status, selectedRun.stuck,
                      selectedRun.lease_id, selectedRun.lease_expired, permissions.canMutate])}
                    target={{
                      kind: "run",
                      id: selectedRun.run_id,
                      status: selectedRun.status,
                      stuck: selectedRun.stuck,
                      taskTitle: selectedRun.task_title,
                      ...(selectedRun.lease_id ? { leaseId: selectedRun.lease_id } : {}),
                      leaseExpired: selectedRun.lease_expired,
                    }}
                    canMutate={permissions.canMutate}
                    renderAction={renderAction}
                  />
                ) : null}
              </div>
              {selectedRun ? (
                <RunDetail run={selectedRun} />
              ) : (
                <p className="m-0 text-xs text-muted">{t("runs.detailEmpty")}</p>
              )}
            </aside>
          </div>
        )}
      </OpsPanel>
    </div>
  );
}

function RunDetail({ run }: { run: OpsRunView }) {
  const i18n = useOpsI18n();
  const { t, formatDateTime, formatDuration, formatNumber } = i18n;
  return (
    <div data-testid="run-detail">
      <dl className="m-0">
        <KeyValue label={t("runs.run")} mono>
          {run.run_id}
        </KeyValue>
        <KeyValue label={t("runs.status")}>
          <StateBadge state={run.status} label={statusLabel(t, run.status)} />
        </KeyValue>
        <KeyValue label={t("runs.task")}>{run.task_title}</KeyValue>
        <KeyValue label={t("runs.project")}>{run.project_name}</KeyValue>
        <KeyValue label={t("runs.attempt")}>{formatNumber(run.attempt_number)}</KeyValue>
        <KeyValue label={t("runs.worker")}>
          {run.worker_name ?? t("common.none")}
          {run.worker_id ? (
            <div className="font-mono text-[10px] text-muted">{run.worker_id}</div>
          ) : null}
        </KeyValue>
        <KeyValue label={t("runs.workerHeartbeat")}>
          {formatDuration(run.worker_heartbeat_age_ms)}
        </KeyValue>
        <KeyValue label={t("runs.lease")} mono>
          {run.lease_id ?? t("common.none")}
        </KeyValue>
        <KeyValue label={t("runs.leaseAge")}>{formatDuration(run.lease_age_ms)}</KeyValue>
        <KeyValue label={t("runs.leaseExpires")}>
          {run.lease_expires_at ? formatDateTime(run.lease_expires_at) : t("common.none")}
        </KeyValue>
        <KeyValue label={t("runs.failureClass")}>
          {run.failure_class ?? t("common.none")}
        </KeyValue>
        <KeyValue label={t("runs.failureReason")}>
          {run.failure_reason ?? t("common.none")}
        </KeyValue>
        <KeyValue label={t("runs.created")}>{formatDateTime(run.created_at)}</KeyValue>
        <KeyValue label={t("runs.started")}>
          {run.started_at ? formatDateTime(run.started_at) : t("common.none")}
        </KeyValue>
        <KeyValue label={t("runs.finished")}>
          {run.finished_at ? formatDateTime(run.finished_at) : t("common.none")}
        </KeyValue>
        <KeyValue label={t("runs.lastEvent")}>
          {run.last_event_type ?? t("common.none")}
        </KeyValue>
        <KeyValue label={t("runs.evidenceSummary")}>
          {run.last_event_summary ?? t("common.none")}
        </KeyValue>
      </dl>
    </div>
  );
}

function ErrorStateBoundary({
  loading,
  error,
  onRetry,
  loadingLabel,
  children,
}: {
  loading: boolean;
  error: unknown;
  onRetry: () => void;
  loadingLabel: string;
  children: React.ReactNode;
}) {
  const i18n = useOpsI18n();
  if (loading) return <LoadingState label={loadingLabel} />;
  if (error) return <ErrorState message={localizedError(i18n, error)} onRetry={onRetry} />;
  return <>{children}</>;
}
