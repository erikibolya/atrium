import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { queryKeys } from "../../lib/events/reconcile";
import {
  Activity,
  ChevronDown,
  ChevronRight,
  Cpu,
  Plus,
  RefreshCw,
  UserPlus,
  Users,
  X,
  Zap,
} from "lucide-react";
import { Badge, Button, cn } from "@atrium/ui";
import { isUnavailableError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import {
  ModelAvailabilityWarnings,
  ModelSourceBadge,
  RoleRunSnapshots,
  agentModel,
  useModelAvailability,
  groupRunSnapshotsByRole,
  localizedRoleName,
  pauseAffectsAgent,
  snapshotAppliesToAgent,
  type RunSnapshotSource,
} from "./model-display";
import type { HubPermissions } from "./permissions";
import type { ProjectSettingsTab } from "./ProjectSettingsDialog";
import type {
  AgentRosterView,
  HubApi,
  ProjectView,
  RoleView,
  RunView,
  TeamView,
} from "./types";

export interface ProjectRosterPanelProps {
  api: HubApi;
  project: ProjectView;
  permissions: HubPermissions;
  onOpenSettings: (tab?: ProjectSettingsTab) => void;
  /** Optional refresh token bumped when project settings close. */
  refreshKey?: number;
  /** Narrow-width drawer state. */
  drawerOpen?: boolean;
  onCloseDrawer?: () => void;
}

interface RosterData {
  teams: TeamView[];
  agents: AgentRosterView[];
  roles: RoleView[];
  activeRuns: RunView[];
  /** Task role key per active run, resolved from the run's task when available. */
  runRoleKeys: Record<string, string>;
  /** Task team scope per active run, resolved from the run's task when available. */
  runTeamIds: Record<string, string>;
  loading: boolean;
  error: unknown;
}

const EMPTY_ROSTER: RosterData = {
  teams: [],
  agents: [],
  roles: [],
  activeRuns: [],
  runRoleKeys: {},
  runTeamIds: {},
  loading: true,
  error: null,
};

function isBusyRun(run: RunView): boolean {
  return (
    run.status === "starting" ||
    run.status === "running" ||
    run.status === "waiting_for_approval"
  );
}

const CANONICAL_ROLE_ORDER = [
  "orchestrator",
  "designer",
  "programmer",
  "reviewer",
  "qa",
] as const;

function roleOrderRank(roleKey: string): number {
  const index = CANONICAL_ROLE_ORDER.indexOf(
    roleKey as (typeof CANONICAL_ROLE_ORDER)[number],
  );
  if (index >= 0) return index;
  if (roleKey === "__unassigned__") return 999;
  return CANONICAL_ROLE_ORDER.length;
}

interface RosterRunBadge {
  id: string;
  status: RunView["status"];
  task_id?: string;
}

function normalizeActiveRunStatus(raw: string | undefined): RunView["status"] {
  if (raw === "starting" || raw === "running" || raw === "waiting_for_approval") {
    return raw;
  }
  return "running";
}

interface RosterTeamGroup {
  id: string;
  name: string;
  team: TeamView | null;
  agents: AgentRosterView[];
}

export function ProjectRosterPanel({
  api,
  project,
  permissions,
  onOpenSettings,
  refreshKey = 0,
  drawerOpen = false,
  onCloseDrawer,
}: ProjectRosterPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [collapsed, setCollapsed] = React.useState<Set<string>>(() => new Set());

  const availability = useModelAvailability(api, project.id, refreshKey);
  const modelAvailability = availability.data ?? [];
  const roster = useQuery<RosterData>({
    queryKey: [...queryKeys.roster(project.id), refreshKey],
    retry: false,
    gcTime: 0,
    queryFn: async () => {
      const [teams, agents, roles, runPage] = await Promise.all([
        api.listTeams(project.id),
        api.listAgents(project.id),
        api.listRoles(project.id).catch(() => [] as RoleView[]),
        api.listProjectRuns(project.id, {
          status: ["starting", "running", "waiting_for_approval"],
          limit: 50,
        }).catch(() => null),
      ]);
      const activeRuns = (runPage?.items ?? []).filter(isBusyRun);
      const runRoleKeys: Record<string, string> = {};
      const runTeamIds: Record<string, string> = {};
      const taskIds = new Set(activeRuns.map(run => run.task_id));
      await Promise.all(Array.from(taskIds, async taskId => {
        const task = await api.getTask(taskId).catch(() => null);
        if (!task) return;
        for (const run of activeRuns) {
          if (run.task_id !== taskId) continue;
          if (task.role_key) runRoleKeys[run.id] = task.role_key;
          if (task.team_id) runTeamIds[run.id] = task.team_id;
        }
      }));
      return {
        teams: Array.isArray(teams) ? teams : [],
        agents: Array.isArray(agents) ? agents : [],
        roles: Array.isArray(roles) ? roles : [],
        activeRuns,
        runRoleKeys, runTeamIds,
        loading: false,
        error: null,
      };
    },
  });
  const data = roster.data ?? {
    ...EMPTY_ROSTER,
    loading: roster.isPending,
    error: roster.error && !isUnavailableError(roster.error) ? roster.error : null,
  };

  React.useEffect(() => {
    setCollapsed(new Set());
  }, [project.id]);

  const archived = project.status === "archived";
  const canOpenAdminLinks = !archived && permissions.canManageSettings;
  const rolesByKey = React.useMemo(
    () => new Map(data.roles.map((role) => [role.key, role])),
    [data.roles],
  );
  const rolesById = React.useMemo(
    () => new Map(data.roles.map((role) => [role.id, role])),
    [data.roles],
  );
  const roleKeyForAgent = React.useCallback(
    (agent: AgentRosterView) =>
      agent.role_key ?? (agent.role_id ? rolesById.get(agent.role_id)?.key : undefined),
    [rolesById],
  );

  const roleNameFor = React.useCallback(
    (roleKey: string, teamId?: string) => {
      const teamRole = teamId
        ? data.roles.find((role) => role.key === roleKey && role.team_id === teamId)
        : undefined;
      const sharedRole = data.roles.find((role) => role.key === roleKey && !role.team_id);
      const role = teamRole ?? sharedRole ?? rolesByKey.get(roleKey);
      return localizedRoleName(t, roleKey, role?.name);
    },
    [data.roles, rolesByKey, t],
  );

  const runSnapshotsByRole = React.useMemo(() => {
    const agentsById = new Map(data.agents.map((agent) => [agent.id, agent]));
    const sources: RunSnapshotSource[] = data.activeRuns.map((run) => {
      const agent = run.agent_id ? agentsById.get(run.agent_id) : undefined;
      const reviewerAgent = run.reviewer_agent_id
        ? agentsById.get(run.reviewer_agent_id)
        : undefined;
      return {
        runId: run.id,
        taskRoleKey: data.runRoleKeys[run.id],
        taskTeamId: data.runTeamIds[run.id],
        agentId: run.agent_id,
        agentTeamId: run.agent_team_id ?? agent?.team_id ?? data.runTeamIds[run.id],
        agentModel: run.agent_model,
        agentModelSource: run.agent_model_source,
        reviewerAgentId: run.reviewer_agent_id,
        reviewerTeamId:
          run.reviewer_team_id ?? reviewerAgent?.team_id ?? data.runTeamIds[run.id],
        reviewerModel: run.reviewer_model,
        reviewerModelSource: run.reviewer_model_source,
      };
    });
    return groupRunSnapshotsByRole(sources, roleNameFor);
  }, [data.activeRuns, data.agents, data.runRoleKeys, data.runTeamIds, roleNameFor]);

  const roleLabelFor = React.useCallback(
    (roleKey: string) => {
      if (roleKey === "__unassigned__") return t("hub.roster.unknownRole");
      return rolesByKey.get(roleKey)?.name ?? roleKey;
    },
    [rolesByKey, t],
  );

  // Runs are busy only for the agent persisted on `run.agent_id` (or roster active_run_id
  // fallback when the run list failed). Legacy unassigned runs stay role-level fallbacks.
  const activeRunByAgentId = React.useMemo(() => {
    const map = new Map<string, RunView>();
    for (const run of data.activeRuns) {
      if (run.agent_id) map.set(run.agent_id, run);
    }
    return map;
  }, [data.activeRuns]);

  const roleRunStats = React.useMemo(() => {
    const activeByRole = new Map<string, number>();
    const legacyByRole = new Map<string, number>();
    for (const run of data.activeRuns) {
      const roleKey = data.runRoleKeys[run.id];
      if (!roleKey) continue;
      activeByRole.set(roleKey, (activeByRole.get(roleKey) ?? 0) + 1);
      if (!run.agent_id && !run.temporary_agent_id) {
        legacyByRole.set(roleKey, (legacyByRole.get(roleKey) ?? 0) + 1);
      }
    }
    return { activeByRole, legacyByRole };
  }, [data.activeRuns, data.runRoleKeys]);

  const grouped = React.useMemo(() => {
    const buildTeam = (
      id: string,
      name: string,
      team: TeamView | null,
      agents: AgentRosterView[],
    ): RosterTeamGroup => {
      agents.sort((a, b) => {
        const left = roleKeyForAgent(a) ?? "__unassigned__";
        const right = roleKeyForAgent(b) ?? "__unassigned__";
        const rankDiff = roleOrderRank(left) - roleOrderRank(right);
        return rankDiff !== 0 ? rankDiff : left.localeCompare(right);
      });
      return { id, name, team, agents };
    };

    const knownTeamIds = new Set(data.teams.map((team) => team.id));
    const teamGroups = data.teams.map((team) =>
      buildTeam(
        team.id,
        team.name,
        team,
        data.agents.filter((agent) =>
          agent.team_id ? agent.team_id === team.id : agent.team_name === team.name,
        ),
      ),
    );
    const unassigned = data.agents.filter(
      (agent) =>
        (agent.team_id && !knownTeamIds.has(agent.team_id)) ||
        (!agent.team_id &&
          !data.teams.some((team) => team.name === agent.team_name)),
    );
    if (unassigned.length > 0) {
      teamGroups.push(
        buildTeam("__unassigned__", t("hub.roster.unassigned"), null, unassigned),
      );
    }
    return teamGroups;
  }, [data.agents, data.teams, roleKeyForAgent, t]);

  const toggleCollapsed = (key: string) => {
    setCollapsed((previous) => {
      const next = new Set(previous);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const agentState = (
    agent: AgentRosterView,
  ): {
    key: "active" | "disabled" | "busy";
    label: string;
    run?: RosterRunBadge;
  } => {
    if (agent.status === "disabled") {
      return { key: "disabled", label: t("agents.statusDisabled") };
    }
    const assignedRun = activeRunByAgentId.get(agent.id);
    if (assignedRun) {
      return {
        key: "busy",
        label: t("hub.roster.busy"),
        run: {
          id: assignedRun.id,
          status: assignedRun.status,
          task_id: assignedRun.task_id,
        },
      };
    }
    if (agent.active_run_id && data.activeRuns.length === 0) {
      return {
        key: "busy",
        label: t("hub.roster.busy"),
        run: {
          id: agent.active_run_id,
          status: normalizeActiveRunStatus(agent.active_run_status),
          task_id: agent.active_task_id,
        },
      };
    }
    return { key: "active", label: t("agents.statusActive") };
  };

  const renderAgent = (agent: AgentRosterView) => {
    const state = agentState(agent);
    const roleKey = roleKeyForAgent(agent);
    const assigned = agent.role_id ? rolesById.get(agent.role_id) : undefined;
    const role = (assigned?.key === roleKey ? assigned : undefined) ??
      (roleKey ? data.roles.find(r => r.key === roleKey && r.team_id === agent.team_id) ??
        data.roles.find(r => r.key === roleKey && !r.team_id) ??
        data.roles.find(r => r.key === roleKey && r.team_id === data.teams.find(team => team.is_default)?.id)
        : undefined);
    const roleLabel = role?.name ?? roleLabelFor(roleKey ?? "__unassigned__");
    const { effective: effectiveModel, variant, source, hasEffective } = agentModel(t, agent, role);
    const activeModel = agent.active_model?.trim();
    const ModelIcon = state.run ? Activity : Cpu;
    const runSnapshots = roleKey
      ? (runSnapshotsByRole.get(roleKey) ?? []).filter((snapshot) =>
          snapshotAppliesToAgent(snapshot, roleKey, agent.team_id, agent.id),
        )
      : [];
    const showActiveModel = activeModel && !runSnapshots.some(snapshot => snapshot.model === activeModel);
    const pausedForAgent = modelAvailability.some((item) =>
      pauseAffectsAgent(item, roleKey, agent.team_id, agent.id),
    );
    return (
      <li
        key={agent.id}
        data-roster-agent={agent.id}
        data-agent-status={agent.status}
        data-agent-state={state.key}
        data-agent-busy={state.key === "busy" ? "true" : "false"}
        data-agent-model-unavailable={pausedForAgent ? "true" : "false"}
        className="flex items-center gap-2 px-1 py-2 text-xs"
      >
        <span aria-hidden="true" className="grid size-7 shrink-0 place-items-center rounded-full bg-brand/10 font-semibold uppercase text-brand">
          {Array.from(agent.name.trim())[0]}
        </span>
        <div className="min-w-0 flex-1 space-y-0.5 text-secondary">
          <div className="flex flex-wrap items-baseline gap-x-1.5">
            <span className="text-sm font-semibold text-primary [overflow-wrap:anywhere]">
              {agent.name}
            </span>
            <span className="[overflow-wrap:anywhere]" data-agent-role={roleKey ?? ""}>
              {roleLabel}
            </span>
            {roleKey === "orchestrator" ? (
              <span data-roster-orchestrator-singleton="true">{t("hub.roster.systemManaged")}</span>
            ) : null}
          </div>
          <span className={cn("flex items-center gap-1", state.run && "text-success")}>
            <ModelIcon className="size-3.5 shrink-0" aria-hidden="true" />
            <span data-agent-state-badge={state.key}>{state.label}</span>
            {showActiveModel || (!activeModel && !hasEffective) ? <>
              <span aria-hidden="true">·</span>
              {activeModel && <span>{t("models.currentRun")}:</span>}
              <span className="min-w-0 [overflow-wrap:anywhere]">{activeModel || effectiveModel}</span>
            </> : null}
          </span>
          {state.run ? (
            <span
              className="block text-success"
              data-agent-current-run={state.run.id}
              data-agent-current-task={state.run.task_id}
              title={state.run.task_id}
            >
              {t("hub.roster.currentRun", {
                status: t(`status.${state.run.status}`),
              })}
            </span>
          ) : null}
          <div className="flex min-w-0 flex-wrap items-center gap-1 text-[11px] text-secondary">
            {hasEffective && (
              <span className="min-w-0 [overflow-wrap:anywhere]"
                data-agent-effective-model={effectiveModel}
                data-agent-effective-variant={variant ?? ""}
                data-agent-model-source={source}>
                {activeModel || runSnapshots.length ? `${t("models.nextWork")} · ` : ""}
                {t("models.effective")}: {effectiveModel}
                {variant ? ` · ${t("models.variant")}: ${variant}` : ""}
              </span>
            )}
            {(hasEffective || (!activeModel && effectiveModel !== t("hub.roster.modelUnset"))) &&
              <ModelSourceBadge source={source} data-agent-source-badge={source} />}
            {pausedForAgent && (
              <Badge variant="warning" data-agent-model-paused="true">
                {t("models.unavailable.activeForAgent")}
              </Badge>
            )}
          </div>
          <RoleRunSnapshots snapshots={runSnapshots} scope="agent" />
        </div>
      </li>
    );
  };

  return (
    <>
      {drawerOpen ? (
        <button
          type="button"
          aria-label={t("hub.roster.close")}
          onClick={onCloseDrawer}
          className="fixed inset-0 z-[var(--atrium-z-modal)] bg-scrim lg:hidden"
        />
      ) : null}
      <aside
        aria-label={t("hub.roster.aria")}
        data-hub-roster="true"
        data-roster-readonly={archived ? "true" : "false"}
        data-roster-mode={drawerOpen ? "drawer" : "docked"}
        className={cn(
          "min-h-0 min-w-0 flex-col border-r border-subtle bg-panel text-primary",
          drawerOpen
            ? "fixed inset-y-0 left-0 z-[var(--atrium-z-modal)] flex w-72 max-w-[85vw] shadow-[var(--atrium-shadow-modal)] lg:hidden"
            : "hidden w-64 shrink-0 lg:flex",
        )}
      >
        <div data-slot="panel-header" className="shrink-0 space-y-1.5 border-b border-subtle bg-panel-raised p-2">
          <div className="flex min-w-0 items-center gap-1.5">
            <Users className="size-3.5 shrink-0 text-muted" aria-hidden="true" />
            <span
              data-roster-project-name="true"
              className="min-w-0 flex-1 truncate text-xs font-semibold text-primary"
            >
              {project.name}
            </span>
            <Badge
              variant={archived ? "warning" : "success"}
              data-roster-project-status={archived ? "archived" : "live"}
            >
              {archived ? t("hub.projects.archived") : t("hub.roster.live")}
            </Badge>
            {drawerOpen ? (
              <Button
                variant="ghost"
                size="xs"
                aria-label={t("hub.roster.close")}
                onClick={onCloseDrawer}
                className="size-6 px-0"
              >
                <X className="size-3.5" aria-hidden="true" />
              </Button>
            ) : null}
          </div>
          <div className="flex items-center gap-1.5">
            <span className="text-xs font-medium uppercase tracking-wide text-muted">
              {t("hub.roster.title")}
            </span>
            <Button size="xs" variant="ghost" className="size-6 px-0" aria-label={t("hub.roster.refresh")}
              disabled={roster.isFetching || availability.isFetching}
              onClick={() => { void roster.refetch(); void availability.refetch(); }}>
              <RefreshCw className="size-3" aria-hidden="true" />
            </Button>
            {data.activeRuns.length > 0 ? (
              <Badge variant="info" data-roster-active-runs={data.activeRuns.length}>
                {t("hub.roster.activeRuns", {
                  count: i18n.formatNumber(data.activeRuns.length),
                })}
              </Badge>
            ) : null}
          </div>
          {canOpenAdminLinks ? (
            <div className="flex flex-wrap items-center gap-1">
              <Button
                variant="ghost"
                size="xs"
                data-roster-action="new-team"
                onClick={() => onOpenSettings("teams")}
                className="motion-reduce:transition-none"
              >
                <Plus className="size-3" aria-hidden="true" />
                {t("teams.new")}
              </Button>
              <Button
                variant="ghost"
                size="xs"
                data-roster-action="new-agent"
                onClick={() => onOpenSettings("roles-agents")}
                className="motion-reduce:transition-none"
              >
                <UserPlus className="size-3" aria-hidden="true" />
                {t("agents.new")}
              </Button>
              <Button
                variant="ghost"
                size="xs"
                data-roster-action="hire"
                onClick={() => onOpenSettings("roles-agents")}
                className="motion-reduce:transition-none"
              >
                <UserPlus className="size-3" aria-hidden="true" />
                {t("hub.roster.hire")}
              </Button>
              <Button
                variant="ghost"
                size="xs"
                data-roster-action="boost"
                onClick={() => onOpenSettings("budgets")}
                className="motion-reduce:transition-none"
              >
                <Zap className="size-3" aria-hidden="true" />
                {t("hub.roster.boost")}
              </Button>
            </div>
          ) : archived ? (
            <p data-roster-readonly-note="true" className="text-xs text-warning">
              {t("hub.roster.readOnly")}
            </p>
          ) : null}
        </div>

        <div className="min-h-0 flex-1 overflow-auto p-2">
          {availability.isError && <p role="status" className="text-xs text-warning">{t("models.refreshError")}</p>}
          <ModelAvailabilityWarnings items={modelAvailability} className="mb-2" />
          {Array.from(roleRunStats.activeByRole, ([key, count]) => {
            const legacy = roleRunStats.legacyByRole.get(key) ?? 0;
            return (
              <p key={key} data-roster-role-runs={count} className="mb-1 px-1 text-xs text-secondary">
                {roleLabelFor(key)} · {t("hub.roster.roleRuns", { count: i18n.formatNumber(count) })}
                {legacy > 0 ? (
                  <span className="block text-warning" data-roster-legacy-fallback={legacy}>
                    {t("hub.roster.legacyFallback", { count: i18n.formatNumber(legacy) })}
                  </span>
                ) : null}
              </p>
            );
          })}
          {data.loading ? (
            <p role="status" className="flex items-center gap-2 px-1 py-2 text-xs text-secondary">
              <RefreshCw className="size-3.5 animate-spin text-brand" aria-hidden="true" />
              {t("hub.roster.loading")}
            </p>
          ) : data.error ? (
            <div role="alert" className="space-y-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-2 text-xs text-danger">
              <p>{localizedError(i18n, data.error)}</p>
              <Button
                variant="secondary"
                size="xs"
                onClick={() => void roster.refetch()}
              >
                <RefreshCw className="size-3" aria-hidden="true" />
                {t("common.retry")}
              </Button>
            </div>
          ) : grouped.length === 0 ? (
            <p className="px-1 py-2 text-xs text-muted">{t("hub.roster.empty")}</p>
          ) : (
            <ul role="list" aria-label={t("hub.roster.title")} className="space-y-2">
              {grouped.map((group) => {
                const isCollapsed = collapsed.has(group.id);
                const panelId = `hub-roster-team-${group.id}`;
                return (
                  <li
                    key={group.id}
                    data-roster-team={group.id}
                    className="border-t border-subtle first:border-t-0"
                  >
                    <button
                      type="button"
                      aria-label={group.name}
                      aria-expanded={!isCollapsed}
                      aria-controls={panelId}
                      onClick={() => toggleCollapsed(group.id)}
                      className="flex w-full items-center gap-1.5 rounded-t-md px-2 py-1.5 text-left text-xs text-primary transition-colors hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none"
                    >
                      {isCollapsed ? (
                        <ChevronRight className="size-3.5 shrink-0 text-muted" aria-hidden="true" />
                      ) : (
                        <ChevronDown className="size-3.5 shrink-0 text-muted" aria-hidden="true" />
                      )}
                      <span className="min-w-0 flex-1 truncate font-semibold">{group.name}</span>
                      {group.team?.is_default ? (
                        <Badge variant="outline">{t("teams.default")}</Badge>
                      ) : null}
                      <span className="shrink-0 font-mono text-xs text-muted">
                        {group.agents.length}
                      </span>
                    </button>
                    {group.team ? (
                      <p className="px-2 pb-1.5 text-xs leading-snug text-muted">
                        {t("teams.counts", {
                          agents: i18n.formatNumber(group.team.counts?.agents ?? 0),
                          active: i18n.formatNumber(group.team.counts?.active_agents ?? 0),
                          tasks: i18n.formatNumber(group.team.counts?.tasks ?? 0),
                          roles: i18n.formatNumber(group.team.counts?.roles ?? 0),
                          boosts: i18n.formatNumber(group.team.counts?.boosts ?? 0),
                        })}
                      </p>
                    ) : null}
                    {!isCollapsed ? (
                      <div id={panelId}>
                        {group.agents.length === 0 ? (
                          <p className="text-xs text-muted">{t("hub.roster.emptyTeam")}</p>
                        ) : (
                          <ul
                            role="list"
                            aria-label={`${group.name} ${t("hub.roster.agentsAria")}`}
                            className="divide-y divide-subtle"
                          >
                            {group.agents.map(renderAgent)}
                          </ul>
                        )}
                      </div>
                    ) : null}
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      </aside>
    </>
  );
}
