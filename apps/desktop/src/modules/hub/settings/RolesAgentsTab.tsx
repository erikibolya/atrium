import * as React from "react";
import { useQuery } from "@tanstack/react-query";
import { queryKeys } from "../../../lib/events/reconcile";
import { Plus, RefreshCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Select,
  Textarea,
} from "@atrium/ui";
import type { HubMessageKey } from "../catalog";
import { blocksResubmission, localizedError, requireResponseMatch } from "../errors";
import { useHubI18n } from "../i18n";
import { checkDirectory, checkSaved } from "../roster";
import { useRoster } from "../useRoster";
import {
  ModelAvailabilityWarnings,
  agentModel,
  roleModelSource,
  RoleRunSnapshots,
  effectiveModelLabel,
  effectiveVariant,
  groupRunSnapshotsByRole,
  localizedRoleName,
  pauseAffectsAgent,
  snapshotAppliesToAgent,
  snapshotAppliesToRole,
  sourceLabel,
} from "../model-display";
import type {
  AgentRosterView,
  AgentStatus,
  HubApi,
  RolePermissionValue,
  RoleView,
} from "../types";

const ROLE_KEY_RE = /^[a-z][a-z0-9_]{0,63}$/;
const PERMISSION_KEYS = ["edit", "shell", "subagent"] as const;
const MAX_ACTIVE_AGENTS = 500;

export interface RolesAgentsTabProps {
  api: HubApi;
  projectId: string;
  canManage: boolean;
  initialRoleKey?: string;
}

interface RoleFormState {
  key: string;
  name: string;
  teamId: string;
  description: string;
  agentName: string;
  model: string;
  prompt: string;
  permissions: Record<(typeof PERMISSION_KEYS)[number], "" | RolePermissionValue>;
}

const EMPTY_ROLE_FORM: RoleFormState = {
  key: "",
  name: "",
  teamId: "",
  description: "",
  agentName: "",
  model: "",
  prompt: "",
  permissions: { edit: "", shell: "", subagent: "" },
};

interface AgentFormState {
  name: string;
  roleKey: string;
  teamId: string;
  deskIndex: string;
  model: string;
  avatar: string;
  status: AgentStatus;
}

const EMPTY_AGENT_FORM: AgentFormState = {
  name: "",
  roleKey: "",
  teamId: "",
  deskIndex: "",
  model: "",
  avatar: "",
  status: "active",
};

function rolePermissionsFrom(role: RoleView): RoleFormState["permissions"] {
  return {
    edit: asPermission(role.permissions?.edit),
    shell: asPermission(role.permissions?.shell),
    subagent: asPermission(role.permissions?.subagent),
  };
}

function asPermission(value: unknown): "" | RolePermissionValue {
  return value === "allow" || value === "ask" || value === "deny" ? value : "";
}

function buildPermissions(
  permissions: RoleFormState["permissions"],
): Record<string, RolePermissionValue> {
  const result: Record<string, RolePermissionValue> = {};
  for (const key of PERMISSION_KEYS) {
    if (permissions[key]) result[key] = permissions[key] as RolePermissionValue;
  }
  return result;
}

