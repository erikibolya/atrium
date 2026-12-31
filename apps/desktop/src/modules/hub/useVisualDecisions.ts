import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { useQueryClient, type QueryKey } from "@tanstack/react-query";
import { isUuidV7 } from "@atrium/annotations";
import { z } from "zod";
import type { AtriumApiClient } from "../../lib/api/client";
import { observedTaskRevision, queryKeys, taskRemoved, taskSnapshotPending } from "../../lib/events/reconcile";
import { isActionDenied, requireResponseMatch } from "./errors";
import { derivePermissions, type HubPermissions } from "./permissions";
import type { HubApi, ProjectView, RunView, SessionView, TaskView } from "./types";

const confirmation = z.object({
  acknowledgement_only: z.literal(true),
  confirmation: z.object({
    acknowledgement_only: z.literal(true),
    round_id: z.string(), project_id: z.string(), task_id: z.string(), actor_account_id: z.string(),
    created_at: z.iso.datetime({ offset: true }),
    // The server can redact the note or return the actor's original acknowledgement.
    note: z.string().max(2000).refine(text => Array.from(text).length <= 1000).optional(),
  }),
});
const stopped = z.object({
  replayed: z.literal(false), cancelled_run_count: z.uint32(), cancelled_command_count: z.uint32(),
  task: z.object({ id: z.string(), project_id: z.string(), kind: z.string(),
    status: z.literal("cancelled"), revision: z.int().positive() }),
});

type Decision = { kind: "stop"; reason: string } | { kind: "confirm"; roundId: string; note?: string };
type Result = { scope: string; pending?: boolean; error?: unknown; done?: Decision["kind"]; roundId?: string; refresh: number };

export function useVisualDecisions(api: HubApi, client: AtriumApiClient | undefined, permissions: HubPermissions,
  account: string | undefined, projectId: string, taskId: string, task: TaskView | null, runs: RunView[]) {
  const cache = useQueryClient();
  const grant = permissions.visual;
  const authorized = permissions.authenticated && !permissions.readOnlyProject &&
    grant?.accountId === account && grant?.projectId === projectId && isUuidV7(taskId);
  // Neither media nor drafts survive replacement of a transport, query client or grant.
  const scope = useMemo(() => crypto.randomUUID(),
    [api, client, cache, account, projectId, taskId, grant?.scopeKey, authorized, grant?.stop, grant?.confirm]);
  const current = useRef<string | null>(null);
  useLayoutEffect(() => {
    current.current = scope;
    return () => { current.current = null; };
  }, [scope]);
  const sending = useRef<string | null>(null);
  const [state, setState] = useState<Result>();
  const result = state?.scope === scope ? state : undefined;
  const refresh = result?.refresh ?? 0;
  const access = cache.getQueryCache().find({ queryKey: queryKeys.access, exact: true });
  const observed = cache.getQueryCache().find({ queryKey: queryKeys.task(taskId), exact: true });
  const owned = () => current.current === scope &&
    cache.getQueryCache().find({ queryKey: queryKeys.access, exact: true }) === access &&
    cache.getQueryCache().find({ queryKey: queryKeys.task(taskId), exact: true }) === observed &&
    !taskRemoved(cache, projectId, taskId);
  function currentGrant() {
    // Cache updates can precede React's next render (including a permission downgrade).
    if (!access) return grant;
    const project = cache.getQueryData<ProjectView[]>(queryKeys.projects)?.find(p => p.id === projectId);
    if (!project || access.state.status !== "success" || access.state.isInvalidated) return;
    return derivePermissions(cache.getQueryData<SessionView>(queryKeys.access), project).visual;
  }
  const ready = authorized && !result?.pending && !isActionDenied(result?.error);

  async function submit(action: Decision) {
    requireResponseMatch(!!task && !!grant && ready && sending.current !== scope && owned() &&
      currentGrant()?.scopeKey === grant.scopeKey && (action.kind === "stop" ? grant.stop : grant.confirm));
    sending.current = scope;
    setState({ scope, pending: true, refresh });
    let failure: unknown;
    try {
      requireResponseMatch(observed?.state.data === task && !taskSnapshotPending(task) &&
        observedTaskRevision(cache, projectId, taskId) === task.revision &&
        [queryKeys.task(taskId), queryKeys.taskFeedback(taskId), queryKeys.taskRuns(taskId)].every(key => {
          const state = cache.getQueryState(key);
          return state?.status === "success" && !state.isInvalidated && state.fetchStatus === "idle";
        }));
      if (action.kind === "stop") {
        const reply = stopped.safeParse(await api.stopTask(taskId, {
          expected_revision: task.revision, reason: action.reason,
        }));
        // Only open tasks can be submitted. With If-Match, replay of an already
        // cancelled revision cannot be the receipt for this transition.
        requireResponseMatch(reply.success && reply.data.task.id === taskId &&
          reply.data.task.project_id === projectId && reply.data.task.kind === task.kind &&
          reply.data.task.revision === task.revision + 1);
      } else {
        const reply = confirmation.safeParse(await api.confirmProof(taskId, {
          round_id: action.roundId, ...(action.note && { note: action.note }),
        }));
        const receipt = reply.data?.confirmation;
        requireResponseMatch(receipt?.round_id === action.roundId && receipt.project_id === projectId &&
          receipt.task_id === taskId && receipt.actor_account_id === account);
      }
    } catch (error) {
      failure = error ?? new Error();
      throw error;
    } finally {
      if (sending.current === scope) sending.current = null;
      if (owned() && currentGrant()?.scopeKey === grant.scopeKey) {
        // Never install a mutation reply as a snapshot. A lost response may also
        // have committed, so re-read after every outcome, without retrying POST.
        setState({ scope, refresh: refresh + 1, ...(failure ? { error: failure } : {
          done: action.kind, roundId: action.kind === "confirm" ? action.roundId : undefined,
        }) });
        const keys: QueryKey[] = [queryKeys.task(taskId), queryKeys.taskFeedback(taskId), queryKeys.taskRuns(taskId),
          queryKeys.board(projectId), queryKeys.projectTasks(projectId), queryKeys.needsAttention(),
          queryKeys.notifications];
        if (action.kind === "stop") {
          keys.push(queryKeys.projectRuns(projectId), queryKeys.roster(projectId));
          for (const run of runs) keys.push(queryKeys.run(run.id), queryKeys.runEvidence(run.id), queryKeys.runEvents(run.id));
          if (task.parent_id) keys.push(queryKeys.task(task.parent_id));
        }
        if (isActionDenied(failure)) keys.push(queryKeys.access, queryKeys.projects);
        for (const queryKey of keys) void cache.invalidateQueries({ queryKey });
      } else if (current.current === scope) {
        setState(undefined);
      }
    }
  }
  return { scope, result, refresh, submit, stop: ready && grant?.stop && result?.done !== "stop",
    confirm: ready && grant?.confirm };
}
