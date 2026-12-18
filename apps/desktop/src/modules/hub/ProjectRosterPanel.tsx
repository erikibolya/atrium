import * as React from "react";
import {
  ChevronDown,
  ChevronRight,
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
  loading: boolean;
  error: unknown;
}

const EMPTY_ROSTER: RosterData = {
  teams: [],
  agents: [],
  roles: [],
  activeRuns: [],
  runRoleKeys: {},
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

interface RosterRoleGroup {
  key: string;
  label: string;
  agents: AgentRosterView[];
  activeRunCount: number;
  legacyRunCount: number;
}

interface RosterTeamGroup {
  id: string;
  name: string;
  team: TeamView | null;
  agents: AgentRosterView[];
  roles: RosterRoleGroup[];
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
  const [data, setData] = React.useState<RosterData>(EMPTY_ROSTER);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [collapsed, setCollapsed] = React.useState<Set<string>>(() => new Set());

  React.useEffect(() => {
    let cancelled = false;
    setData({ ...EMPTY_ROSTER, loading: true });
    // Fetch the whole roster together so the final state always contains teams, agents,
    // roles and active runs regardless of which request resolves first.
    Promise.all([
      api.listTeams(project.id),
      api.listAgents(project.id),
      api.listRoles(project.id).catch(() => [] as RoleView[]),
      api
        .listProjectRuns(project.id, {
          status: ["starting", "running", "waiting_for_approval"],
          limit: 50,
        })
        .catch(() => null),
    ])
      .then(async ([teams, agents, roles, runPage]) => {
        const activeRuns = (runPage?.items ?? []).filter(isBusyRun);
        const runRoleKeys: Record<string, string> = {};
        if (activeRuns.length > 0) {
          const taskIds = Array.from(new Set(activeRuns.map((run) => run.task_id)));
          await Promise.all(
            taskIds.map(async (taskId) => {
              try {
                const task = await api.getTask(taskId);
                if (task.role_key) {
                  for (const run of activeRuns) {
                    if (run.task_id === taskId) runRoleKeys[run.id] = task.role_key;
                  }
                }
              } catch {
                // Role enrichment is best-effort; the run still counts at project level.
              }
            }),
          );
        }
        if (cancelled) return;
        setData({
          teams: Array.isArray(teams) ? teams : [],
          agents: Array.isArray(agents) ? agents : [],
          roles: Array.isArray(roles) ? roles : [],
          activeRuns,
          runRoleKeys,
          loading: false,
          error: null,
        });
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        if (isUnavailableError(caught)) {
          setData({ ...EMPTY_ROSTER, loading: false, error: null });
        } else {
          setData({ ...EMPTY_ROSTER, loading: false, error: caught });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [api, project.id, reloadKey, refreshKey]);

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
      const byRole = new Map<string, AgentRosterView[]>();
      for (const agent of agents) {
        const roleKey = roleKeyForAgent(agent) ?? "__unassigned__";
        const list = byRole.get(roleKey) ?? [];
        list.push(agent);
        byRole.set(roleKey, list);
      }
      const roleKeys = Array.from(byRole.keys()).sort((left, right) => {
        const rankDiff = roleOrderRank(left) - roleOrderRank(right);
        return rankDiff !== 0 ? rankDiff : left.localeCompare(right);
      });
      return {
        id,
        name,
        team,
        agents,
        roles: roleKeys.map((roleKey) => ({
          key: roleKey,
          label: roleLabelFor(roleKey),
          agents: byRole.get(roleKey) ?? [],
          activeRunCount: roleRunStats.activeByRole.get(roleKey) ?? 0,
          legacyRunCount: roleRunStats.legacyByRole.get(roleKey) ?? 0,
        })),
      };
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
  }, [data.agents, data.teams, roleKeyForAgent, roleLabelFor, roleRunStats, t]);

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
    const roleLabel = roleLabelFor(roleKey ?? "__unassigned__");
    return (
      <li
        key={agent.id}
        data-roster-agent={agent.id}
        data-agent-status={agent.status}
        data-agent-state={state.key}
        data-agent-busy={state.key === "busy" ? "true" : "false"}
        className="grid gap-1 rounded-sm border border-subtle bg-panel px-2 py-1.5 text-xs"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="min-w-0 flex-1 truncate font-medium text-primary">
            {agent.name}
          </span>
          {roleKey === "orchestrator" ? (
            <Badge variant="outline" data-roster-orchestrator-singleton="true">
              {t("hub.roster.systemManaged")}
            </Badge>
          ) : null}
          <Badge
            variant={
              state.key === "disabled"
                ? "neutral"
                : state.key === "busy"
                  ? "info"
                  : "success"
            }
            data-agent-state-badge={state.key}
          >
            {state.label}
          </Badge>
        </div>
        <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-[11px] text-secondary">
          <span className="truncate" data-agent-role={roleKey ?? ""}>
            {roleLabel}
          </span>
          {state.run ? (
            <span
              className="truncate text-info"
              data-agent-current-run={state.run.id}
              data-agent-current-task={state.run.task_id}
              title={state.run.task_id}
            >
              {t("hub.roster.currentRun", {
                status: t(`status.${state.run.status}`),
              })}
            </span>
          ) : null}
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
            <span className="text-[11px] font-medium uppercase tracking-wide text-muted">
              {t("hub.roster.title")}
            </span>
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
            <p data-roster-readonly-note="true" className="text-[11px] text-warning">
              {t("hub.roster.readOnly")}
            </p>
          ) : null}
        </div>

        <div className="min-h-0 flex-1 overflow-auto p-2">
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
                onClick={() => setReloadKey((key) => key + 1)}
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
                    className="rounded-md border border-subtle bg-panel-raised/40"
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
                      <span className="shrink-0 font-mono text-[10px] text-muted">
                        {group.agents.length}
                      </span>
                    </button>
                    {group.team ? (
                      <p className="px-2 pb-1.5 text-[10px] leading-snug text-muted">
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
                      <div id={panelId} className="space-y-1.5 px-2 pb-2">
                        {group.roles.length === 0 ? (
                          <p className="text-[11px] text-muted">{t("hub.roster.emptyTeam")}</p>
                        ) : (
                          group.roles.map((role) => {
                            const roleCollapseKey = `${group.id}:role:${role.key}`;
                            const roleCollapsed = collapsed.has(roleCollapseKey);
                            const rolePanelId = `hub-roster-role-${group.id}-${role.key}`;
                            return (
                              <section
                                key={role.key}
                                data-roster-role-group={role.key}
                                data-roster-role-label={role.label}
                                aria-label={role.label}
                                className="rounded-sm border border-subtle/70 bg-panel/50"
                              >
                                <button
                                  type="button"
                                  aria-label={role.label}
                                  aria-expanded={!roleCollapsed}
                                  aria-controls={rolePanelId}
                                  onClick={() => toggleCollapsed(roleCollapseKey)}
                                  className="flex w-full items-center gap-1 rounded-t-sm px-1.5 py-1 text-left text-[10px] text-muted transition-colors hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none"
                                >
                                  {roleCollapsed ? (
                                    <ChevronRight className="size-3 shrink-0" aria-hidden="true" />
                                  ) : (
                                    <ChevronDown className="size-3 shrink-0" aria-hidden="true" />
                                  )}
                                  <span className="min-w-0 flex-1 truncate font-semibold uppercase tracking-wide">
                                    {role.label}
                                  </span>
                                  {role.activeRunCount > 0 ? (
                                    <Badge
                                      variant="info"
                                      data-roster-role-runs={role.activeRunCount}
                                      aria-label={t("hub.roster.roleRuns", {
                                        count: i18n.formatNumber(role.activeRunCount),
                                      })}
                                    >
                                      {i18n.formatNumber(role.activeRunCount)}
                                    </Badge>
                                  ) : null}
                                  <span className="shrink-0 font-mono text-[10px] text-muted">
                                    {role.agents.length}
                                  </span>
                                </button>
                                {!roleCollapsed ? (
                                  <div id={rolePanelId} className="space-y-1 px-1.5 pb-1.5">
                                    {role.legacyRunCount > 0 ? (
                                      <p
                                        data-roster-legacy-fallback={role.legacyRunCount}
                                        className="rounded-sm border border-warning-border bg-warning-bg px-1.5 py-1 text-[10px] text-warning"
                                      >
                                        {t("hub.roster.legacyFallback", {
                                          count: i18n.formatNumber(role.legacyRunCount),
                                        })}
                                      </p>
                                    ) : null}
                                    <ul
                                      role="list"
                                      aria-label={`${role.label} ${t("hub.roster.agentsAria")}`}
                                      className="grid gap-1"
                                    >
                                      {role.agents.map(renderAgent)}
                                    </ul>
                                  </div>
                                ) : null}
                              </section>
                            );
                          })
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
