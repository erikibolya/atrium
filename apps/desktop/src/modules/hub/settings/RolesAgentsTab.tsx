import * as React from "react";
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
import { localizedError } from "../errors";
import { useHubI18n } from "../i18n";
import {
  ModelAvailabilityWarnings,
  agentModel,
  roleModelSource,
  useModelAvailability,
  RoleRunSnapshots,
  effectiveModelLabel,
  effectiveVariant,
  groupRunSnapshotsByRole,
  localizedRoleName,
  pauseAffectsAgent,
  snapshotAppliesToAgent,
  snapshotAppliesToRole,
  sourceLabel,
  type RunSnapshotSource,
} from "../model-display";
import type {
  AgentRosterView,
  AgentStatus,
  HubApi,
  RolePermissionValue,
  RoleView,
  TeamView,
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

export function RolesAgentsTab({ api, projectId, canManage, initialRoleKey = "" }: RolesAgentsTabProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [teams, setTeams] = React.useState<TeamView[]>([]);
  const [roles, setRoles] = React.useState<RoleView[]>([]);
  // Filtering role rows must not reassign existing snapshots or change agent inheritance.
  const [roleDirectory, setRoleDirectory] = React.useState<RoleView[]>([]);
  const [agents, setAgents] = React.useState<AgentRosterView[]>([]);
  const [runSnapshotSources, setRunSnapshotSources] = React.useState<
    RunSnapshotSource[]
  >([]);
  const [rolesLoading, setRolesLoading] = React.useState(true);
  const [agentsLoading, setAgentsLoading] = React.useState(true);
  const [rolesError, setRolesError] = React.useState<unknown>(null);
  const [agentsError, setAgentsError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const availability = useModelAvailability(api, projectId, reloadKey);
  const modelAvailability = availability.data ?? [];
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

  React.useEffect(() => {
    let cancelled = false;
    // A prefiltered deep link still needs the complete directory for agent
    // inheritance and the role selector, even before the filter is cleared.
    if (initialRoleKey) {
      void api.listRoles(projectId).then(items => {
        if (!cancelled) setRoleDirectory(items);
      }).catch(() => { if (!cancelled) setRoleDirectory([]); });
    }
    api
      .listTeams(projectId)
      .then((items) => {
        if (!cancelled) setTeams(items);
      })
      .catch(() => {
        if (!cancelled) setTeams([]);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, reloadKey, initialRoleKey]);

  React.useEffect(() => {
    let cancelled = false;
    setRolesLoading(true);
    setRolesError(null);
    const query = {
      ...(roleScope ? { scope: roleScope as "shared" | "team" } : {}),
      ...(roleTeamFilter ? { team_id: roleTeamFilter } : {}),
      ...(roleKeyFilter.trim() ? { role_key: roleKeyFilter.trim() } : {}),
    };
    api
      .listRoles(projectId, query)
      .then((items) => {
        if (cancelled) return;
        setRoles(items);
        if (!Object.keys(query).length) setRoleDirectory(items);
        setRolesLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setRolesError(caught);
        setRolesLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, roleScope, roleTeamFilter, roleKeyFilter, reloadKey]);

  React.useEffect(() => {
    let cancelled = false;
    setAgentsLoading(true);
    setAgentsError(null);
    const query = {
      ...(agentTeamFilter ? { team_id: agentTeamFilter } : {}),
      ...(agentRoleFilter ? { role_key: agentRoleFilter } : {}),
      ...(agentStatusFilter ? { status: agentStatusFilter as AgentStatus } : {}),
    };
    api
      .listAgents(projectId, query)
      .then((items) => {
        if (cancelled) return;
        setAgents(items);
        setAgentsLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setAgentsError(caught);
        setAgentsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, agentTeamFilter, agentRoleFilter, agentStatusFilter, reloadKey]);

  React.useEffect(() => {
    let cancelled = false;
    api
      .listProjectRuns(projectId, {
        status: ["starting", "running", "waiting_for_approval"],
        limit: 50,
      })
      .then(async (page) => {
        const activeRuns = (page?.items ?? []).filter(
          (run) =>
            run.status === "starting" ||
            run.status === "running" ||
            run.status === "waiting_for_approval",
        );
        const taskMeta: Record<string, { roleKey?: string; teamId?: string }> = {};
        const taskIds = Array.from(new Set(activeRuns.map((run) => run.task_id)));
        await Promise.all(
          taskIds.map(async (taskId) => {
            try {
              const task = await api.getTask(taskId);
              taskMeta[taskId] = {
                roleKey: task.role_key,
                teamId: task.team_id,
              };
            } catch {
              // Role enrichment is best-effort; the role snapshot still shows when available.
            }
          }),
        );
        if (cancelled) return;
        setRunSnapshotSources(
          activeRuns.map((run) => ({
            runId: run.id,
            taskRoleKey: taskMeta[run.task_id]?.roleKey,
            taskTeamId: taskMeta[run.task_id]?.teamId,
            agentId: run.agent_id,
            agentTeamId: run.agent_team_id ?? taskMeta[run.task_id]?.teamId,
            agentModel: run.agent_model,
            agentModelSource: run.agent_model_source,
            reviewerAgentId: run.reviewer_agent_id,
            reviewerTeamId: run.reviewer_team_id ?? taskMeta[run.task_id]?.teamId,
            reviewerModel: run.reviewer_model,
            reviewerModelSource: run.reviewer_model_source,
          })),
        );
      })
      .catch(() => {
        if (!cancelled) setRunSnapshotSources([]);
      });
    return () => {
      cancelled = true;
    };
  }, [api, projectId, reloadKey]);

  React.useEffect(() => {
    setNotice(null);
    setActionError(null);
  }, [projectId]);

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
      .then((saved) => {
        setRoles((previous) => {
          if (editingRole) {
            return previous.map((role) => (role.id === saved.id ? saved : role));
          }
          return [saved, ...previous];
        });
        setRoleDirectory(previous => [saved, ...previous.filter(role => role.id !== saved.id)]);
        // Refresh inherited agent selections from the server after a role edit.
        setReloadKey(key => key + 1);
        setNotice(editingRole ? "roles.saved" : "roles.created");
        setRoleFormOpen(false);
        setEditingRole(null);
      })
      .catch((caught: unknown) => setRoleFormError(localizedError(i18n, caught)))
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
      .then((saved) => {
        setAgents((previous) => {
          if (editingAgent) {
            return previous.map((agent) => (agent.id === saved.id ? saved : agent));
          }
          return [saved, ...previous];
        });
        void availability.refetch();
        setNotice(editingAgent ? "agents.saved" : "agents.created");
        setAgentFormOpen(false);
        setEditingAgent(null);
      })
      .catch((caught: unknown) => setAgentFormError(localizedError(i18n, caught)))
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
      .then((saved) => {
        setAgents((previous) =>
          previous.map((item) => (item.id === saved.id ? saved : item)),
        );
        setNotice(nextStatus === "active" ? "agents.enabled" : "agents.disabled");
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleDeleteAgent = () => {
    if (!deleteAgentTarget || pending || deleteAgentTarget.role_key === "orchestrator") return;
    const target = deleteAgentTarget;
    setDeleteAgentTarget(null);
    setPending(`delete-${target.id}`);
    setActionError(null);
    setNotice(null);
    api
      .deleteAgent(projectId, target.id)
      .then(() => {
        setAgents((previous) => previous.filter((agent) => agent.id !== target.id));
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

  const activeCount = agents.filter((agent) => agent.status === "active").length;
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
  const editingModel = editingAgent ? modelForAgent(editingAgent) : null;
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
      {!canManage ? (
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
      {actionError ? (
        <p
          role="alert"
          className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          {localizedError(i18n, actionError)}
        </p>
      ) : null}
      {availability.isError && <p role="status" className="text-xs text-warning">{t("models.refreshError")}</p>}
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
              onClick={() => setReloadKey((key) => key + 1)}
              disabled={rolesLoading}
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
        {rolesError ? (
          <p role="alert" className="rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
            {localizedError(i18n, rolesError)}
          </p>
        ) : null}
        {!rolesLoading && !rolesError && roles.length === 0 ? (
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
        {agentsError ? (
          <p role="alert" className="rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger">
            {localizedError(i18n, agentsError)}
          </p>
        ) : null}
        {!agentsLoading && !agentsError && agents.length === 0 ? (
          <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
            {t("agents.empty")}
          </p>
        ) : null}
        {agents.length > 0 ? (
          <ul className="grid gap-2" role="list" aria-label={t("agents.title")}>
            {agents.map((agent) => {
              const {effective, variant, source} = modelForAgent(agent);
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
                  {agent.active_model || runSnapshots.length ? `${t("models.nextWork")} · ` : ""}
                  {`${t("models.effective")}: ${effective}`}
                  {variant ? ` · ${t("models.variant")}: ${variant}` : ""}
                  {` · ${t("models.source")}: ${sourceLabel(t, source)}`}
                </p>
                {agent.active_model?.trim() && !runSnapshots.some(snapshot => snapshot.model === agent.active_model?.trim()) && (
                  <p className="text-[11px] text-info [overflow-wrap:anywhere]">
                    {t("models.currentRun")}: {agent.active_model.trim()}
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

      <Dialog open={roleFormOpen} onOpenChange={setRoleFormOpen}>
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
            <Button variant="primary" onClick={handleSaveRole} disabled={pending !== null}>
              {pending === "save-role"
                ? t("common.working")
                : editingRole
                  ? t("roles.save")
                  : t("roles.create")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={agentFormOpen} onOpenChange={setAgentFormOpen}>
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
            <Button variant="primary" onClick={handleSaveAgent} disabled={pending !== null}>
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
        open={deleteAgentTarget !== null}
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
