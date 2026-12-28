import * as React from "react";
import { Archive, RotateCcw, Trash2 } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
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
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Textarea,
} from "@atrium/ui";
import { forgetProject, queryKeys } from "../../lib/events/reconcile";
import { projectSnapshotPending } from "../../lib/events/projects";
import { ArchiveWarning } from "./ArchiveWarning";
import { useHubProjects } from "./useHubProjects";
import type { HubMessageKey } from "./catalog";
import { checkPermanentDeletion, checkProjectDeletion } from "./deletion";
import { isActionDenied, isUnavailableError, localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import { derivePermissions } from "./permissions";
import { PermanentDeleteDialog } from "./PermanentDeleteDialog";
import { QuotaTab } from "./settings/QuotaTab";
import { BudgetBoostsTab } from "./settings/BudgetBoostsTab";
import { MembersTab } from "./settings/MembersTab";
import { RolesAgentsTab } from "./settings/RolesAgentsTab";
import { TeamsTab } from "./settings/TeamsTab";
import { WorkingHoursTab } from "./settings/WorkingHoursTab";
import { HubApiError, type HubApi, type ProjectView, type SessionView } from "./types";

export type ProjectSettingsTab =
  | "general"
  | "teams"
  | "roles-agents"
  | "quota"
  | "budgets"
  | "schedule"
  | "members";

export interface ProjectSettingsDialogProps {
  api: HubApi;
  project: ProjectView | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDeleted?: (projectId: string) => void;
  session: SessionView | null;
  /** Tab selected when the dialog opens (roster admin links). */
  initialTab?: ProjectSettingsTab;
  initialRoleKey?: string;
}

interface SettingsNotice {
  key: HubMessageKey;
  tone: "success" | "warning";
}

export function ProjectSettingsDialog(props: ProjectSettingsDialogProps) {
  const { open, project, session } = props;
  if (!open || !project || !session?.account) return null;
  // Never reuse a draft or typed confirmation across openings or identities.
  return <ProjectSettingsForm key={`${session.account.id}:${session.principal.kind}:${project.id}`}
    {...props} project={project} session={session} />;
}

function canManageProject(session: SessionView, project: ProjectView) {
  return derivePermissions(session, project).canManageProject;
}

function ProjectSettingsForm({
  api,
  project,
  session,
  onOpenChange,
  onDeleted,
  initialTab = "general",
  initialRoleKey,
}: ProjectSettingsDialogProps & { project: ProjectView; session: SessionView }) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  // Advance the form's base revision only in response to its own writes.
  const [current, setCurrent] = React.useState(project);
  const [tab, setTab] = React.useState<ProjectSettingsTab>(initialTab);
  const [name, setName] = React.useState(project.name);
  const [description, setDescription] = React.useState(project.description ?? "");
  const [repositoryUrl, setRepositoryUrl] = React.useState(project.repository_url ?? "");
  const [defaultBranch, setDefaultBranch] = React.useState(project.default_branch || "dev");
  const [verifyCommand, setVerifyCommand] = React.useState(project.verify_command ?? "");
  const [reviewPolicy, setReviewPolicy] = React.useState(project.review_policy);
  const [outputLanguage, setOutputLanguage] = React.useState<"en" | "cs">(
    project.settings?.output_language === "cs" ? "cs" : "en",
  );
  const [pending, setPending] = React.useState<string | null>(null);
  const [error, setError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<SettingsNotice | null>(null);
  const [archiveOpen, setArchiveOpen] = React.useState(false);
  const [deleteOpen, setDeleteOpen] = React.useState(false);
  const [permanentDeleteOpen, setPermanentDeleteOpen] = React.useState(false);
  const [permanentDeleteError, setPermanentDeleteError] = React.useState<unknown>(null);
  const [replacement, setReplacement] = React.useState<ProjectView>();
  const replacements = useHubProjects(api, permanentDeleteOpen);
  const archived = current.status === "archived";
  const otherProjects = replacements.data?.filter(item => item.id !== current.id) ?? [];
  const activeOthers = otherProjects.filter(item => item.status === "active");
  const replacementOptions = archived || activeOthers.length > 0
    ? [] : otherProjects.filter(item => !projectSnapshotPending(item) && canManageProject(session, item));
  const replacementChanged = !!replacement && (replacements.isError || replacements.archiveError ||
    !replacementOptions.some(item => item.id === replacement.id && item.revision === replacement.revision));
  const failure = permanentDeleteError ?? error;
  const denied = !canManageProject(session, project) || isActionDenied(failure);
  const unverified = failure instanceof HubApiError && failure.code === "invalid_server_response";
  const changed = projectSnapshotPending(project) || project.revision > current.revision ||
    (project.revision === current.revision && (project.status !== current.status || project.name !== current.name)) ||
    (failure instanceof HubApiError && failure.code === "revision_conflict");
  const warning = denied ? t("common.error.forbidden") : changed ? t("hub.projects.changed") :
    unverified ? localizedError(i18n, failure) : null;
  const canWrite = !warning && pending === null;
  const canManage = !archived && canWrite;
  const mounted = React.useRef(false);
  React.useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  const applyForm = React.useCallback((source: ProjectView) => {
    setName(source.name);
    setDescription(source.description ?? "");
    setRepositoryUrl(source.repository_url ?? "");
    setDefaultBranch(source.default_branch || "dev");
    setVerifyCommand(source.verify_command ?? "");
    setReviewPolicy(
      source.review_policy === "full_autonomy" ? "full_autonomy" : "human_approval",
    );
    setOutputLanguage(source.settings?.output_language === "cs" ? "cs" : "en");
  }, []);

  React.useEffect(() => {
    if (failure instanceof HubApiError && failure.code === "revision_conflict") {
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
    }
  }, [failure, queryClient]);

  const updateProjectsCache = (updated: ProjectView) => {
    const updateList = (key: readonly string[], include: boolean) => {
      queryClient.setQueryData<ProjectView[]>(key, (previous) => {
        if (!previous) return include ? [updated] : previous;
        if (!include) return previous.filter(item => item.id !== updated.id);
        if (!previous.some(item => item.id === updated.id)) return [...previous, updated];
        return previous.map(item => item.id === updated.id ? updated : item);
      });
    };
    updateList(queryKeys.projects, !api.listArchivedProjects || updated.status !== "archived");
    if (api.listArchivedProjects) {
      updateList(queryKeys.archivedProjects, updated.status === "archived");
    }
    void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
  };

  const invalidateProjectData = (projectId: string) => {
    void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
  };

  const changeProject = async (
    action: "save" | "archive" | "restore",
    write: () => Promise<ProjectView>,
    success: HubMessageKey,
  ) => {
    if (!canWrite || (action === "restore") !== archived) return;
    setPending(action);
    setError(null);
    setNotice(null);
    try {
      const next = await write();
      if (!mounted.current) return;
      const newer = [queryKeys.projects, queryKeys.archivedProjects].some(key =>
        queryClient.getQueryData<ProjectView[]>(key)?.some(item =>
          item.id === current.id && item.revision > next.revision),
      );
      if (next.id !== current.id || next.revision < current.revision || newer) {
        setError(new HubApiError(409, { code: "revision_conflict", message: "Project has changed." }));
        return;
      }
      setCurrent(next);
      if (action === "save") applyForm(next);
      setNotice({ key: success, tone: "success" });
      updateProjectsCache(next);
      invalidateProjectData(current.id);
    } catch (caught) {
      if (!mounted.current) return;
      if (isUnavailableError(caught)) {
        setNotice({ key: "hub.projects.actionUnavailable", tone: "warning" });
      } else {
        setError(caught);
      }
    } finally {
      setArchiveOpen(false);
      setPending(null);
    }
  };

  const handleSave = () => {
    if (!canManage || !name.trim() || !defaultBranch.trim()) return;
    void changeProject("save", () => api.updateProject(current.id, {
        name: name.trim(),
        description: description.trim() ? description.trim() : null,
        repository_url: repositoryUrl.trim() ? repositoryUrl.trim() : null,
        default_branch: defaultBranch.trim(),
        verify_command: verifyCommand.trim() ? verifyCommand.trim() : null,
        review_policy: reviewPolicy,
        settings: { ...current.settings, output_language: outputLanguage },
        expected_revision: current.revision,
      }), "hub.projects.saved");
  };

  const handleArchive = () => {
    void changeProject("archive", () => api.archiveProject(current.id, current.revision), "hub.projects.archivedDone");
  };

  const handleRestore = () => {
    void changeProject("restore", () => api.restoreProject(current.id, current.revision), "hub.projects.restored");
  };

  const remove = async (confirmation?: string) => {
    const permanent = confirmation !== undefined;
    if (!canWrite || (permanent && (replacementChanged || confirmation.trim() !== current.name))) return;
    setPending(permanent ? "permanent-delete" : "delete");
    setError(null);
    setPermanentDeleteError(null);
    setNotice(null);
    try {
      if (permanent) {
        const receipt = await api.permanentlyDeleteProject(current.id, {
          confirmation,
          expected_revision: current.revision,
          ...(replacement ? {
            replacement_project_id: replacement.id,
            expected_replacement_revision: replacement.revision,
          } : {}),
        });
        checkPermanentDeletion(receipt, { project: current.id, replacement: replacement?.id });
      } else {
        checkProjectDeletion(await api.deleteProject(current.id, current.revision), current.id);
      }
      if (!mounted.current) return;
      forgetProject(queryClient, current.id);
      onOpenChange(false);
      onDeleted?.(current.id);
    } catch (caught) {
      if (!mounted.current) return;
      if (permanent) {
        setPermanentDeleteError(caught);
      } else if (isUnavailableError(caught) && !isActionDenied(caught)) {
        setNotice({ key: "hub.projects.actionUnavailable", tone: "warning" });
      } else {
        setError(caught);
      }
    } finally {
      setDeleteOpen(false);
      setPending(null);
    }
  };

  const openPermanentDelete = () => {
    if (!canWrite) return;
    setPermanentDeleteError(null);
    setReplacement(undefined);
    setPermanentDeleteOpen(true);
  };

  return (
    <>
      <Dialog open onOpenChange={next => { if (!pending) onOpenChange(next); }}>
        <DialogContent className="max-h-[85vh] max-w-3xl overflow-y-auto">
          <DialogHeader className="min-w-0 wrap-anywhere">
            <DialogTitle>{t("hub.projects.settingsTitle")}</DialogTitle>
            <DialogDescription>{current.slug}</DialogDescription>
          </DialogHeader>
          {warning ? <p role="alert" className="text-sm text-warning">{warning}</p> : null}
          {archived ? (
            <div>
              <Badge variant="warning" data-project-settings-archived="true">
                {t("hub.projects.archived")}
              </Badge>
            </div>
          ) : null}
          <Tabs
            value={tab}
            onValueChange={(value) => setTab(value as ProjectSettingsTab)}
            className="grid min-w-0 grid-cols-1 gap-3"
          >
            <TabsList
              aria-label={t("settings.tabs.aria")}
              className="h-auto min-w-0 flex-wrap justify-start gap-1"
            >
              <TabsTrigger className="text-sm" value="general">{t("settings.tab.general")}</TabsTrigger>
              <TabsTrigger className="text-sm" value="teams">{t("settings.tab.teams")}</TabsTrigger>
              <TabsTrigger className="text-sm" value="roles-agents">{t("settings.tab.rolesAgents")}</TabsTrigger>
              <TabsTrigger className="text-sm" value="budgets">{t("settings.tab.budgets")}</TabsTrigger>
              <TabsTrigger className="text-sm" value="quota">{t("settings.tab.quota")}</TabsTrigger>
              <TabsTrigger className="text-sm" value="schedule">{t("settings.tab.schedule")}</TabsTrigger>
              <TabsTrigger className="text-sm" value="members">{t("settings.tab.members")}</TabsTrigger>
            </TabsList>
            <TabsContent value="general" className="grid gap-2 outline-none">
              <fieldset disabled={!canManage} className="grid min-w-0 gap-2">
                <label className="grid gap-1 text-sm text-secondary" htmlFor="hub-project-settings-name">
                  {t("hub.projects.name")}
                  <Input
                    id="hub-project-settings-name"
                    value={name}
                    onChange={(event) => setName(event.target.value)}
                    required
                  />
                </label>
                <label
                  className="grid gap-1 text-sm text-secondary"
                  htmlFor="hub-project-settings-description"
                >
                  {t("hub.projects.description")}
                  <Textarea
                    id="hub-project-settings-description"
                    value={description}
                    onChange={(event) => setDescription(event.target.value)}
                  />
                </label>
                <label
                  className="grid gap-1 text-sm text-secondary"
                  htmlFor="hub-project-settings-repository-url"
                >
                  {t("hub.projects.repositoryUrl")}
                  <Input
                    id="hub-project-settings-repository-url"
                    value={repositoryUrl}
                    onChange={(event) => setRepositoryUrl(event.target.value)}
                  />
                </label>
                <div className="grid gap-2 sm:grid-cols-2">
                  <label
                    className="grid gap-1 text-sm text-secondary"
                    htmlFor="hub-project-settings-default-branch"
                  >
                    {t("hub.projects.defaultBranch")}
                    <Input
                      id="hub-project-settings-default-branch"
                      value={defaultBranch}
                      onChange={(event) => setDefaultBranch(event.target.value)}
                    />
                  </label>
                  <label
                    className="grid gap-1 text-sm text-secondary"
                    htmlFor="hub-project-settings-review-policy"
                  >
                    {t("hub.projects.reviewPolicy")}
                    <Select
                      id="hub-project-settings-review-policy"
                      value={reviewPolicy}
                      onChange={(event) =>
                        setReviewPolicy(
                          event.target.value === "full_autonomy"
                            ? "full_autonomy"
                            : "human_approval",
                        )
                      }
                    >
                      <option value="human_approval">
                        {t("hub.projects.reviewPolicy.human_approval")}
                      </option>
                      <option value="full_autonomy">
                        {t("hub.projects.reviewPolicy.full_autonomy")}
                      </option>
                    </Select>
                  </label>
                </div>
                <label
                  className="grid gap-1 text-sm text-secondary"
                  htmlFor="hub-project-settings-verify-command"
                >
                  {t("hub.projects.verifyCommand")}
                  <Input
                    id="hub-project-settings-verify-command"
                    value={verifyCommand}
                    onChange={(event) => setVerifyCommand(event.target.value)}
                  />
                </label>
                <label
                  className="grid gap-1 text-sm text-secondary"
                  htmlFor="hub-project-settings-output-language"
                >
                  {t("hub.projects.outputLanguage")}
                  <Select
                    id="hub-project-settings-output-language"
                    value={outputLanguage}
                    onChange={(event) =>
                      setOutputLanguage(event.target.value === "cs" ? "cs" : "en")
                    }
                  >
                    <option value="en">{t("hub.projects.outputLanguage.en")}</option>
                    <option value="cs">{t("hub.projects.outputLanguage.cs")}</option>
                  </Select>
                </label>
                {notice && !warning ? (
                  <p
                    role="status"
                    data-project-settings-notice={notice.key}
                    className={
                      notice.tone === "warning"
                        ? "rounded-sm border border-warning-border bg-warning-bg px-2 py-1 text-sm text-warning"
                        : "rounded-sm border border-success-border bg-success-bg px-2 py-1 text-sm text-success"
                    }
                  >
                    {t(notice.key)}
                  </p>
                ) : null}
                {error && !warning ? (
                  <p role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-sm text-danger">
                    {localizedError(i18n, error)}
                  </p>
                ) : null}
              </fieldset>
              <div className="flex flex-wrap items-center gap-2 border-t border-subtle pt-2">
                {!archived ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => setArchiveOpen(true)}
                    disabled={!canManage}
                    className="motion-reduce:transition-none"
                  >
                    <Archive className="size-3.5" aria-hidden="true" />
                    {t("hub.projects.archive")}
                  </Button>
                ) : (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={handleRestore}
                    disabled={!canWrite}
                    className="motion-reduce:transition-none"
                  >
                    <RotateCcw className="size-3.5" aria-hidden="true" />
                    {pending === "restore" ? t("common.working") : t("hub.projects.restore")}
                  </Button>
                )}
                <Button
                  variant="danger"
                  size="sm"
                  onClick={() => setDeleteOpen(true)}
                  disabled={!canWrite}
                  className="motion-reduce:transition-none"
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                  {t("hub.projects.delete")}
                </Button>
                <Button
                  variant="danger"
                  size="sm"
                  onClick={openPermanentDelete}
                  disabled={!canWrite}
                  className="motion-reduce:transition-none"
                  data-testid="project-permanent-delete"
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                  {t("hub.projects.permanentDelete")}
                </Button>
              </div>
              <DialogFooter>
                <Button
                  variant="secondary"
                  onClick={() => onOpenChange(false)}
                  disabled={pending !== null}
                >
                  {t("common.close")}
                </Button>
                <Button
                  variant="primary"
                  onClick={handleSave}
                  disabled={!canManage || !name.trim() || !defaultBranch.trim()}
                >
                  {pending === "save" ? t("common.working") : t("hub.projects.save")}
                </Button>
              </DialogFooter>
            </TabsContent>
            <TabsContent value="teams" className="outline-none">
              <TeamsTab api={api} projectId={current.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="roles-agents" className="outline-none">
              <RolesAgentsTab api={api} projectId={current.id}
                canManage={canManage} initialRoleKey={initialRoleKey} />
            </TabsContent>
            <TabsContent value="quota" className="outline-none">
              <QuotaTab api={api} projectId={current.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="budgets" className="outline-none">
              <BudgetBoostsTab api={api} projectId={current.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="schedule" className="outline-none">
              <WorkingHoursTab api={api} projectId={current.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="members" className="outline-none">
              <MembersTab api={api} projectId={current.id} canManage={canManage} />
            </TabsContent>
          </Tabs>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={archiveOpen}
        onOpenChange={setArchiveOpen}
        title={t("hub.projects.archiveTitle")}
        description={warning ?? t("hub.projects.archiveDesc")}
        confirmDisabled={!canManage}
        consequences={[
          t("hub.projects.archiveConsequence1"),
          t("hub.projects.archiveConsequence2"),
          t("hub.projects.archiveConsequence3"),
        ]}
        confirmLabel={pending === "archive" ? t("common.working") : t("hub.projects.archive")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pending === "archive"}
        onConfirm={handleArchive}
      />

      <ConfirmDialog
        open={deleteOpen}
        onOpenChange={setDeleteOpen}
        title={t("hub.projects.deleteTitle")}
        description={warning ?? t("hub.projects.deleteDesc")}
        confirmDisabled={!canWrite}
        consequences={[
          t("hub.projects.deleteConsequence1"),
          t("hub.projects.deleteConsequence2"),
          t("hub.projects.deleteConsequence3"),
        ]}
        confirmLabel={pending === "delete" ? t("common.working") : t("hub.projects.delete")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pending === "delete"}
        onConfirm={() => void remove()}
      />

      <PermanentDeleteDialog
        open={permanentDeleteOpen}
        onOpenChange={(next) => {
          setPermanentDeleteOpen(next);
            if (!next) {
              if (warning) setError(permanentDeleteError);
              setPermanentDeleteError(null);
            }
        }}
        title={t("hub.projects.permanentDeleteTitle")}
        description={t("hub.projects.permanentDeleteDesc")}
        consequences={[
          t("hub.projects.permanentDeleteConsequence1"),
          t("hub.projects.permanentDeleteConsequence2"),
          t("hub.projects.permanentDeleteConsequence3"),
        ]}
        nameLabel={t("permanentDelete.nameLabel")}
        nameHint={t("permanentDelete.hint")}
        mismatchLabel={t("permanentDelete.mismatch")}
        expectedName={current.name}
        confirmDisabled={!canWrite || replacementChanged}
        confirmLabel={t("hub.projects.permanentDelete")}
        workingLabel={t("common.working")}
        cancelLabel={t("common.cancel")}
        loading={pending === "permanent-delete"}
        error={
          warning || replacementChanged || permanentDeleteError ? (
            <p
              role="alert"
              data-testid="permanent-delete-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-sm text-danger"
            >
              {warning ?? (replacementChanged ? t("hub.projects.replacementChanged") : localizedError(i18n, permanentDeleteError))}
            </p>
          ) : null
        }
        extra={
          <>
            <ArchiveWarning query={replacements} />
            {replacements.archiveError && activeOthers.length > 0 ? (
              <div className="text-xs text-secondary">
                {t("hub.projects.otherActive")}
                <ul aria-label={t("hub.projects.otherActive")} className="max-h-20 list-disc overflow-auto pl-4">
                  {activeOthers.map(item => <li key={item.id}>{item.name}</li>)}
                </ul>
              </div>
            ) : null}
            {replacements.error ? (
              <div role="alert" className="text-sm text-danger">
                {localizedError(i18n, replacements.error)}
                <Button size="sm" onClick={() => void replacements.refetch()}>{t("common.retry")}</Button>
              </div>
            ) : null}
            {replacementOptions.length > 0 || replacement ? (
              <label
                className="grid gap-1 text-sm text-secondary"
                htmlFor="hub-project-permanent-replacement"
              >
                {t("hub.projects.permanentDeleteReplacement")}
                <Select
                  id="hub-project-permanent-replacement"
                  value={replacementChanged ? "unavailable" : replacement?.id ?? ""}
                  onChange={(event) => setReplacement(replacementOptions.find(item => item.id === event.target.value))}
                  disabled={pending === "permanent-delete"}
                >
                  {replacementChanged ? <option value="unavailable" disabled>{replacement?.name}</option> : null}
                  <option value="">{t("hub.projects.permanentDeleteNoReplacement")}</option>
                  {replacementOptions.map((option) => (
                    <option key={option.id} value={option.id}>
                      {option.name}
                      {option.status === "archived" ? ` (${t("hub.projects.archived")})` : ""}
                    </option>
                  ))}
                </Select>
              </label>
            ) : null}
          </>
        }
        onConfirm={confirmation => void remove(confirmation)}
      />
    </>
  );
}