export function RolesAgentsTab({ api, projectId, canManage: permitted, initialRoleKey = "" }: RolesAgentsTabProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const roster = useRoster(api, projectId);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<HubMessageKey | null>(null);

  const [roleScope, setRoleScope] = React.useState("");
  const [roleTeamFilter, setRoleTeamFilter] = React.useState("");
  const [roleKeyFilter, setRoleKeyFilter] = React.useState(initialRoleKey);
  const [agentTeamFilter, setAgentTeamFilter] = React.useState("");
  const [agentRoleFilter, setAgentRoleFilter] = React.useState(initialRoleKey);
  const [agentStatusFilter, setAgentStatusFilter] = React.useState("");

  const [roleFormOpen, setRoleFormOpen] = React.useState(false);
  const [editingRole, setEditingRole] = React.useState<RoleView | null>(null);
  const [roleForm, setRoleForm] = React.useState<RoleFormState>(EMPTY_ROLE_FORM);
  const [roleFormError, setRoleFormError] = React.useState<string | null>(null);

  const [agentFormOpen, setAgentFormOpen] = React.useState(false);
  const [editingAgent, setEditingAgent] = React.useState<AgentRosterView | null>(null);
  const [agentForm, setAgentForm] = React.useState<AgentFormState>(EMPTY_AGENT_FORM);
  const [agentFormError, setAgentFormError] = React.useState<string | null>(null);
  const [deleteAgentTarget, setDeleteAgentTarget] = React.useState<AgentRosterView | null>(null);

  // The unfiltered roster owns capacity, inheritance and assignment. Filters
  // affect the displayed rows only, including for a deep link into settings.
  const roleFilter = {
    ...(roleScope ? { scope: roleScope as "shared" | "team" } : {}),
    ...(roleTeamFilter ? { team_id: roleTeamFilter } : {}),
    ...(roleKeyFilter.trim() ? { role_key: roleKeyFilter.trim() } : {}),
  };
  const agentFilter = {
    ...(agentTeamFilter ? { team_id: agentTeamFilter } : {}),
    ...(agentRoleFilter ? { role_key: agentRoleFilter } : {}),
    ...(agentStatusFilter ? { status: agentStatusFilter as AgentStatus } : {}),
  };
  const filterRoles = Object.keys(roleFilter).length > 0;
  const filterAgents = Object.keys(agentFilter).length > 0;
  const selectedRoles = useQuery({
    queryKey: [...queryKeys.roster(projectId), "roles", roleFilter],
    enabled: filterRoles,
    gcTime: 0,
    retry: false,
    queryFn: async () => checkDirectory(projectId, await api.listRoles(projectId, roleFilter)),
  });
  const selectedAgents = useQuery({
    queryKey: [...queryKeys.roster(projectId), "agents", agentFilter],
    enabled: filterAgents,
    gcTime: 0,
    retry: false,
    queryFn: async () => checkDirectory(projectId, await api.listAgents(projectId, agentFilter)),
  });
  const readError = roster.error ?? selectedRoles.error ?? selectedAgents.error;
  const blocked = readError ?? (blocksResubmission(actionError) ? actionError : null);
  const canManage = permitted && !blocked && !roster.loading;
  const teams = blocked ? [] : roster.teams;
  const roleDirectory = blocked ? [] : roster.roles;
  const modelAvailability = blocked ? [] : roster.modelAvailability;
  const runSnapshotSources = blocked ? [] : roster.sources;
  const rolesLoading = roster.loading || (filterRoles && selectedRoles.isPending);
  const agentsLoading = roster.loading || (filterAgents && selectedAgents.isPending);
  const roles = blocked || rolesLoading ? [] : filterRoles ? selectedRoles.data ?? [] : roleDirectory;
  const agents = blocked || agentsLoading ? [] : filterAgents ? selectedAgents.data ?? [] : roster.agents;
  const refresh = async () => {
    await roster.refresh();
    setActionError(null);
    setNotice(null);
  };
  const formFailure = (caught: unknown, show: (text: string) => void) => {
    if (blocksResubmission(caught)) setActionError(caught);
    show(localizedError(i18n, caught));
  };

  const teamName = (teamId?: string) =>
    teams.find((team) => team.id === teamId)?.name ?? "";

  const openCreateRole = () => {
    setEditingRole(null);
    setRoleForm(EMPTY_ROLE_FORM);
    setRoleFormError(null);
    setRoleFormOpen(true);
  };

  const openEditRole = (role: RoleView) => {
    setEditingRole(role);
    setRoleForm({
      key: role.key,
      name: role.name,
      teamId: role.team_id ?? "",
      description: role.description ?? "",
      agentName: role.agent_name ?? "",
      model: role.model ?? "",
      prompt: role.prompt ?? "",
      permissions: rolePermissionsFrom(role),
    });
    setRoleFormError(null);
    setRoleFormOpen(true);
  };

  const handleSaveRole = () => {
    if (!canManage || pending) return;
    const key = roleForm.key.trim();
    const name = roleForm.name.trim();
    if (!editingRole && (!key || !name)) {
      setRoleFormError(t("roles.required"));
      return;
    }
    if (!editingRole && !ROLE_KEY_RE.test(key)) {
      setRoleFormError(t("roles.keyInvalid"));
      return;
    }
    if (!name) {
      setRoleFormError(t("roles.required"));
      return;
    }
    setRoleFormError(null);
    setActionError(null);
    setNotice(null);
    const permissions = buildPermissions(roleForm.permissions);
    const description = roleForm.description.trim();
    const agentName = roleForm.agentName.trim();
    const model = roleForm.model.trim();
    const prompt = roleForm.prompt;
    const previousPermissions = editingRole && rolePermissionsFrom(editingRole);
    const changes = editingRole && {
      ...(name !== editingRole.name ? { name } : {}),
      ...(description !== (editingRole.description ?? "").trim() ? { description: description || null } : {}),
      ...(agentName && agentName !== editingRole.agent_name ? { agent_name: agentName } : {}),
      ...(model !== (editingRole.model ?? "").trim() ? { model: model || null } : {}),
      ...(prompt !== (editingRole.prompt ?? "") ? { prompt } : {}),
      ...(previousPermissions && PERMISSION_KEYS.some(key => previousPermissions[key] !== roleForm.permissions[key])
        ? { permissions } : {}),
    };
    if (changes && !Object.keys(changes).length) {
      setRoleFormOpen(false);
      return;
    }
    setPending("save-role");
    const request = editingRole
      ? api.updateRole(projectId, editingRole.id, {
          ...changes,
          expected_revision: editingRole.revision,
        })
      : api.createRole(projectId, {
          key,
          name,
          ...(description ? { description } : {}),
          ...(roleForm.teamId ? { team_id: roleForm.teamId } : {}),
          ...(agentName ? { agent_name: agentName } : {}),
          ...(model ? { model } : {}),
          ...(prompt ? { prompt } : {}),
          ...(Object.keys(permissions).length > 0 ? { permissions } : {}),
        });
    request
      .then(async (saved) => {
        checkSaved(projectId, saved, editingRole);
        requireResponseMatch(saved.key === key && saved.name === name &&
          (!roleForm.teamId || saved.team_id === roleForm.teamId));
        await roster.refresh();
        setNotice(editingRole ? "roles.saved" : "roles.created");
        setRoleFormOpen(false);
        setEditingRole(null);
      })
      .catch((caught: unknown) => formFailure(caught, setRoleFormError))
      .finally(() => setPending(null));
  };

  const openCreateAgent = () => {
    setEditingAgent(null);
    setAgentForm({
      ...EMPTY_AGENT_FORM,
      roleKey: roles.find((role) => role.key !== "orchestrator")?.key ?? "",
    });
    setAgentFormError(null);
    setAgentFormOpen(true);
  };

  const openEditAgent = (agent: AgentRosterView) => {
    setEditingAgent(agent);
    setAgentForm({
      name: agent.name,
      roleKey: agent.role_key ?? "",
      teamId: agent.team_id ?? "",
      deskIndex: agent.desk_index !== undefined ? String(agent.desk_index) : "",
      model: agent.model ?? "",
      avatar: agent.avatar ?? "",
      status: agent.status,
    });
    setAgentFormError(null);
    setAgentFormOpen(true);
  };

  const handleSaveAgent = () => {
    if (!canManage || pending) return;
    const name = agentForm.name.trim();
    const roleKey = agentForm.roleKey.trim();
    if (!name || !roleKey) {
      setAgentFormError(t("agents.required"));
      return;
    }
    if (!editingAgent && roleKey === "orchestrator") {
      setAgentFormError(t("agents.orchestratorSingleton"));
      return;
    }
    if (
      editingAgent?.role_key === "orchestrator" &&
      (roleKey !== "orchestrator" || agentForm.status !== "active")
    ) {
      setAgentFormError(t("agents.orchestratorSingleton"));
      return;
    }
    let deskIndex: number | undefined;
    if (agentForm.deskIndex.trim()) {
      if (!/^\d+$/.test(agentForm.deskIndex.trim())) {
        setAgentFormError(t("agents.deskInvalid"));
        return;
      }
      deskIndex = Number.parseInt(agentForm.deskIndex.trim(), 10);
      if (!Number.isFinite(deskIndex) || deskIndex < 0 || deskIndex > 100000) {
        setAgentFormError(t("agents.deskInvalid"));
        return;
      }
    }
    const avatar = agentForm.avatar.trim();
    if (avatar && avatar.length > 64) {
      setAgentFormError(t("agents.avatarInvalid"));
      return;
    }
    setAgentFormError(null);
    setPending("save-agent");
    setActionError(null);
    setNotice(null);
    const model = agentForm.model.trim();
    const request = editingAgent
      ? api.updateAgent(projectId, editingAgent.id, {
          name,
          role_key: roleKey,
          ...(agentForm.teamId ? { team_id: agentForm.teamId } : {}),
          ...(deskIndex !== undefined ? { desk_index: deskIndex } : {}),
          status: agentForm.status,
          model: model ? model : null,
          avatar: avatar ? avatar : null,
          expected_revision: editingAgent.revision,
        })
      : api.createAgent(projectId, {
          name,
          role_key: roleKey,
          ...(agentForm.teamId ? { team_id: agentForm.teamId } : {}),
          ...(deskIndex !== undefined ? { desk_index: deskIndex } : {}),
          ...(model ? { model } : {}),
          ...(avatar ? { avatar } : {}),
        });
    request
      .then(async (saved) => {
        checkSaved(projectId, saved, editingAgent);
        requireResponseMatch(saved.name === name && saved.role_key === roleKey && saved.status === agentForm.status &&
          (!agentForm.teamId || saved.team_id === agentForm.teamId) &&
          (deskIndex === undefined || saved.desk_index === deskIndex));
        await roster.refresh();
        if (!editingAgent && ((agentRoleFilter && agentRoleFilter !== roleKey) ||
            (agentTeamFilter && agentTeamFilter !== saved.team_id) ||
            (agentStatusFilter && agentStatusFilter !== saved.status))) {
          setAgentTeamFilter("");
          setAgentRoleFilter("");
          setAgentStatusFilter("");
        }
        setNotice(editingAgent ? "agents.saved" : "agents.created");
        setAgentFormOpen(false);
        setEditingAgent(null);
      })
      .catch((caught: unknown) => formFailure(caught, setAgentFormError))
      .finally(() => setPending(null));
  };

  const toggleAgentStatus = (agent: AgentRosterView) => {
    if (!canManage || pending || agent.role_key === "orchestrator") return;
    const nextStatus: AgentStatus = agent.status === "active" ? "disabled" : "active";
    setPending(`status-${agent.id}`);
    setActionError(null);
    setNotice(null);
    api
      .updateAgent(projectId, agent.id, {
        status: nextStatus,
        expected_revision: agent.revision,
      })
      .then(async (saved) => {
        checkSaved(projectId, saved, agent);
        requireResponseMatch(saved.status === nextStatus);
        await roster.refresh();
        setNotice(nextStatus === "active" ? "agents.enabled" : "agents.disabled");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleDeleteAgent = () => {
    if (!canManage || !deleteAgentTarget || pending || deleteAgentTarget.role_key === "orchestrator") return;
    const target = deleteAgentTarget;
    setDeleteAgentTarget(null);
    setPending(`delete-${target.id}`);
    setActionError(null);
    setNotice(null);
    api
      .deleteAgent(projectId, target.id)
      .then(async () => {
        await roster.refresh();
        setNotice("agents.deleted");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const roleKeys = React.useMemo(() => {
    const keys = new Set<string>();
    for (const role of [...roleDirectory, ...roles]) keys.add(role.key);
    if (keys.size === 0) {
      keys.add("orchestrator");
      keys.add("designer");
      keys.add("programmer");
      keys.add("reviewer");
      keys.add("qa");
    }
    return [...keys].sort();
  }, [roles, roleDirectory]);

  const activeCount = blocked ? 0 : roster.agents.filter(agent => agent.status === "active").length;
  const rolesByKey = React.useMemo(
    () => new Map(roleDirectory.map((role) => [role.key, role])),
    [roleDirectory],
  );
  const rolesById = React.useMemo(
    () => new Map(roleDirectory.map((role) => [role.id, role])),
    [roleDirectory],
  );
  const modelForAgent = (agent: AgentRosterView) => agentModel(t, agent,
    (agent.role_id ? rolesById.get(agent.role_id) : undefined) ??
    roleDirectory.find(role => role.key === agent.role_key && role.team_id === agent.team_id) ??
    roleDirectory.find(role => role.key === agent.role_key && !role.team_id));
  const editingModel = editingAgent && !blocked ? modelForAgent(editingAgent) : null;
  const runSnapshotsByRole = React.useMemo(
    () =>
      groupRunSnapshotsByRole(runSnapshotSources, (roleKey, teamId) => {
        const teamRole = teamId
          ? roleDirectory.find((role) => role.key === roleKey && role.team_id === teamId)
          : undefined;
        const sharedRole = roleDirectory.find((role) => role.key === roleKey && !role.team_id);
        const role = teamRole ?? sharedRole ?? rolesByKey.get(roleKey);
        return localizedRoleName(t, roleKey, role?.name);
      }),
    [roleDirectory, rolesByKey, runSnapshotSources, t],
  );

  return (
    <div data-settings-tab="roles-agents" className="grid gap-4">
      {!permitted ? (
        <p className="rounded-sm border border-default bg-panel-raised px-2 py-1 text-xs text-secondary">
          {t("settings.managerOnly")}
        </p>
      ) : null}
      {notice ? (
        <p
          role="status"
          data-settings-notice={notice}
          className="rounded-sm border border-success-border bg-success-bg px-2 py-1 text-xs text-success"
        >
          {t(notice)}
        </p>
      ) : null}
      {actionError || readError ? (
        <p
          role="alert"
          className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          {localizedError(i18n, actionError ?? readError)}
        </p>
      ) : null}
      {roster.availabilityError && <p role="status" className="text-xs text-warning">{t("models.refreshError")}</p>}
      <ModelAvailabilityWarnings items={modelAvailability} />

      <section className="grid gap-2" aria-label={t("roles.title")}>
        <div className="flex flex-wrap items-center gap-2">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
            {t("roles.title")}
          </h3>
          <Badge variant="outline" data-role-count={roles.length}>
            {i18n.formatNumber(roles.length)}
          </Badge>
          <div className="ml-auto flex items-center gap-1">
            <Button
              variant="ghost"
              size="xs"
              onClick={() => void refresh()}
              disabled={roster.isFetching || selectedRoles.isFetching || selectedAgents.isFetching || !!pending}
            >
              <RefreshCw className="size-3" aria-hidden="true" />
              {t("common.refresh")}
            </Button>
            {canManage ? (
              <Button variant="primary" size="xs" onClick={openCreateRole}>
                <Plus className="size-3" aria-hidden="true" />
                {t("roles.new")}
              </Button>
            ) : null}
          </div>
        </div>
        <div className="grid gap-2 rounded-md border border-subtle bg-panel p-2 sm:grid-cols-3">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-roles-filter-scope">
            {t("roles.filterScope")}
            <Select
              id="hub-roles-filter-scope"
              value={roleScope}
              onChange={(event) => setRoleScope(event.target.value)}
            >
              <option value="">{t("roles.filterScope.all")}</option>
              <option value="shared">{t("roles.filterScope.shared")}</option>
              <option value="team">{t("roles.filterScope.team")}</option>
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-roles-filter-team">
            {t("roles.filterTeam")}
            <Select
              id="hub-roles-filter-team"
              value={roleTeamFilter}
              onChange={(event) => setRoleTeamFilter(event.target.value)}
            >
              <option value="">{t("roles.filterAllTeams")}</option>
              {teams.map((team) => (
                <option key={team.id} value={team.id}>
                  {team.name}
                </option>
              ))}
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-roles-filter-key">
            {t("roles.filterRoleKey")}
            <Input
              id="hub-roles-filter-key"
              value={roleKeyFilter}
              onChange={(event) => setRoleKeyFilter(event.target.value)}
            />
          </label>
        </div>
        {rolesLoading && roles.length === 0 ? (
          <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
            {t("settings.loading")}
          </p>
        ) : null}
        {!rolesLoading && !blocked && roles.length === 0 ? (
          <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
            {t("roles.empty")}
          </p>
        ) : null}
        {roles.length > 0 ? (
          <ul className="grid gap-2" role="list" aria-label={t("roles.title")}>
            {roles.map((role) => {
              const effective = effectiveModelLabel(t, role);
              const variant = effectiveVariant(role);
              const source = roleModelSource(role);
              const runSnapshots = (runSnapshotsByRole.get(role.key) ?? []).filter(
                (snapshot) => snapshotAppliesToRole(snapshot, role, roleDirectory),
              );
              return (
              <li
                key={role.id}
                data-role-id={role.id}
                data-role-key={role.key}
                data-role-effective-model={effective}
                data-role-model-source={source}
                className="grid gap-1 rounded-md border border-subtle bg-panel p-2 text-xs"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="font-medium text-primary">{localizedRoleName(t, role.key, role.name)}</span>
                  <span className="font-mono text-xs text-muted">{role.key}</span>
                  <Badge variant={role.team_id ? "info" : "outline"}>
                    {role.team_id
                      ? role.team_name || teamName(role.team_id) || role.team_id
                      : t("roles.shared")}
                  </Badge>
                  {role.is_system ? <Badge variant="neutral">{t("roles.system")}</Badge> : null}
                  <Badge variant="outline">
                    {t(role.agent_count === 1 ? "roles.oneAgent" : "roles.agentCount", { count: role.agent_count })}
                  </Badge>
                  {canManage ? (
                    <Button
                      variant="secondary"
                      size="xs"
                      className="ml-auto"
                      data-role-action="edit"
                      onClick={() => openEditRole(role)}
                    >
                      {t("common.edit")}
                    </Button>
                  ) : null}
                </div>
                <p className="text-xs text-muted">
                  {role.agent_name || "—"}
                  {` · ${t("models.effective")}: ${effective}`}
                  {variant ? ` · ${t("models.variant")}: ${variant}` : ""}
                  {` · ${t("models.source")}: ${sourceLabel(t, source)}`}
                  {Object.keys(role.permissions ?? {}).length > 0
                    ? ` · ${Object.entries(role.permissions)
                        .map(([key, value]) => `${key}:${value}`)
                        .join(" ")}`
                    : ""}
                </p>
                <RoleRunSnapshots snapshots={runSnapshots} scope="role" />
                {role.prompt ? (
                  <details className="text-secondary">
                    <summary className="cursor-pointer font-medium">{t("roles.prompt")}</summary>
                    <p className="whitespace-pre-wrap [overflow-wrap:anywhere]">{role.prompt}</p>
                  </details>
                ) : null}
              </li>
              );
            })}
          </ul>
        ) : null}
      </section>

      <section className="grid gap-2" aria-label={t("agents.title")}>
        <div className="flex flex-wrap items-center gap-2">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
            {t("agents.title")}
          </h3>
          <Badge variant="outline" data-agent-count={agents.length}>
            {i18n.formatNumber(agents.length)}
          </Badge>
          <span className="text-xs text-muted" data-agent-capacity={activeCount}>
            {t("agents.capacity", {
              active: i18n.formatNumber(activeCount),
              max: i18n.formatNumber(MAX_ACTIVE_AGENTS),
            })}
          </span>
          <div className="ml-auto flex items-center gap-1">
            {canManage ? (
              <Button variant="primary" size="xs" onClick={openCreateAgent}>
                <Plus className="size-3" aria-hidden="true" />
                {t("agents.new")}
              </Button>
            ) : null}
          </div>
        </div>
        <div className="grid gap-2 rounded-md border border-subtle bg-panel p-2 sm:grid-cols-3">
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agents-filter-team">
            {t("agents.team")}
            <Select
              id="hub-agents-filter-team"
              value={agentTeamFilter}
              onChange={(event) => setAgentTeamFilter(event.target.value)}
            >
              <option value="">{t("roles.filterAllTeams")}</option>
              {teams.map((team) => (
                <option key={team.id} value={team.id}>
                  {team.name}
                </option>
              ))}
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agents-filter-role">
            {t("agents.filterRole")}
            <Select
              id="hub-agents-filter-role"
              value={agentRoleFilter}
              onChange={(event) => setAgentRoleFilter(event.target.value)}
            >
              <option value="">{t("agents.filterAllRoles")}</option>
              {roleKeys.map((key) => (
                <option key={key} value={key}>
                  {key}
                </option>
              ))}
            </Select>
          </label>
          <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agents-filter-status">
            {t("agents.filterStatus")}
            <Select
              id="hub-agents-filter-status"
              value={agentStatusFilter}
              onChange={(event) => setAgentStatusFilter(event.target.value)}
            >
              <option value="">{t("agents.filterStatusAll")}</option>
              <option value="active">{t("agents.statusActive")}</option>
              <option value="disabled">{t("agents.statusDisabled")}</option>
            </Select>
          </label>
        </div>
        {agentsLoading && agents.length === 0 ? (
          <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
            {t("settings.loading")}
          </p>
        ) : null}
        {!agentsLoading && !blocked && agents.length === 0 ? (
          <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
            {t("agents.empty")}
          </p>
        ) : null}
        {agents.length > 0 ? (
          <ul className="grid gap-2" role="list" aria-label={t("agents.title")}>
            {agents.map((agent) => {
              const {effective, variant, source} = modelForAgent(agent);
              const activeModel = roster.activeModel(agent);
              const agentRoleKey =
                agent.role_key ??
                (agent.role_id ? rolesById.get(agent.role_id)?.key : undefined);
              const pausedForAgent = modelAvailability.some((item) =>
                pauseAffectsAgent(item, agentRoleKey, agent.team_id, agent.id),
              );
              const runSnapshots = agentRoleKey
                ? (runSnapshotsByRole.get(agentRoleKey) ?? []).filter((snapshot) =>
                    snapshotAppliesToAgent(snapshot, agentRoleKey, agent.team_id, agent.id),
                  )
                : [];
              return (
              <li
                key={agent.id}
                data-agent-id={agent.id}
                data-agent-status={agent.status}
                data-agent-orchestrator-singleton={
                  agent.role_key === "orchestrator" ? "true" : undefined
                }
                data-agent-effective-model={effective}
                data-agent-effective-variant={variant ?? ""}
                data-agent-model-source={source}
                data-agent-model-unavailable={pausedForAgent ? "true" : "false"}
                className="grid gap-1 rounded-md border border-subtle bg-panel p-2 text-xs"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="font-medium text-primary">{agent.name}</span>
                  <Badge variant={agent.status === "active" ? "success" : "neutral"}>
                    {agent.status === "active"
                      ? t("agents.statusActive")
                      : t("agents.statusDisabled")}
                  </Badge>
                  <span className="font-mono text-xs text-muted">
                    {agent.role_key ?? "—"}
                  </span>
                  {agent.role_key === "orchestrator" ? (
                    <Badge variant="outline" data-orchestrator-singleton="true">
                      {t("agents.systemManaged")}
                    </Badge>
                  ) : null}
                  <Badge variant="outline">
                    {agent.team_name || teamName(agent.team_id) || t("agents.teamAuto")}
                  </Badge>
                  {agent.desk_index !== undefined ? (
                    <Badge variant="outline">
                      {t("agents.desk")} {agent.desk_index}
                    </Badge>
                  ) : null}
                  {agent.avatar ? <Badge variant="info">{agent.avatar}</Badge> : null}
                  {pausedForAgent ? (
                    <Badge variant="warning" data-agent-model-paused="true">
                      {t("models.unavailable.activeForAgent")}
                    </Badge>
                  ) : null}
                </div>
                <p className="text-[11px] text-muted">
                  {activeModel || runSnapshots.length ? `${t("models.nextWork")} · ` : ""}
                  {`${t("models.effective")}: ${effective}`}
                  {variant ? ` · ${t("models.variant")}: ${variant}` : ""}
                  {` · ${t("models.source")}: ${sourceLabel(t, source)}`}
                </p>
                {activeModel && !runSnapshots.some(snapshot => snapshot.model === activeModel) && (
                  <p className="text-[11px] text-info [overflow-wrap:anywhere]">
                    {t("models.currentRun")}: {activeModel}
                  </p>
                )}
                <RoleRunSnapshots snapshots={runSnapshots} scope="agent" />
                {canManage ? (
                  <div className="flex flex-wrap items-center gap-1">
                    <Button
                      variant="secondary"
                      size="xs"
                      data-agent-action="edit"
                      onClick={() => openEditAgent(agent)}
                      disabled={pending !== null}
                    >
                      {t("common.edit")}
                    </Button>
                    <Button
                      variant="secondary"
                      size="xs"
                      data-agent-action={agent.status === "active" ? "disable" : "enable"}
                      onClick={() => toggleAgentStatus(agent)}
                      disabled={pending !== null || agent.role_key === "orchestrator"}
                      title={
                        agent.role_key === "orchestrator"
                          ? t("agents.orchestratorSingleton")
                          : undefined
                      }
                    >
                      {agent.status === "active" ? t("agents.disable") : t("agents.enable")}
                    </Button>
                    <Button
                      variant="ghost"
                      size="xs"
                      data-agent-action="delete"
                      onClick={() => setDeleteAgentTarget(agent)}
                      disabled={pending !== null || agent.role_key === "orchestrator"}
                      title={
                        agent.role_key === "orchestrator"
                          ? t("agents.orchestratorSingleton")
                          : undefined
                      }
                      className="text-danger"
                    >
                      <Trash2 className="size-3" aria-hidden="true" />
                      {t("agents.delete")}
                    </Button>
                  </div>
                ) : null}
              </li>
              );
            })}
          </ul>
        ) : null}
      </section>

      <Dialog open={roleFormOpen} onOpenChange={open => { if (!pending) setRoleFormOpen(open); }}>
        <DialogContent className="max-w-lg max-h-[85vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>{editingRole ? t("roles.editTitle") : t("roles.createTitle")}</DialogTitle>
            <DialogDescription>{editingRole?.key ?? t("roles.title")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-role-key">
                {t("roles.key")}
                <Input
                  id="hub-role-key"
                  value={roleForm.key}
                  disabled={Boolean(editingRole)}
                  onChange={(event) => setRoleForm({ ...roleForm, key: event.target.value })}
                  required
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-role-name">
                {t("roles.name")}
                <Input
                  id="hub-role-name"
                  value={roleForm.name}
                  onChange={(event) => setRoleForm({ ...roleForm, name: event.target.value })}
                  required
                />
              </label>
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-role-team">
                {t("roles.team")}
                <Select
                  id="hub-role-team"
                  value={roleForm.teamId}
                  disabled={Boolean(editingRole)}
                  onChange={(event) => setRoleForm({ ...roleForm, teamId: event.target.value })}
                >
                  <option value="">{t("roles.shared")}</option>
                  {teams
                    .filter((team) => !team.archived_at)
                    .map((team) => (
                      <option key={team.id} value={team.id}>
                        {team.name}
                      </option>
                    ))}
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-role-agent-name">
                {t("roles.agentName")}
                <Input
                  id="hub-role-agent-name"
                  value={roleForm.agentName}
                  onChange={(event) => setRoleForm({ ...roleForm, agentName: event.target.value })}
                />
              </label>
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-role-model">
              {t("roles.model")}
              <Input
                id="hub-role-model"
                aria-describedby="hub-role-model-hint"
                placeholder={t("roles.modelFormat")}
                value={roleForm.model}
                onChange={(event) => setRoleForm({ ...roleForm, model: event.target.value })}
              />
            </label>
            <p id="hub-role-model-hint" className="text-xs text-muted">
              {t(roleForm.key.trim() === "designer" ? "roles.designerModelHint" : "agents.modelInheritHint")}
            </p>
            {editingRole ? (
              <p
                className="text-[11px] text-secondary"
                data-dialog-role-effective-model={effectiveModelLabel(t, editingRole)}
                data-dialog-model-source={
                  roleModelSource(editingRole)
                }
              >
                {`${t("models.effective")}: ${effectiveModelLabel(t, editingRole)}`}
                {effectiveVariant(editingRole)
                  ? ` · ${t("models.variant")}: ${effectiveVariant(editingRole)}`
                  : ""}
                {` · ${t("models.source")}: ${sourceLabel(
                  t,
                  roleModelSource(editingRole),
                )}`}
              </p>
            ) : null}
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-role-description">
              {t("roles.description")}
              <Textarea
                id="hub-role-description"
                rows={2}
                value={roleForm.description}
                onChange={(event) => setRoleForm({ ...roleForm, description: event.target.value })}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-role-prompt">
              {t("roles.prompt")}
              <Textarea
                id="hub-role-prompt"
                rows={4}
                value={roleForm.prompt}
                onChange={(event) => setRoleForm({ ...roleForm, prompt: event.target.value })}
              />
            </label>
            <fieldset className="grid gap-2 rounded-sm border border-subtle p-2">
              <legend className="px-1 text-xs text-secondary">{t("roles.permissions")}</legend>
              <div className="grid gap-2 sm:grid-cols-3">
                {PERMISSION_KEYS.map((permission) => (
                  <label
                    key={permission}
                    className="grid gap-1 text-xs text-secondary"
                    htmlFor={`hub-role-perm-${permission}`}
                  >
                    {t(`roles.permission.${permission}`)}
                    <Select
                      id={`hub-role-perm-${permission}`}
                      value={roleForm.permissions[permission]}
                      onChange={(event) =>
                        setRoleForm({
                          ...roleForm,
                          permissions: {
                            ...roleForm.permissions,
                            [permission]: event.target.value as "" | RolePermissionValue,
                          },
                        })
                      }
                    >
                      <option value="">{t("roles.permission.inherit")}</option>
                      <option value="allow">{t("roles.permission.allow")}</option>
                      <option value="ask">{t("roles.permission.ask")}</option>
                      <option value="deny">{t("roles.permission.deny")}</option>
                    </Select>
                  </label>
                ))}
              </div>
            </fieldset>
            {roleFormError ? (
              <p role="alert" className="text-xs text-danger">
                {roleFormError}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setRoleFormOpen(false)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleSaveRole} disabled={!canManage || pending !== null}>
              {pending === "save-role"
                ? t("common.working")
                : editingRole
                  ? t("roles.save")
                  : t("roles.create")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={agentFormOpen} onOpenChange={open => { if (!pending) setAgentFormOpen(open); }}>
        <DialogContent className="max-w-lg max-h-[85vh] overflow-y-auto">
          <DialogHeader>
            <DialogTitle>
              {editingAgent ? t("agents.editTitle") : t("agents.createTitle")}
            </DialogTitle>
            <DialogDescription>{editingAgent?.id ?? t("agents.title")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-name">
              {t("agents.name")}
              <Input
                id="hub-agent-name"
                value={agentForm.name}
                onChange={(event) => setAgentForm({ ...agentForm, name: event.target.value })}
                required
              />
            </label>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-role">
                {t("agents.role")}
                <Select
                  id="hub-agent-role"
                  value={agentForm.roleKey}
                  disabled={editingAgent?.role_key === "orchestrator"}
                  onChange={(event) => setAgentForm({ ...agentForm, roleKey: event.target.value })}
                >
                  <option value="">—</option>
                  {roleKeys
                    .filter((key) =>
                      editingAgent?.role_key === "orchestrator"
                        ? key === "orchestrator"
                        : key !== "orchestrator",
                    )
                    .map((key) => (
                      <option key={key} value={key}>
                        {key}
                      </option>
                    ))}
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-team">
                {t("agents.team")}
                <Select
                  id="hub-agent-team"
                  value={agentForm.teamId}
                  onChange={(event) => setAgentForm({ ...agentForm, teamId: event.target.value })}
                >
                  <option value="">{t("agents.teamAuto")}</option>
                  {teams
                    .filter((team) => !team.archived_at)
                    .map((team) => (
                      <option key={team.id} value={team.id}>
                        {team.name}
                      </option>
                    ))}
                </Select>
              </label>
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-desk">
                {t("agents.desk")}
                <Input
                  id="hub-agent-desk"
                  inputMode="numeric"
                  placeholder={t("agents.deskNone")}
                  value={agentForm.deskIndex}
                  onChange={(event) => setAgentForm({ ...agentForm, deskIndex: event.target.value })}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-model">
                {t("agents.model")}
                <Input
                  id="hub-agent-model"
                  value={agentForm.model}
                  onChange={(event) => setAgentForm({ ...agentForm, model: event.target.value })}
                />
              </label>
            </div>
            <p className="text-[11px] text-muted">{t("agents.modelInheritHint")}</p>
            {editingModel && (
              <p className="text-[11px] text-secondary" data-dialog-agent-effective-model={editingModel.effective}
                data-dialog-model-source={editingModel.source}>
                {`${t("models.effective")}: ${editingModel.effective}`}
                {editingModel.variant ? ` · ${t("models.variant")}: ${editingModel.variant}` : ""}
                {` · ${t("models.source")}: ${sourceLabel(t, editingModel.source)}`}
              </p>
            )}
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-avatar">
                {t("agents.avatar")}
                <Input
                  id="hub-agent-avatar"
                  value={agentForm.avatar}
                  onChange={(event) => setAgentForm({ ...agentForm, avatar: event.target.value })}
                />
              </label>
              {editingAgent ? (
                <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-agent-status">
                  {t("agents.status")}
                  <Select
                    id="hub-agent-status"
                    value={agentForm.status}
                    disabled={editingAgent.role_key === "orchestrator"}
                    onChange={(event) =>
                      setAgentForm({ ...agentForm, status: event.target.value as AgentStatus })
                    }
                  >
                    <option value="active">{t("agents.statusActive")}</option>
                    <option value="disabled">{t("agents.statusDisabled")}</option>
                  </Select>
                </label>
              ) : null}
            </div>
            {agentFormError ? (
              <p role="alert" className="text-xs text-danger">
                {agentFormError}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setAgentFormOpen(false)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleSaveAgent} disabled={!canManage || pending !== null}>
              {pending === "save-agent"
                ? t("common.working")
                : editingAgent
                  ? t("agents.save")
                  : t("agents.create")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={canManage && deleteAgentTarget !== null}
        onOpenChange={(open) => {
          if (!open) setDeleteAgentTarget(null);
        }}
        title={t("agents.deleteTitle")}
        description={
          deleteAgentTarget
            ? `${deleteAgentTarget.name} — ${t("agents.deleteDesc")}`
            : undefined
        }
        consequences={[t("agents.deleteConsequence1"), t("agents.deleteConsequence2")]}
        confirmLabel={t("agents.delete")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pending !== null}
        onConfirm={handleDeleteAgent}
      />
    </div>
  );
}
