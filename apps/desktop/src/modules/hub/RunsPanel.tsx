import * as React from "react";
import { Activity, ArrowRight, RefreshCw } from "lucide-react";
import { Badge, Button, Input, Select } from "@atrium/ui";
import type { HubPermissions } from "./permissions";
import { isNetworkError, isRevokedError, isUnavailableError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type {
  HubApi,
  RunDetailView,
  RunEventView,
  RunStatus,
  RunView,
} from "./types";

const RUN_STATUSES: RunStatus[] = [
  "starting",
  "running",
  "waiting_for_approval",
  "succeeded",
  "failed",
  "cancelled",
];

export interface RunsPanelProps {
  api: HubApi;
  projectId: string;
  permissions: HubPermissions;
  onSelectTask: (taskId: string) => void;
}

const runStatusTone: Record<RunStatus, "neutral" | "info" | "warning" | "success" | "danger"> = {
  starting: "info",
  running: "info",
  waiting_for_approval: "warning",
  succeeded: "success",
  failed: "danger",
  cancelled: "neutral",
};

function formatDuration(startedAt?: string, finishedAt?: string): number | null {
  if (!startedAt || !finishedAt) return null;
  const start = Date.parse(startedAt);
  const end = Date.parse(finishedAt);
  if (Number.isNaN(start) || Number.isNaN(end) || end < start) return null;
  return end - start;
}

export function RunsPanel({ api, projectId, permissions, onSelectTask }: RunsPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [runs, setRuns] = React.useState<RunView[]>([]);
  const [nextCursor, setNextCursor] = React.useState<string | undefined>(undefined);
  const [hasMore, setHasMore] = React.useState(false);
  const [loading, setLoading] = React.useState(true);
  const [loadingMore, setLoadingMore] = React.useState(false);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [statusFilter, setStatusFilter] = React.useState("");
  const [taskFilter, setTaskFilter] = React.useState("");
  const [appliedStatus, setAppliedStatus] = React.useState("");
  const [appliedTask, setAppliedTask] = React.useState("");

  const [selectedRunId, setSelectedRunId] = React.useState<string | undefined>(undefined);
  const [runDetail, setRunDetail] = React.useState<RunDetailView | null>(null);
  const [runEvents, setRunEvents] = React.useState<RunEventView[]>([]);
  const [detailLoading, setDetailLoading] = React.useState(false);
  const [detailError, setDetailError] = React.useState<unknown>(null);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .listProjectRuns(projectId, {
        limit: 50,
        ...(appliedStatus ? { status: [appliedStatus as RunStatus] } : {}),
        ...(appliedTask.trim() ? { task_id: appliedTask.trim() } : {}),
      })
      .then((page) => {
        if (cancelled) return;
        setRuns(page.items ?? []);
        setNextCursor(page.next_cursor);
        setHasMore(Boolean(page.has_more));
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
  }, [api, projectId, appliedStatus, appliedTask, reloadKey]);

  React.useEffect(() => {
    setRuns([]);
    setSelectedRunId(undefined);
    setRunDetail(null);
    setRunEvents([]);
    setDetailError(null);
  }, [projectId]);

  React.useEffect(() => {
    if (!selectedRunId) {
      setRunDetail(null);
      setRunEvents([]);
      setDetailError(null);
      return;
    }
    let cancelled = false;
    setDetailLoading(true);
    setDetailError(null);
    Promise.all([api.getRunDetail(selectedRunId), api.listRunEvents(selectedRunId)])
      .then(([detail, events]) => {
        if (cancelled) return;
        setRunDetail(detail);
        setRunEvents(events);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setDetailError(caught);
      })
      .finally(() => {
        if (!cancelled) setDetailLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, selectedRunId]);

  const applyFilters = () => {
    setAppliedStatus(statusFilter);
    setAppliedTask(taskFilter);
    setReloadKey((key) => key + 1);
  };

  const clearFilters = () => {
    setStatusFilter("");
    setTaskFilter("");
    setAppliedStatus("");
    setAppliedTask("");
    setReloadKey((key) => key + 1);
  };

  const loadMore = () => {
    if (!nextCursor || loadingMore) return;
    setLoadingMore(true);
    api
      .listProjectRuns(projectId, {
        limit: 50,
        cursor: nextCursor,
        ...(appliedStatus ? { status: [appliedStatus as RunStatus] } : {}),
        ...(appliedTask.trim() ? { task_id: appliedTask.trim() } : {}),
      })
      .then((page) => {
        setRuns((previous) => {
          const seen = new Set(previous.map((run) => run.id));
          return [...previous, ...(page.items ?? []).filter((run) => !seen.has(run.id))];
        });
        setNextCursor(page.next_cursor);
        setHasMore(Boolean(page.has_more));
      })
      .catch((caught: unknown) => setError(caught))
      .finally(() => setLoadingMore(false));
  };

  const unavailable = error !== null && isUnavailableError(error);

  return (
    <section
      data-hub-view="runs"
      aria-label={t("runs.title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-canvas"
    >
      <div className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
        <Activity className="size-3.5 text-muted" aria-hidden="true" />
        <h2 className="text-sm font-semibold text-primary">{t("runs.title")}</h2>
        <Badge variant="outline" data-runs-count={runs.length}>
          {i18n.formatNumber(runs.length)}
        </Badge>
        <Button
          variant="ghost"
          size="xs"
          className="ml-auto"
          onClick={() => setReloadKey((key) => key + 1)}
          disabled={loading}
        >
          <RefreshCw className="size-3" aria-hidden="true" />
          {t("common.refresh")}
        </Button>
      </div>
      <form
        aria-label={t("runs.title")}
        className="flex flex-wrap items-end gap-2 border-b border-subtle bg-panel px-2 py-1.5"
        onSubmit={(event) => {
          event.preventDefault();
          applyFilters();
        }}
      >
        <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-runs-filter-status">
          {t("runs.filterStatus")}
          <Select
            id="hub-runs-filter-status"
            value={statusFilter}
            onChange={(event) => setStatusFilter(event.target.value)}
            wrapperClassName="w-40"
          >
            <option value="">{t("runs.filterAllStatuses")}</option>
            {RUN_STATUSES.map((status) => (
              <option key={status} value={status}>
                {t(`status.${status}`)}
              </option>
            ))}
          </Select>
        </label>
        <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-runs-filter-task">
          {t("runs.filterTask")}
          <Input
            id="hub-runs-filter-task"
            value={taskFilter}
            onChange={(event) => setTaskFilter(event.target.value)}
            className="w-64"
          />
        </label>
        <Button type="submit" variant="secondary" size="xs" data-runs-apply="true">
          {t("runs.applyFilters")}
        </Button>
        <Button type="button" variant="ghost" size="xs" onClick={clearFilters}>
          {t("runs.clearFilters")}
        </Button>
      </form>

      <div className="grid min-h-0 flex-1 gap-2 overflow-auto p-2 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)]">
        <div className="grid content-start gap-2">
          {loading && runs.length === 0 ? (
            <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
              {t("runs.loadingList")}
            </p>
          ) : null}
          {unavailable ? (
            <p
              role="status"
              data-hub-state="unavailable"
              className="rounded-md border border-warning-border bg-warning-bg p-3 text-xs text-warning"
            >
              {t("runs.unavailable")}
            </p>
          ) : null}
          {error && !unavailable ? (
            <div
              role="alert"
              data-hub-state={
                isRevokedError(error) ? "revoked" : isNetworkError(error) ? "offline" : "error"
              }
              className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
            >
              <span>
                {t("runs.listError")} {localizedError(i18n, error)}
              </span>
              <Button variant="secondary" size="xs" onClick={() => setReloadKey((key) => key + 1)}>
                {t("common.retry")}
              </Button>
            </div>
          ) : null}
          {!loading && !error && runs.length === 0 ? (
            <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
              {t("runs.empty")}
            </p>
          ) : null}
          {runs.length > 0 ? (
            <ul className="grid gap-1.5" role="list" aria-label={t("runs.title")}>
              {runs.map((run) => (
                <li key={run.id} data-run-id={run.id}>
                  <div
                    className={`grid gap-1 rounded-md border p-2 text-xs ${
                      selectedRunId === run.id
                        ? "border-brand bg-selected"
                        : "border-subtle bg-panel"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => setSelectedRunId(run.id)}
                      aria-pressed={selectedRunId === run.id}
                      className="grid gap-1 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    >
                      <span className="flex flex-wrap items-center gap-1.5">
                        <span className="font-medium text-primary">
                          {t("runs.attempt", { number: run.attempt_number })}
                        </span>
                        <Badge variant={runStatusTone[run.status]}>
                          {t(`status.${run.status}`)}
                        </Badge>
                        <span className="text-muted">{i18n.formatDate(run.created_at)}</span>
                      </span>
                      <span className="text-[11px] text-muted">
                        {t("runs.taskLabel", { id: run.task_id })}
                        {run.worker_id ? ` · ${run.worker_id}` : ""}
                        {run.branch_name ? ` · ${run.branch_name}` : ""}
                      </span>
                    </button>
                    <div>
                      <Button
                        variant="ghost"
                        size="xs"
                        data-run-open-task={run.task_id}
                        onClick={() => onSelectTask(run.task_id)}
                      >
                        <ArrowRight className="size-3" aria-hidden="true" />
                        {t("runs.openTask")}
                      </Button>
                    </div>
                  </div>
                </li>
              ))}
            </ul>
          ) : null}
          {hasMore && nextCursor ? (
            <div>
              <Button
                variant="secondary"
                size="sm"
                onClick={loadMore}
                disabled={loadingMore}
                className="motion-reduce:transition-none"
              >
                {loadingMore ? t("board.loadingMore") : t("runs.loadMore")}
              </Button>
            </div>
          ) : null}
        </div>

        <div className="grid content-start gap-2" data-runs-detail="true">
          {!selectedRunId ? (
            <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
              {t("runs.noRunSelected")}
            </p>
          ) : (
            <section
              aria-label={t("runs.detailTitle")}
              className="grid gap-2 rounded-md border border-subtle bg-panel p-3 text-xs"
            >
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
                  {t("runs.detailTitle")}
                </h3>
                {detailLoading ? (
                  <span role="status" className="text-muted">
                    {t("runs.loading")}
                  </span>
                ) : null}
              </div>
              {detailError ? (
                <p
                  role="alert"
                  data-hub-state={
                    isRevokedError(detailError)
                      ? "revoked"
                      : isNetworkError(detailError)
                        ? "offline"
                        : "error"
                  }
                  className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-danger"
                >
                  {t("runs.error")} {localizedError(i18n, detailError)}
                </p>
              ) : null}
              {runDetail ? (
                <RunDetailContent
                  detail={runDetail}
                  events={runEvents}
                  permissions={permissions}
                  onSelectTask={onSelectTask}
                />
              ) : null}
            </section>
          )}
        </div>
      </div>
    </section>
  );
}

function RunDetailContent({
  detail,
  events,
  permissions,
  onSelectTask,
}: {
  detail: RunDetailView;
  events: RunEventView[];
  permissions: HubPermissions;
  onSelectTask: (taskId: string) => void;
}) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const { run, evidence } = detail;
  const usage = evidence.usage ?? run.usage;
  const durationMs = formatDuration(run.started_at, run.finished_at);
  const review = evidence.review;

  return (
    <div className="grid gap-3">
      <div className="grid gap-1.5 sm:grid-cols-2">
        <Meta label={t("task.field.status")} value={t(`status.${run.status}`)} />
        <Meta label={t("runs.worker")} value={run.worker_id ?? t("runs.unassigned")} />
        <Meta label={t("runs.started")} value={i18n.formatDate(run.started_at ?? run.created_at)} />
        <Meta label={t("runs.finished")} value={i18n.formatDate(run.finished_at)} />
        {durationMs !== null ? (
          <Meta
            label={t("runs.duration", { ms: durationMs })}
            value={`${i18n.formatNumber(durationMs)} ms`}
          />
        ) : null}
        <Meta label={t("runs.branch")} value={evidence.branch_name ?? run.branch_name ?? "—"} />
        <Meta label={t("runs.baseCommit")} value={evidence.base_commit ?? run.base_commit ?? "—"} />
        <Meta label={t("runs.headCommit")} value={evidence.head_commit ?? run.head_commit ?? "—"} />
        {evidence.merge_commit ?? run.merge_commit ? (
          <Meta
            label={t("runs.mergeCommit")}
            value={evidence.merge_commit ?? run.merge_commit ?? "—"}
          />
        ) : null}
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Button
          variant="secondary"
          size="xs"
          onClick={() => onSelectTask(run.task_id)}
          data-run-detail-open-task="true"
        >
          <ArrowRight className="size-3" aria-hidden="true" />
          {t("runs.openTask")}
        </Button>
        <span className="font-mono text-[10px] text-muted">{run.id}</span>
      </div>

      {evidence.failure ? (
        <div
          data-run-failure={evidence.failure.class}
          className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-danger"
        >
          <span className="font-semibold">
            {t("runs.failure")}:{" "}
            {evidence.failure.class === "infrastructure"
              ? t("runs.failureInfra")
              : t("runs.failureTask")}
          </span>{" "}
          <span className="font-mono">{evidence.failure.reason}</span>
          {evidence.failure.message ? <p>{evidence.failure.message}</p> : null}
        </div>
      ) : null}

      {evidence.summary ? (
        <div data-run-summary="agent">
          <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.summary")}</h4>
          <p className="whitespace-pre-wrap text-xs text-primary">{evidence.summary}</p>
        </div>
      ) : null}
      {evidence.reviewer_summary ? (
        <div data-run-summary="reviewer">
          <h4 className="mb-1 text-xs font-semibold text-secondary">
            {t("runs.reviewerSummary")}
          </h4>
          <p className="whitespace-pre-wrap text-xs text-primary">
            {evidence.reviewer_summary}
          </p>
        </div>
      ) : null}
      {evidence.prompt ? (
        <div data-run-prompt-evidence="true">
          <h4 className="mb-1 text-xs font-semibold text-secondary">
            {t("runs.promptEvidence")}
          </h4>
          {evidence.prompt.agent_prompt_excerpt ? (
            <div data-run-prompt="agent">
              <h5 className="text-[10px] uppercase tracking-wide text-muted">
                {t("runs.agentPrompt")}
              </h5>
              <pre className="max-h-40 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-[11px] text-primary">
                {evidence.prompt.agent_prompt_excerpt}
              </pre>
            </div>
          ) : null}
          {evidence.prompt.reviewer_prompt_excerpt ? (
            <div data-run-prompt="reviewer">
              <h5 className="text-[10px] uppercase tracking-wide text-muted">
                {t("runs.reviewerPrompt")}
              </h5>
              <pre className="max-h-40 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-[11px] text-primary">
                {evidence.prompt.reviewer_prompt_excerpt}
              </pre>
            </div>
          ) : null}
          {[
            ...evidence.prompt.agent_citations,
            ...evidence.prompt.reviewer_citations,
          ].length > 0 ? (
            <div data-run-citations="true">
              <h5 className="text-[10px] uppercase tracking-wide text-muted">
                {t("runs.knowledgeCitations")}
              </h5>
              <ul className="list-disc pl-4 text-[11px] text-primary">
                {[
                  ...evidence.prompt.agent_citations,
                  ...evidence.prompt.reviewer_citations,
                ].map((citation) => (
                  <li key={`${citation.marker}-${citation.document_id}`}>
                    <span className="font-mono">{citation.marker}</span> {citation.title}
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
        </div>
      ) : null}
      {evidence.diff_stat ? (
        <div>
          <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.diffStat")}</h4>
          <pre className="max-h-40 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-[11px] text-primary">
            {evidence.diff_stat}
          </pre>
        </div>
      ) : null}
      {evidence.changed_files.length > 0 ? (
        <div>
          <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.changedFiles")}</h4>
          <ul className="list-disc pl-4 font-mono text-[11px] text-primary">
            {evidence.changed_files.map((file) => (
              <li key={file} className="break-all">
                {file}
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      {evidence.verify ? (
        <div data-verify-result={evidence.verify.passed ? "passed" : "failed"}>
          <div className="mb-1 flex flex-wrap items-center gap-1.5">
            <h4 className="text-xs font-semibold text-secondary">{t("runs.verify")}</h4>
            <Badge variant={evidence.verify.passed ? "success" : "danger"}>
              {evidence.verify.passed ? t("runs.verifyPassed") : t("runs.verifyFailed")}
            </Badge>
            {evidence.verify.exit_code !== undefined ? (
              <Badge variant="outline">
                {t("runs.exitCode", { code: evidence.verify.exit_code })}
              </Badge>
            ) : null}
          </div>
          {evidence.verify.command ? (
            <p className="font-mono text-[11px] text-secondary">{evidence.verify.command}</p>
          ) : null}
          <h5 className="mt-1 text-[10px] uppercase tracking-wide text-muted">
            {t("runs.verifyOutput")}
          </h5>
          <pre className="max-h-48 overflow-auto rounded-sm border border-subtle bg-canvas p-2 font-mono text-[11px] text-primary">
            {evidence.verify.output ?? "—"}
          </pre>
        </div>
      ) : null}

      <div className="grid gap-2 sm:grid-cols-2">
        <div className="rounded-sm border border-subtle bg-panel-raised p-2">
          <h4 className="mb-1 text-xs font-semibold text-secondary">{t("runs.usage")}</h4>
          <dl className="grid grid-cols-2 gap-1">
            <dt className="text-muted">{t("runs.tokensIn")}</dt>
            <dd className="text-right text-primary">
              {i18n.formatNumber(usage?.input_tokens ?? 0)}
            </dd>
            <dt className="text-muted">{t("runs.tokensOut")}</dt>
            <dd className="text-right text-primary">
              {i18n.formatNumber(usage?.output_tokens ?? 0)}
            </dd>
            <dt className="text-muted">{t("runs.cost")}</dt>
            <dd className="text-right text-primary">{i18n.formatCost(usage?.cost_micros ?? 0)}</dd>
          </dl>
        </div>
        <div className="rounded-sm border border-subtle bg-panel-raised p-2">
          <h4 className="mb-1 text-xs font-semibold text-secondary">
            {t("task.section.artifacts")}
          </h4>
          {evidence.artifacts.length === 0 ? (
            <p className="text-muted">{t("task.noArtifacts")}</p>
          ) : (
            <ul className="grid gap-1">
              {evidence.artifacts.map((artifact) => (
                <li key={artifact.id} data-artifact-id={artifact.id} className="break-all">
                  <span className="text-primary">{artifact.filename}</span>{" "}
                  <span className="text-muted">
                    {artifact.mime} · {i18n.formatNumber(artifact.size_bytes)} B
                  </span>
                  <div className="font-mono text-[10px] text-muted">{artifact.sha256}</div>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      {review ? (
        <div className="rounded-sm border border-subtle bg-panel-raised p-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <h4 className="text-xs font-semibold text-secondary">{t("task.section.review")}</h4>
            {review.awaiting_human ? (
              <Badge variant="warning">{t("review.awaiting")}</Badge>
            ) : review.reviewer_verdict ? (
              <Badge variant="outline">{t("review.agentVerdict")}</Badge>
            ) : null}
          </div>
          {review.reviewer_feedback ? (
            <p className="mt-1 whitespace-pre-wrap break-words text-secondary">
              {review.reviewer_feedback}
            </p>
          ) : null}
        </div>
      ) : null}

      {permissions.authenticated ? (
        <div>
          <h4 className="mb-1 text-xs font-semibold text-secondary">
            {t("runs.events")} ({i18n.formatNumber(events.length)})
          </h4>
          {events.length === 0 ? (
            <p className="text-muted">{t("runs.noEvents")}</p>
          ) : (
            <ul className="grid gap-1" data-run-events="true">
              {events.map((event) => (
                <li
                  key={event.id}
                  className="flex flex-wrap items-center gap-1.5 rounded-sm border border-subtle bg-canvas px-2 py-1"
                >
                  <span className="font-mono text-[10px] text-muted">#{event.seq}</span>
                  <span className="font-medium text-primary">{event.type}</span>
                  <span className="text-muted">{i18n.formatDate(event.occurred_at)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : null}
    </div>
  );
}

function Meta({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-[10px] uppercase tracking-wide text-muted">{label}</dt>
      <dd className="break-words text-primary">{value}</dd>
    </div>
  );
}


