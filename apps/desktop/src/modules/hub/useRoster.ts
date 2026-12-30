import { useCallback, useContext, useEffect, useMemo, useRef } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { observedRunRevision, queryKeys, taskRemoved, visibleTaskRows } from "../../lib/events/reconcile";
import { blocksResubmission, requireResponseMatch } from "./errors";
import { useModelAvailability, type RunSnapshotSource } from "./model-display";
import { checkDirectory } from "./roster";
import { TeamAccess, useTeamDirectory } from "./TeamFilter";
import type { AgentRosterView, HubApi, RunPage, RunStatus, RunView, TaskView } from "./types";
import { checkRunList } from "./useRunEvidence";

const activeStatuses: RunStatus[] = ["starting", "running", "waiting_for_approval"];
const emptyRuns: RunView[] = [];

/** The shell, team list and settings share one complete, authorized list. */
export function useActiveRuns(api: HubApi, projectId?: string | null) {
  const client = useQueryClient();
  return useQuery({
    queryKey: queryKeys.projectRuns(projectId ?? ""),
    enabled: Boolean(projectId),
    retry: false,
    gcTime: 0,
    queryFn: async ({ signal }): Promise<RunPage> => {
      const items: RunView[] = [];
      if (!projectId) return { items, has_more: false };
      const cursors = new Set<string>();
      const seen = new Set<string>();
      let cursor: string | undefined;
      for (;;) {
        const page = await api.listProjectRuns(projectId, {
          status: activeStatuses, limit: 200, ...(cursor ? { cursor } : {}),
        });
        signal.throwIfAborted();
        requireResponseMatch(typeof page?.has_more === "boolean");
        for (const run of checkRunList(page.items, projectId)) {
          requireResponseMatch(activeStatuses.includes(run.status) && !seen.has(run.id) &&
            run.revision >= observedRunRevision(client.getQueryData(queryKeys.runEvidence(run.id))));
          seen.add(run.id);
          items.push(run);
        }
        cursor = page.next_cursor;
        if (!page.has_more) {
          requireResponseMatch(!cursor);
          return { items: visibleTaskRows(client, projectId, items), has_more: false };
        }
        requireResponseMatch(typeof cursor === "string" && !!cursor.trim() && !cursors.has(cursor) && page.items.length > 0);
        cursors.add(cursor);
      }
    },
  });
}

type Assignment = Pick<TaskView, "team_id" | "role_key">;

async function loadAssignments(api: HubApi, project: string, tasks: string[], signal: AbortSignal) {
  const result = new Map<string, Assignment>();
  // Bound concurrent task reads on large projects. Keep only the two fields
  // needed for assigning model snapshots, never a copy of the task body.
  for (let start = 0; start < tasks.length; start += 8) {
    signal.throwIfAborted();
    await Promise.all(tasks.slice(start, start + 8).map(async id => {
      const task = await api.getTask(id);
      requireResponseMatch(task?.project_id === project && task.id === id &&
        (task.role_key == null || typeof task.role_key === "string") &&
        (task.team_id == null || typeof task.team_id === "string"));
      result.set(id, { role_key: task.role_key, team_id: task.team_id });
    }));
  }
  return result;
}

function currentAssignments(runs: RunView[], agents: AgentRosterView[], tasks?: Map<string, Assignment>) {
  const byId = new Map(agents.map(agent => [agent.id, agent]));
  const byAgent = new Map<string, RunView>();
  const released = new Set<string>();
  const sources: RunSnapshotSource[] = [];
  for (const run of runs) {
    if (run.agent_released_at) {
      if (run.agent_id) released.add(run.agent_id);
      continue;
    }
    if (run.agent_id && !byAgent.has(run.agent_id)) byAgent.set(run.agent_id, run);
    const task = tasks?.get(run.task_id);
    const teamOf = (id?: string) => (id && byId.get(id)?.team_id) || task?.team_id;
    sources.push({
      runId: run.id, taskRoleKey: task?.role_key, taskTeamId: task?.team_id,
      agentId: run.agent_id, temporaryAgentId: run.temporary_agent_id,
      agentTeamId: run.agent_team_id ?? teamOf(run.agent_id),
      agentModel: run.agent_model, agentModelSource: run.agent_model_source,
      reviewerAgentId: run.reviewer_agent_id, reviewerTeamId: run.reviewer_team_id ?? teamOf(run.reviewer_agent_id),
      reviewerModel: run.reviewer_model, reviewerModelSource: run.reviewer_model_source,
    });
  }
  function activeModel(agent: AgentRosterView) {
    const assigned = byAgent.get(agent.id);
    if (agent.active_run_id && agent.active_run_id !== assigned?.id) return undefined;
    if (!agent.active_run_id && released.has(agent.id)) return undefined;
    return agent.active_model?.trim();
  }
  return { sources, byAgent, activeModel };
}

export function useRoster(api: HubApi, projectId: string, refreshKey = 0) {
  const client = useQueryClient();
  const scope = useContext(TeamAccess);
  const teams = useTeamDirectory(api, projectId, scope);
  const directory = useQuery({
    queryKey: [...queryKeys.roster(projectId), "directory", scope],
    retry: false,
    gcTime: 0,
    queryFn: async () => {
      const [agents, roles] = await Promise.all([
        api.listAgents(projectId), api.listRoles(projectId),
      ]);
      return {
        agents: checkDirectory(projectId, agents),
        roles: checkDirectory(projectId, roles),
      };
    },
  });
  const availability = useModelAvailability(api, projectId);
  const runs = useActiveRuns(api, projectId);
  const items = runs.isSuccess ? runs.data.items : emptyRuns;
  const ids = useMemo(() => [...new Set(items.filter(r => !r.agent_released_at).map(r => r.task_id))].sort(), [items]);
  const tasks = useQuery({
    queryKey: [...queryKeys.roster(projectId), "assignments", ids],
    enabled: ids.length > 0,
    gcTime: 0,
    retry: false,
    queryFn: ({ signal }) => loadAssignments(api, projectId, ids.filter(id => !taskRemoved(client, projectId, id)), signal),
  });
  const refresh = useCallback(async () => {
    await Promise.all([
      client.invalidateQueries({ queryKey: queryKeys.roster(projectId) }),
      client.invalidateQueries({ queryKey: queryKeys.projectRuns(projectId), exact: true }),
    ]);
  }, [client, projectId]);
  const previous = useRef(refreshKey);
  useEffect(() => {
    if (previous.current === refreshKey) return;
    previous.current = refreshKey;
    void refresh();
  }, [refreshKey, refresh]);
  const error = teams.error ?? directory.error ?? runs.error ?? tasks.error;
  const loading = !error && (teams.isPending || directory.isPending || runs.isPending || (ids.length > 0 && tasks.isPending));
  const data = error || loading ? undefined : directory.data;
  const activeRuns = data ? items : emptyRuns;
  const assignments = useMemo(() => currentAssignments(activeRuns, data?.agents ?? [], tasks.data),
    [activeRuns, data, tasks.data]);
  return {
    ...assignments, teams: data ? teams.data ?? [] : [], roles: data?.roles ?? [], agents: data?.agents ?? [],
    activeRuns, loading, error, refresh,
    isFetching: teams.isFetching || directory.isFetching || runs.isFetching || tasks.isFetching || availability.isFetching,
    availabilityError: availability.isError,
    modelAvailability: blocksResubmission(error) ? [] : availability.data ?? [],
  };
}
