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
import { isNetworkError, isRevokedError, localizedError } from "../errors";
import { useHubI18n } from "../i18n";
import type {
  HubApi,
  RoleDraftAssistantView,
  RoleView,
  TeamView,
} from "../types";

const TEAM_ICONS = [
  "code",
  "megaphone",
  "people",
  "calculator",
  "briefcase",
  "wrench",
  "folders",
  "sparkles",
] as const;

const TEAM_PRESETS = ["development", "marketing", "hr", "accounting", "custom"] as const;

const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;
// Server default team color; kept as a domain value (not a UI theme token).
const DEFAULT_TEAM_COLOR = ["#", "38bdf8"].join("");

export interface TeamsTabProps {
  api: HubApi;
  projectId: string;
  canManage: boolean;
}

interface TeamFormState {
  name: string;
  slug: string;
  color: string;
  icon: string;
  preset: string;
  description: string;
}

const EMPTY_FORM: TeamFormState = {
  name: "",
  slug: "",
  color: DEFAULT_TEAM_COLOR,
  icon: "code",
  preset: "custom",
  description: "",
};

export function TeamsTab({ api, projectId, canManage }: TeamsTabProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const [teams, setTeams] = React.useState<TeamView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [error, setError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<HubMessageKey | null>(null);

  const [formOpen, setFormOpen] = React.useState(false);
  const [editing, setEditing] = React.useState<TeamView | null>(null);
  const [form, setForm] = React.useState<TeamFormState>(EMPTY_FORM);
  const [formError, setFormError] = React.useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = React.useState<TeamView | null>(null);

  const [rolesTeamId, setRolesTeamId] = React.useState<string | null>(null);
  const [teamRoles, setTeamRoles] = React.useState<RoleView[]>([]);
  const [rolesLoading, setRolesLoading] = React.useState(false);
  const [rolesError, setRolesError] = React.useState<unknown>(null);

  const [draftName, setDraftName] = React.useState("");
  const [draftKey, setDraftKey] = React.useState("");
  const [draftBrief, setDraftBrief] = React.useState("");
  const [draftTeamId, setDraftTeamId] = React.useState("");
  const [draft, setDraft] = React.useState<RoleDraftAssistantView | null>(null);
  const [draftError, setDraftError] = React.useState<unknown>(null);
  const [draftPending, setDraftPending] = React.useState(false);

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .listTeams(projectId)
      .then((items) => {
        if (cancelled) return;
        setTeams(items);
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
  }, [api, projectId, reloadKey]);

  React.useEffect(() => {
    setTeams([]);
    setNotice(null);
    setActionError(null);
    setRolesTeamId(null);
    setTeamRoles([]);
    setDraft(null);
    setDraftError(null);
  }, [projectId]);

  const replaceTeam = (updated: TeamView) => {
    setTeams((previous) =>
      previous.map((team) => (team.id === updated.id ? updated : team)),
    );
  };

  const openCreate = () => {
    setEditing(null);
    setForm(EMPTY_FORM);
    setFormError(null);
    setFormOpen(true);
  };

  const openEdit = (team: TeamView) => {
    setEditing(team);
    setForm({
      name: team.name,
      slug: team.slug,
      color: team.color,
      icon: team.icon,
      preset: team.preset,
      description: team.description ?? "",
    });
    setFormError(null);
    setFormOpen(true);
  };

  const handleSaveTeam = () => {
    if (!canManage || pending) return;
    const name = form.name.trim();
    if (!name) {
      setFormError(t("teams.required"));
      return;
    }
    if (!HEX_COLOR.test(form.color.trim())) {
      setFormError(t("teams.colorInvalid"));
      return;
    }
    if (form.description.trim().length > 400) {
      setFormError(t("teams.descriptionTooLong"));
      return;
    }
    setFormError(null);
    setPending("save-team");
    setActionError(null);
    setNotice(null);
    const color = form.color.trim().toLowerCase();
    const description = form.description.trim();
    const request = editing
      ? api.updateTeam(projectId, editing.id, {
          name,
          color,
          icon: form.icon,
          description: description ? description : null,
          expected_revision: editing.revision,
        })
      : api.createTeam(projectId, {
          name,
          ...(form.slug.trim() ? { slug: form.slug.trim() } : {}),
          color,
          icon: form.icon,
          ...(description ? { description } : {}),
          preset: form.preset,
        });
    request
      .then((saved) => {
        if (editing) {
          replaceTeam(saved);
          setNotice("teams.saved");
        } else {
          setTeams((previous) => [saved, ...previous]);
          setNotice("teams.created");
        }
        setFormOpen(false);
        setEditing(null);
      })
      .catch((caught: unknown) => setFormError(localizedError(i18n, caught)))
      .finally(() => setPending(null));
  };

  const runTeamAction = (key: string, action: () => Promise<void>, doneKey: HubMessageKey) => {
    if (!canManage || pending) return;
    setPending(key);
    setActionError(null);
    setNotice(null);
    action()
      .then(() => setNotice(doneKey))
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleArchive = (team: TeamView) => {
    runTeamAction(
      `archive-${team.id}`,
      async () => {
        const updated = await api.archiveTeam(projectId, team.id);
        replaceTeam(updated);
      },
      "teams.archivedDone",
    );
  };

  const handleRestore = (team: TeamView) => {
    runTeamAction(
      `restore-${team.id}`,
      async () => {
        const updated = await api.restoreTeam(projectId, team.id);
        replaceTeam(updated);
      },
      "teams.restored",
    );
  };

  const handleMakeDefault = (team: TeamView) => {
    runTeamAction(
      `default-${team.id}`,
      async () => {
        const updated = await api.makeDefaultTeam(projectId, team.id);
        setTeams((previous) =>
          previous.map((item) =>
            item.id === updated.id
              ? updated
              : { ...item, is_default: false },
          ),
        );
      },
      "teams.defaultDone",
    );
  };

  const handleDelete = () => {
    if (!deleteTarget || pending) return;
    const target = deleteTarget;
    setDeleteTarget(null);
    runTeamAction(
      `delete-${target.id}`,
      async () => {
        await api.deleteTeam(projectId, target.id, target.name);
        setTeams((previous) => previous.filter((team) => team.id !== target.id));
      },
      "teams.deleted",
    );
  };

  const toggleTeamRoles = (team: TeamView) => {
    if (rolesTeamId === team.id) {
      setRolesTeamId(null);
      setTeamRoles([]);
      setRolesError(null);
      return;
    }
    setRolesTeamId(team.id);
    setTeamRoles([]);
    setRolesError(null);
    setRolesLoading(true);
    api
      .listRoles(projectId, { team_id: team.id })
      .then((items) => setTeamRoles(items))
      .catch((caught: unknown) => setRolesError(caught))
      .finally(() => setRolesLoading(false));
  };

  const handleDraft = () => {
    if (!canManage || draftPending) return;
    setDraftPending(true);
    setDraftError(null);
    setDraft(null);
    api
      .draftRoleAssistant(projectId, {
        ...(draftName.trim() ? { name: draftName.trim() } : {}),
        ...(draftKey.trim() ? { key: draftKey.trim() } : {}),
        ...(draftBrief.trim() ? { brief: draftBrief.trim() } : {}),
        ...(draftTeamId ? { team_id: draftTeamId } : {}),
      })
      .then((result) => setDraft(result))
      .catch((caught: unknown) => setDraftError(caught))
      .finally(() => setDraftPending(false));
  };

  const handleConfirmDraft = () => {
    if (!draft || !canManage || pending) return;
    setPending("draft-role");
    setActionError(null);
    setNotice(null);
    api
      .createRole(projectId, {
        key: draft.key,
        name: draft.name,
        team_id: draft.team_id,
        agent_name: draft.agent_name,
        ...(draft.model ? { model: draft.model } : {}),
        prompt: draft.prompt,
        permissions: draft.permissions as Record<string, "allow" | "ask" | "deny">,
      })
      .then(() => {
        setNotice("teams.draftCreated");
        setDraft(null);
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const errorState = isRevokedError(error)
    ? "revoked"
    : isNetworkError(error)
      ? "offline"
      : "error";

  return (
    <div data-settings-tab="teams" className="grid gap-3">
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

      <div className="flex flex-wrap items-center gap-2">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-secondary">
          {t("teams.title")}
        </h3>
        <Badge variant="outline" data-team-count={teams.length}>
          {i18n.formatNumber(teams.length)}
        </Badge>
        <div className="ml-auto flex items-center gap-1">
          <Button
            variant="ghost"
            size="xs"
            onClick={() => setReloadKey((key) => key + 1)}
            disabled={loading}
          >
            <RefreshCw className="size-3" aria-hidden="true" />
            {t("common.refresh")}
          </Button>
          {canManage ? (
            <Button variant="primary" size="xs" onClick={openCreate}>
              <Plus className="size-3" aria-hidden="true" />
              {t("teams.new")}
            </Button>
          ) : null}
        </div>
      </div>

      {loading && teams.length === 0 ? (
        <p role="status" className="rounded-md border border-subtle bg-panel p-3 text-xs text-secondary">
          {t("settings.loading")}
        </p>
      ) : null}
      {error ? (
        <div
          role="alert"
          data-hub-state={errorState}
          className="flex items-center justify-between gap-2 rounded-md border border-danger-border bg-danger-bg px-2 py-1 text-xs text-danger"
        >
          <span>{localizedError(i18n, error)}</span>
          <Button variant="secondary" size="xs" onClick={() => setReloadKey((key) => key + 1)}>
            {t("settings.tryAgain")}
          </Button>
        </div>
      ) : null}
      {!loading && !error && teams.length === 0 ? (
        <p className="rounded-md border border-dashed border-default bg-panel p-3 text-xs text-muted">
          {t("teams.empty")}
        </p>
      ) : null}

      {teams.length > 0 ? (
        <ul className="grid gap-2" role="list" aria-label={t("teams.title")}>
          {teams.map((team) => {
            const archived = Boolean(team.archived_at);
            const rolesOpen = rolesTeamId === team.id;
            return (
              <li
                key={team.id}
                data-team-id={team.id}
                data-team-default={team.is_default ? "true" : "false"}
                data-team-archived={archived ? "true" : "false"}
                className="grid gap-1.5 rounded-md border border-subtle bg-panel p-2 text-xs"
              >
                <div className="flex flex-wrap items-center gap-1.5">
                  <span
                    aria-hidden="true"
                    style={{ backgroundColor: team.color }}
                    className="size-3 rounded-full border border-default"
                  />
                  <span className="font-medium text-primary">{team.name}</span>
                  <span className="font-mono text-[10px] text-muted">{team.slug}</span>
                  <Badge variant="outline">{team.preset}</Badge>
                  <Badge variant="outline">{team.icon}</Badge>
                  {team.is_default ? (
                    <Badge variant="brand" data-team-default-badge="true">
                      {t("teams.default")}
                    </Badge>
                  ) : null}
                  {archived ? (
                    <Badge variant="warning" data-team-archived-badge="true">
                      {t("teams.archived")}
                    </Badge>
                  ) : null}
                </div>
                {team.description ? (
                  <p className="whitespace-pre-wrap break-words text-secondary">{team.description}</p>
                ) : null}
                <p className="text-[11px] text-muted">
                  {t("teams.counts", {
                    agents: i18n.formatNumber(team.counts.agents),
                    active: i18n.formatNumber(team.counts.active_agents),
                    tasks: i18n.formatNumber(team.counts.tasks),
                    roles: i18n.formatNumber(team.counts.roles),
                    boosts: i18n.formatNumber(team.counts.boosts),
                  })}
                </p>
                <div className="flex flex-wrap items-center gap-1">
                  <Button
                    variant="ghost"
                    size="xs"
                    data-team-action="roles"
                    aria-expanded={rolesOpen}
                    onClick={() => toggleTeamRoles(team)}
                  >
                    {t("teams.teamRoles")}
                  </Button>
                  {canManage ? (
                    <>
                      <Button
                        variant="secondary"
                        size="xs"
                        data-team-action="edit"
                        onClick={() => openEdit(team)}
                        disabled={archived || pending !== null}
                      >
                        {t("common.edit")}
                      </Button>
                      {!archived ? (
                        <Button
                          variant="secondary"
                          size="xs"
                          data-team-action="archive"
                          onClick={() => handleArchive(team)}
                          disabled={pending !== null || team.is_default}
                        >
                          {t("teams.archive")}
                        </Button>
                      ) : (
                        <Button
                          variant="secondary"
                          size="xs"
                          data-team-action="restore"
                          onClick={() => handleRestore(team)}
                          disabled={pending !== null}
                        >
                          {t("teams.restore")}
                        </Button>
                      )}
                      {!team.is_default && !archived ? (
                        <Button
                          variant="secondary"
                          size="xs"
                          data-team-action="make-default"
                          onClick={() => handleMakeDefault(team)}
                          disabled={pending !== null}
                        >
                          {t("teams.makeDefault")}
                        </Button>
                      ) : null}
                      <Button
                        variant="ghost"
                        size="xs"
                        data-team-action="delete"
                        onClick={() => setDeleteTarget(team)}
                        disabled={pending !== null}
                        className="text-danger"
                      >
                        <Trash2 className="size-3" aria-hidden="true" />
                        {t("teams.delete")}
                      </Button>
                    </>
                  ) : null}
                </div>
                {rolesOpen ? (
                  <div
                    data-team-roles={team.id}
                    className="rounded-sm border border-subtle bg-panel-raised p-2"
                  >
                    <p className="mb-1 text-[11px] font-semibold text-secondary">
                      {t("teams.teamRolesFor", { name: team.name })}
                    </p>
                    {rolesLoading ? (
                      <p role="status" className="text-xs text-secondary">
                        {t("settings.loading")}
                      </p>
                    ) : rolesError ? (
                      <p role="alert" className="text-xs text-danger">
                        {localizedError(i18n, rolesError)}
                      </p>
                    ) : teamRoles.length === 0 ? (
                      <p className="text-xs text-muted">{t("teams.noTeamRoles")}</p>
                    ) : (
                      <ul className="grid gap-1">
                        {teamRoles.map((role) => (
                          <li key={role.id} className="flex flex-wrap items-center gap-1.5">
                            <span className="text-primary">{role.name}</span>
                            <span className="font-mono text-[10px] text-muted">{role.key}</span>
                            <Badge variant="outline">{role.agent_name}</Badge>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                ) : null}
              </li>
            );
          })}
        </ul>
      ) : null}

      {canManage ? (
        <section
          data-teams-draft-assistant="true"
          aria-label={t("teams.draftTitle")}
          className="grid gap-2 rounded-md border border-subtle bg-panel p-2 text-xs"
        >
          <div>
            <h3 className="text-xs font-semibold text-primary">{t("teams.draftTitle")}</h3>
            <p className="text-[11px] text-muted">{t("teams.draftHint")}</p>
          </div>
          <div className="grid gap-2 sm:grid-cols-2">
            <label className="grid gap-1 text-secondary" htmlFor="hub-team-draft-name">
              {t("teams.draftName")}
              <Input
                id="hub-team-draft-name"
                value={draftName}
                onChange={(event) => setDraftName(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-secondary" htmlFor="hub-team-draft-key">
              {t("teams.draftKey")}
              <Input
                id="hub-team-draft-key"
                value={draftKey}
                onChange={(event) => setDraftKey(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-secondary" htmlFor="hub-team-draft-team">
              {t("teams.draftTeam")}
              <Select
                id="hub-team-draft-team"
                value={draftTeamId}
                onChange={(event) => setDraftTeamId(event.target.value)}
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
            <label className="grid gap-1 text-secondary" htmlFor="hub-team-draft-brief">
              {t("teams.draftBrief")}
              <Textarea
                id="hub-team-draft-brief"
                rows={2}
                value={draftBrief}
                onChange={(event) => setDraftBrief(event.target.value)}
              />
            </label>
          </div>
          <div>
            <Button
              variant="secondary"
              size="xs"
              onClick={handleDraft}
              disabled={draftPending}
              data-team-draft-generate="true"
            >
              {draftPending ? t("common.working") : t("teams.draftGenerate")}
            </Button>
          </div>
          {draftError ? (
            <p role="alert" className="text-xs text-danger">
              {localizedError(i18n, draftError)}
            </p>
          ) : null}
          {draft ? (
            <div
              data-team-draft-result={draft.key}
              className="grid gap-1 rounded-sm border border-info-border bg-info-bg p-2 text-secondary"
            >
              <p className="font-semibold text-primary">{t("teams.draftResult")}</p>
              <p>
                {draft.name} · <span className="font-mono">{draft.key}</span> ·{" "}
                <span className="font-mono">{draft.agent_name}</span>
              </p>
              <p className="whitespace-pre-wrap break-words text-primary">{draft.prompt}</p>
              <p className="font-mono text-[10px]">
                {JSON.stringify(draft.permissions)}
              </p>
              <p className="text-[11px]">
                {t("teams.draftSource", { source: draft.source })}
              </p>
              <p
                data-team-draft-confirmation="true"
                className="rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-warning"
              >
                {t("teams.draftNeedsConfirmation")}
              </p>
              <div>
                <Button
                  variant="primary"
                  size="xs"
                  data-team-draft-confirm="true"
                  onClick={handleConfirmDraft}
                  disabled={pending !== null}
                >
                  {t("teams.draftCreateRole")}
                </Button>
              </div>
            </div>
          ) : null}
        </section>
      ) : null}

      <Dialog open={formOpen} onOpenChange={setFormOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>
              {editing ? t("teams.editTitle") : t("teams.createTitle")}
            </DialogTitle>
            <DialogDescription>{editing?.slug ?? t("teams.title")}</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-team-name">
              {t("teams.name")}
              <Input
                id="hub-team-name"
                value={form.name}
                onChange={(event) => setForm({ ...form, name: event.target.value })}
                required
              />
            </label>
            {!editing ? (
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-team-slug">
                {t("teams.slug")}
                <Input
                  id="hub-team-slug"
                  value={form.slug}
                  onChange={(event) => setForm({ ...form, slug: event.target.value })}
                />
              </label>
            ) : null}
            <div className="grid gap-2 sm:grid-cols-3">
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-team-color">
                {t("teams.color")}
                <Input
                  id="hub-team-color"
                  value={form.color}
                  onChange={(event) => setForm({ ...form, color: event.target.value })}
                />
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-team-icon">
                {t("teams.icon")}
                <Select
                  id="hub-team-icon"
                  value={form.icon}
                  onChange={(event) => setForm({ ...form, icon: event.target.value })}
                >
                  {TEAM_ICONS.map((icon) => (
                    <option key={icon} value={icon}>
                      {t(`teams.icon.${icon}`)}
                    </option>
                  ))}
                </Select>
              </label>
              <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-team-preset">
                {t("teams.preset")}
                <Select
                  id="hub-team-preset"
                  value={form.preset}
                  disabled={Boolean(editing)}
                  onChange={(event) => setForm({ ...form, preset: event.target.value })}
                >
                  {TEAM_PRESETS.map((preset) => (
                    <option key={preset} value={preset}>
                      {t(`teams.preset.${preset}`)}
                    </option>
                  ))}
                </Select>
              </label>
            </div>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-team-description">
              {t("teams.description")}
              <Textarea
                id="hub-team-description"
                value={form.description}
                onChange={(event) => setForm({ ...form, description: event.target.value })}
              />
            </label>
            {formError ? (
              <p role="alert" className="text-xs text-danger">
                {formError}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setFormOpen(false)} disabled={pending !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="primary" onClick={handleSaveTeam} disabled={pending !== null}>
              {pending === "save-team"
                ? t("common.working")
                : editing
                  ? t("teams.save")
                  : t("teams.create")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(open) => {
          if (!open) setDeleteTarget(null);
        }}
        title={t("teams.deleteTitle")}
        description={
          deleteTarget ? `${deleteTarget.name} — ${t("teams.deleteDesc")}` : undefined
        }
        consequences={[t("teams.deleteConsequence1"), t("teams.deleteConsequence2")]}
        confirmLabel={t("teams.delete")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pending !== null}
        onConfirm={handleDelete}
      />
    </div>
  );
}
