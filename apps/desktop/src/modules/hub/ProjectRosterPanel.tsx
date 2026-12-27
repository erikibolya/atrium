import * as React from "react";
import {
  Activity,
  ChevronDown,
  ChevronRight,
  Plus,
  RefreshCw,
  UserPlus,
  Users,
  X,
  Zap,
} from "lucide-react";
import { Badge, Button, Dialog, DialogContent, DialogTitle, cn } from "@atrium/ui";
import { blocksResubmission, isUnavailableError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import { useRoster } from "./useRoster";
import {
  ModelAvailabilityWarnings,
  ModelSourceBadge,
  RoleRunSnapshots,
  agentModel,
  groupRunSnapshotsByRole,
  localizedRoleName,
  pauseAffectsAgent,
  snapshotAppliesToAgent,
} from "./model-display";
import type { HubPermissions } from "./permissions";
import type { ProjectSettingsTab } from "./ProjectSettingsDialog";
import type {
  AgentRosterView,
  HubApi,
  ProjectView,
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
  drawerTrigger?: React.RefObject<HTMLButtonElement | null>;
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
  drawerTrigger,
}: ProjectRosterPanelProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [collapsed, setCollapsed] = React.useState<Set<string>>(() => new Set());

  const data = useRoster(api, project.id, refreshKey);
  const { modelAvailability } = data;

  React.useEffect(() => {
    setCollapsed(new Set());
  }, [project.id]);

  React.useEffect(() => {
    if (!drawerOpen || !window.matchMedia) return;
    const wide = window.matchMedia("(min-width: 64rem)");
    const dock = () => { if (wide.matches) onCloseDrawer?.(); };
    wide.addEventListener("change", dock);
    // The shell can re-render for the same resize before this listener is installed.
    dock();
    return () => wide.removeEventListener("change", dock);
  }, [drawerOpen, onCloseDrawer]);

  const archived = project.status === "archived";
  const canOpenAdminLinks = !archived && permissions.canManageSettings && !blocksResubmission(data.error);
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

  const runSnapshotsByRole = React.useMemo(() => groupRunSnapshotsByRole(data.sources, roleNameFor),
    [data.sources, roleNameFor]);

  const roleLabelFor = React.useCallback(
    (roleKey: string) => {
      if (roleKey === "__unassigned__") return t("hub.roster.unknownRole");
      return localizedRoleName(t, roleKey, rolesByKey.get(roleKey)?.name);
    },
    [rolesByKey, t],
  );

  const roleRunStats = React.useMemo(() => {
    const activeByRole = new Map<string, number>();
    const legacyByRole = new Map<string, number>();
    for (const { taskRoleKey: roleKey, agentId, temporaryAgentId } of data.sources) {
      if (!roleKey) continue;
      activeByRole.set(roleKey, (activeByRole.get(roleKey) ?? 0) + 1);
      if (!agentId && !temporaryAgentId) {
        legacyByRole.set(roleKey, (legacyByRole.get(roleKey) ?? 0) + 1);
      }
    }
    return { activeByRole, legacyByRole };
  }, [data.sources]);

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
    const assignedRun = data.byAgent.get(agent.id);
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
    const roleLabel = role ? localizedRoleName(t, roleKey, role.name) : roleLabelFor(roleKey ?? "__unassigned__");
    const { effective: effectiveModel, variant, source, hasEffective } = agentModel(t, agent, role);
    const activeModel = data.activeModel(agent);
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
        className="py-1 text-xs"
      >
        <details
          className="group text-secondary"
          open={Boolean(state.run || activeModel || runSnapshots.length || pausedForAgent)}
        >
          <summary className="flex cursor-pointer list-none items-center gap-2 rounded-md px-1 py-1.5 hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring">
            <span aria-hidden="true" className="grid size-7 shrink-0 place-items-center rounded-full bg-brand/10 font-semibold uppercase text-brand">
              {Array.from(agent.name.trim())[0]}
            </span>
            <span className="min-w-0 flex-1">
              <span className="block text-sm font-semibold text-primary [overflow-wrap:anywhere]">{agent.name}</span>
              <span className="block [overflow-wrap:anywhere]" data-agent-role={roleKey ?? ""}>{roleLabel}</span>
            </span>
            <span data-agent-state-badge={state.key} className={cn(
              "flex min-w-0 max-w-[42%] items-center gap-1 [overflow-wrap:anywhere]",
              state.run ? "text-success" : "text-muted",
            )}>
              {state.run ? <Activity className="size-3.5 shrink-0" aria-hidden="true" /> : null}
              {state.label}
            </span>
            <ChevronRight className="size-3.5 shrink-0 text-muted group-open:rotate-90" aria-hidden="true" />
          </summary>
          <div className="grid gap-1 pb-1 pl-10 pr-1 [overflow-wrap:anywhere]">
            {roleKey === "orchestrator" ? (
              <span data-roster-orchestrator-singleton="true">{t("hub.roster.systemManaged")}</span>
            ) : null}
            {showActiveModel && <span>{t("models.currentRun")}: <span>{activeModel}</span></span>}
            {!activeModel && !hasEffective && <span>{effectiveModel}</span>}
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
            <RoleRunSnapshots snapshots={runSnapshots} scope="agent" />
          </div>
        </details>
        {state.run && (
          <span
            className="block pb-1 pl-10 text-success"
            data-agent-current-run={state.run.id}
            data-agent-current-task={state.run.task_id}
            title={state.run.task_id}
          >
            {t("hub.roster.currentRun", { status: t(`status.${state.run.status}`) })}
          </span>
        )}
        {pausedForAgent && (
          <Badge className="ml-10" variant="warning" data-agent-model-paused="true">
            {t("models.unavailable.activeForAgent")}
          </Badge>
        )}
      </li>
    );
  };

  const panel = (
      <aside
        aria-label={t("hub.roster.aria")}
        data-hub-roster="true"
        data-roster-readonly={archived ? "true" : "false"}
        data-roster-mode={drawerOpen ? "drawer" : "docked"}
        className={cn(
          "min-h-0 min-w-0 flex-col border-r border-subtle bg-panel text-primary",
          drawerOpen
            ? "flex h-full w-full"
            : "hidden w-64 shrink-0 lg:flex",
        )}
      >
        <div data-slot="panel-header" className="shrink-0 border-b border-subtle">
          <div className="flex min-h-12 min-w-0 items-center gap-1.5 border-b border-subtle bg-toolbar px-3">
            <Users className="size-4 shrink-0 text-brand" aria-hidden="true" />
            <h2 className="min-w-0 flex-1 truncate text-sm font-semibold text-primary" title={project.name}>
              {t("hub.roster.title")}
            </h2>
            <span data-roster-project-name="true" className="sr-only">{project.name}</span>
            {archived ? (
              <Badge variant="warning" data-roster-project-status="archived">{t("hub.projects.archived")}</Badge>
            ) : data.activeRuns.length > 0 ? (
              <Badge variant="info" data-roster-active-runs={data.activeRuns.length}>
                {t(data.activeRuns.length === 1 ? "hub.roster.oneActiveRun" : "hub.roster.activeRuns",
                  { count: i18n.formatNumber(data.activeRuns.length) })}
              </Badge>
            ) : null}
            <Button size="xs" variant="ghost" className="size-7 px-0" aria-label={t("hub.roster.refresh")}
              disabled={data.isFetching}
              onClick={() => void data.refresh()}>
              <RefreshCw className="size-3.5" aria-hidden="true" />
            </Button>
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
          {canOpenAdminLinks ? (
            <div className="flex min-h-11 flex-wrap items-center justify-between gap-0.5 px-1 py-1.5">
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
                data-roster-action="boost"
                onClick={() => onOpenSettings("budgets")}
                className="motion-reduce:transition-none"
              >
                <Zap className="size-3" aria-hidden="true" />
                {t("hub.roster.boost")}
              </Button>
            </div>
          ) : archived ? (
            <p data-roster-readonly-note="true" className="px-3 py-2 text-xs text-warning">
              {t("hub.roster.readOnly")}
            </p>
          ) : null}
        </div>

        <div className="min-h-0 flex-1 overflow-auto p-2">
          {data.availabilityError && <p role="status" className="text-xs text-warning">{t("models.refreshError")}</p>}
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
          ) : data.error && !isUnavailableError(data.error) ? (
            <div role="alert" className="space-y-2 rounded-sm border border-danger-border bg-danger-bg px-2 py-2 text-xs text-danger">
              <p>{localizedError(i18n, data.error)}</p>
              <Button
                variant="secondary"
                size="xs"
                onClick={() => void data.refresh()}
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
                const counts = group.team?.counts;
                const summary = counts ? t("teams.counts", {
                  agents: i18n.formatNumber(counts.agents),
                  active: i18n.formatNumber(counts.active_agents),
                  tasks: i18n.formatNumber(counts.tasks),
                  roles: i18n.formatNumber(counts.roles),
                  boosts: i18n.formatNumber(counts.boosts),
                }) : undefined;
                return (
                  <li
                    key={group.id}
                    data-roster-team={group.id}
                    className="border-t border-subtle first:border-t-0"
                  >
                    <button
                      type="button"
                      aria-label={group.name}
                      title={summary ? `${group.name} · ${summary}` : group.name}
                      aria-describedby={summary ? `${panelId}-counts` : undefined}
                      aria-expanded={!isCollapsed}
                      aria-controls={isCollapsed ? undefined : panelId}
                      onClick={() => toggleCollapsed(group.id)}
                      className="flex w-full items-center gap-1.5 rounded-md px-1 py-2 text-left text-sm text-primary transition-colors hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring motion-reduce:transition-none"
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
                    {summary && <span className="sr-only" id={`${panelId}-counts`}>{summary}</span>}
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
  );
  if (!drawerOpen) return panel;
  return (
    <Dialog open onOpenChange={open => { if (!open) onCloseDrawer?.(); }}>
      <DialogContent
        showCloseButton={false}
        aria-describedby={undefined}
        className="left-0 top-0 flex h-dvh w-72 max-w-[85vw] translate-x-0 translate-y-0 gap-0 rounded-none border-0 p-0"
        onCloseAutoFocus={event => {
          event.preventDefault();
          drawerTrigger?.current?.focus();
        }}
      >
        <DialogTitle className="sr-only">{t("hub.roster.title")}</DialogTitle>
        {panel}
      </DialogContent>
    </Dialog>
  );
}
