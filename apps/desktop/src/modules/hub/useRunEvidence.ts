import { replaceEqualDeep, skipToken, useQuery, useQueryClient } from "@tanstack/react-query";
import { observedRunRevision, queryKeys, type PendingRun } from "../../lib/events/reconcile";
import { HubApiError, type HubApi, type RunDetailView, type RunEventView, type RunView } from "./types";

function matchesRun(row: { run_id?: string; project_id: string; task_id?: string }, run: RunView) {
  return row.run_id === run.id && row.project_id === run.project_id &&
    (row.task_id === undefined || row.task_id === run.task_id);
}

function matchesDetail(detail: RunDetailView, run: RunView) {
  const decision = detail.evidence.review?.latest_decision;
  return detail.run.id === run.id && detail.run.project_id === run.project_id &&
    detail.run.task_id === run.task_id && detail.evidence.task_id === run.task_id &&
    Number.isSafeInteger(detail.run.revision) && detail.run.revision > 0 &&
    matchesRun(detail.evidence, run) && detail.evidence.artifacts.every(item => matchesRun(item, run)) &&
    (!decision || (decision.task_id === run.task_id && decision.run_id === run.id));
}

function reconcileDetail(previous: unknown, next: unknown): unknown {
  if (observedRunRevision(previous) > observedRunRevision(next)) return previous;
  return replaceEqualDeep(previous, next);
}

function invalidRun() {
  return new HubApiError(502, { code: "invalid_server_response", message: "Run identity mismatch." });
}

export function checkRunList(items: RunView[], projectId: string, taskId?: string) {
  if (!Array.isArray(items) || new Set(items.map(row => row?.id)).size !== items.length ||
      items.some(row => row?.project_id !== projectId ||
      typeof row.id !== "string" || !row.id.trim() || typeof row.task_id !== "string" || !row.task_id.trim() ||
      (row.agent_released_at != null && (typeof row.agent_released_at !== "string" ||
        !Number.isFinite(Date.parse(row.agent_released_at)))) ||
      (taskId !== undefined && taskId !== row.task_id) || !Number.isSafeInteger(row.revision) || row.revision <= 0)) {
    throw invalidRun();
  }
  return items;
}

/** Both Hub surfaces observe the same authorized REST snapshots. An event
 * invalidates these queries; its payload cannot grant access to evidence. */
export function useRunEvidence(api: HubApi, run: RunView | undefined) {
  const client = useQueryClient();
  const meta = { taskId: run?.task_id, projectId: run?.project_id };
  const detail = useQuery<RunDetailView | PendingRun>({
    queryKey: queryKeys.runEvidence(run?.id ?? ""),
    meta,
    structuralSharing: reconcileDetail,
    queryFn: !run ? skipToken : async () => {
      const data = await api.getRunDetail(run.id);
      if (!matchesDetail(data, run)) throw invalidRun();
      return data;
    },
    retry: false,
  });
  const history = useQuery({
    queryKey: queryKeys.runEvents(run?.id ?? ""),
    meta,
    queryFn: !run ? skipToken : async () => {
      const data = await api.listRunEvents(run.id);
      if (!Array.isArray(data) || !data.every(event => typeof event?.id === "string" && !!event.id.trim() &&
          Number.isSafeInteger(event.seq) && event.seq > 0 && matchesRun(event, run)) ||
          new Set(data.map(event => event.id)).size !== data.length ||
          new Set(data.map(event => event.seq)).size !== data.length) throw invalidRun();
      return data;
    },
    retry: false,
  });
  const current = detail.data && "run" in detail.data ? detail.data : null;
  const mismatch = run && ((detail.data && (!current || !matchesDetail(current, run) ||
    current.run.revision < run.revision)) ||
    history.data?.some(event => !matchesRun(event, run)));
  const runLoading = Boolean(run) && (detail.isFetching || history.isFetching);
  const runError = detail.error ?? history.error ?? (mismatch && !runLoading ? invalidRun() : null);
  // Only an initial read or a real state transition makes a previously
  // verified action unavailable. Progress messages can arrive continuously.
  const runDetail = run && !runError && !mismatch && history.isSuccess ? current : null;
  const runEvents = runDetail ? history.data ?? [] : [];

  // Escalation badges on previously selected runs use only the matching
  // cached history. Removing a query also removes the associated badge data.
  const eventsFor = (row: RunView) => {
    if (row.id === run?.id) return runEvents;
    const saved = client.getQueryState<RunEventView[]>(queryKeys.runEvents(row.id));
    const snapshot = client.getQueryState<RunDetailView | PendingRun>(queryKeys.runEvidence(row.id));
    if (saved?.status !== "success" || saved.isInvalidated ||
        snapshot?.status !== "success" || snapshot.isInvalidated || !snapshot.data ||
        !("run" in snapshot.data) || !matchesDetail(snapshot.data, row) ||
        snapshot.data.run.revision < row.revision) return undefined;
    return saved.data?.every(event => matchesRun(event, row)) ? saved.data : undefined;
  };
  const refreshRun = () => {
    if (!run) return;
    void detail.refetch();
    void history.refetch();
  };
  return { runDetail, runEvents, runError, runLoading, eventsFor, refreshRun };
}
