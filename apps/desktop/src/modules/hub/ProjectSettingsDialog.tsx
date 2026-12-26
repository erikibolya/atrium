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
import { queryKeys } from "../../lib/events/reconcile";
import { ArchiveWarning } from "./ArchiveWarning";
import { useHubProjects } from "./useHubProjects";
import type { HubMessageKey } from "./catalog";
import { localizedError } from "./errors";
import { useHubI18n } from "./i18n";
import type { HubPermissions } from "./permissions";
import { PermanentDeleteDialog } from "./PermanentDeleteDialog";
import { QuotaTab } from "./settings/QuotaTab";
import { BudgetBoostsTab } from "./settings/BudgetBoostsTab";
import { MembersTab } from "./settings/MembersTab";
import { RolesAgentsTab } from "./settings/RolesAgentsTab";
import { TeamsTab } from "./settings/TeamsTab";
import { WorkingHoursTab } from "./settings/WorkingHoursTab";
import { HubApiError, type HubApi, type ProjectView } from "./types";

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
  permissions?: HubPermissions;
  /** Tab selected when the dialog opens (roster admin links). */
  initialTab?: ProjectSettingsTab;
  initialRoleKey?: string;
}

interface SettingsNotice {
  key: HubMessageKey;
  tone: "success" | "warning";
}

function isUnavailableError(error: unknown): boolean {
  return (
    error instanceof HubApiError &&
    (error.status === 404 || error.status === 405 || error.code === "not_found" || error.code === "method_not_allowed")
  );
}

export function ProjectSettingsDialog({
  api,
  project,
  open,
  onOpenChange,
  onDeleted,
  permissions,
  initialTab = "general",
  initialRoleKey,
}: ProjectSettingsDialogProps) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const queryClient = useQueryClient();
  const [current, setCurrent] = React.useState<ProjectView | null>(project);
  const [tab, setTab] = React.useState<ProjectSettingsTab>(initialTab);
  const [name, setName] = React.useState("");
  const [description, setDescription] = React.useState("");
  const [repositoryUrl, setRepositoryUrl] = React.useState("");
  const [defaultBranch, setDefaultBranch] = React.useState("dev");
  const [verifyCommand, setVerifyCommand] = React.useState("");
  const [reviewPolicy, setReviewPolicy] = React.useState<"human_approval" | "full_autonomy">(
    "human_approval",
  );
  const [outputLanguage, setOutputLanguage] = React.useState<"en" | "cs">("en");
  const [pending, setPending] = React.useState<string | null>(null);
  const [error, setError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<SettingsNotice | null>(null);
  const [archiveOpen, setArchiveOpen] = React.useState(false);
  const [deleteOpen, setDeleteOpen] = React.useState(false);
  const [permanentDeleteOpen, setPermanentDeleteOpen] = React.useState(false);
  const [permanentDeleteError, setPermanentDeleteError] = React.useState<unknown>(null);
  const [replacementId, setReplacementId] = React.useState("");
  const replacements = useHubProjects(api, permanentDeleteOpen);
  const replacementOptions = replacements.data?.filter(item => item.id !== current?.id) ?? [];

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
    if (project) setCurrent(project);
  }, [project]);

  React.useEffect(() => {
    if (open) setTab(initialTab);
  }, [open, initialTab, project?.id]);

  React.useEffect(() => {
    if (!project || !open) return;
    applyForm(project);
    setError(null);
    setNotice(null);
    // Re-seed the form only when the dialog opens or the selected project identity changes;
    // background revision refreshes after a save must not clear the saved notice or draft.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, project?.id]);

  const updateProjectsCache = (updated: ProjectView | null, removedId?: string) => {
    const updateList = (key: readonly string[], include: boolean) => {
      queryClient.setQueryData<ProjectView[]>(key, (previous) => {
        if (!previous) return previous;
        if (removedId) return previous.filter(item => item.id !== removedId);
        if (!updated) return previous;
        if (!include) return previous.filter(item => item.id !== updated.id);
        if (!previous.some(item => item.id === updated.id)) return [...previous, updated];
        return previous.map(item => item.id === updated.id ? { ...item, ...updated } : item);
      });
    };
    updateList(queryKeys.projects, !api.listArchivedProjects || updated?.status !== "archived");
    if (api.listArchivedProjects) {
      updateList([...queryKeys.projects, "archived"], updated?.status === "archived");
    }
    void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
  };

  const invalidateProjectData = (projectId: string) => {
    void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
    void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
  };

  const handleSave = () => {
    if (!current || !name.trim() || !defaultBranch.trim() || pending) return;
    setPending("save");
    setError(null);
    setNotice(null);
    api
      .updateProject(current.id, {
        name: name.trim(),
        description: description.trim() ? description.trim() : null,
        repository_url: repositoryUrl.trim() ? repositoryUrl.trim() : null,
        default_branch: defaultBranch.trim(),
        verify_command: verifyCommand.trim() ? verifyCommand.trim() : null,
        review_policy: reviewPolicy,
        settings: { ...current.settings, output_language: outputLanguage },
        expected_revision: current.revision,
      })
      .then((updated) => {
        const next = { ...current, ...updated };
        setCurrent(next);
        applyForm(next);
        setNotice({ key: "hub.projects.saved", tone: "success" });
        updateProjectsCache(next);
        invalidateProjectData(current.id);
      })
      .catch((caught: unknown) => {
        if (isUnavailableError(caught)) {
          setNotice({ key: "hub.projects.actionUnavailable", tone: "warning" });
        } else {
          setError(caught);
        }
      })
      .finally(() => setPending(null));
  };

  const handleArchive = () => {
    if (!current || pending) return;
    setPending("archive");
    setError(null);
    setNotice(null);
    api
      .archiveProject(current.id, current.revision)
      .then((archived) => {
        const next: ProjectView = {
          ...current,
          ...archived,
          status: "archived",
          archived_at: archived.archived_at ?? new Date().toISOString(),
        };
        setCurrent(next);
        setArchiveOpen(false);
        setNotice({ key: "hub.projects.archivedDone", tone: "success" });
        updateProjectsCache(next);
        invalidateProjectData(current.id);
      })
      .catch((caught: unknown) => {
        setArchiveOpen(false);
        if (isUnavailableError(caught)) {
          setNotice({ key: "hub.projects.actionUnavailable", tone: "warning" });
        } else {
          setError(caught);
        }
      })
      .finally(() => setPending(null));
  };

  const handleRestore = () => {
    if (!current || pending) return;
    setPending("restore");
    setError(null);
    setNotice(null);
    api
      .restoreProject(current.id, current.revision)
      .then((restored) => {
        const next: ProjectView = {
          ...current,
          ...restored,
          status: "active",
          archived_at: undefined,
        };
        setCurrent(next);
        setNotice({ key: "hub.projects.restored", tone: "success" });
        updateProjectsCache(next);
        invalidateProjectData(current.id);
      })
      .catch((caught: unknown) => {
        if (isUnavailableError(caught)) {
          setNotice({ key: "hub.projects.actionUnavailable", tone: "warning" });
        } else {
          setError(caught);
        }
      })
      .finally(() => setPending(null));
  };

  const handleDelete = () => {
    if (!current || pending) return;
    setPending("delete");
    setError(null);
    setNotice(null);
    api
      .deleteProject(current.id)
      .then(() => {
        const deletedId = current.id;
        setDeleteOpen(false);
        updateProjectsCache(null, deletedId);
        queryClient.removeQueries({ queryKey: queryKeys.board(deletedId) });
        queryClient.removeQueries({ queryKey: queryKeys.needsAttention(deletedId) });
        onOpenChange(false);
        onDeleted?.(deletedId);
      })
      .catch((caught: unknown) => {
        setDeleteOpen(false);
        if (isUnavailableError(caught)) {
          setNotice({ key: "hub.projects.actionUnavailable", tone: "warning" });
        } else {
          setError(caught);
        }
      })
      .finally(() => setPending(null));
  };

  const openPermanentDelete = () => {
    if (!current || pending) return;
    setPermanentDeleteError(null);
    setReplacementId("");
    setPermanentDeleteOpen(true);
  };

  const handlePermanentDelete = (confirmation: string) => {
    if (!current || pending) return;
    setPending("permanent-delete");
    setPermanentDeleteError(null);
    setNotice(null);
    const replacement = replacementId.trim();
    api
      .permanentlyDeleteProject(current.id, {
        confirmation,
        ...(replacement ? { replacement_project_id: replacement } : {}),
      })
      .then(() => {
        const deletedId = current.id;
        setPermanentDeleteOpen(false);
        updateProjectsCache(null, deletedId);
        queryClient.removeQueries({ queryKey: queryKeys.board(deletedId) });
        queryClient.removeQueries({ queryKey: queryKeys.needsAttention(deletedId) });
        onOpenChange(false);
        onDeleted?.(deletedId);
      })
      .catch((caught: unknown) => {
        setPermanentDeleteError(caught);
      })
      .finally(() => setPending(null));
  };

  if (!project) return null;
  const activeProject = current ?? project;
  const archived = activeProject.status === "archived";
  const canManage =
    (permissions?.canManageSettings ?? !archived) && activeProject.status === "active";

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent className="max-h-[85vh] max-w-3xl overflow-y-auto">
          <DialogHeader className="min-w-0 wrap-anywhere">
            <DialogTitle>{t("hub.projects.settingsTitle")}</DialogTitle>
            <DialogDescription>{activeProject.slug}</DialogDescription>
          </DialogHeader>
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
              <div className="grid gap-2">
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
                {notice ? (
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
                {error ? (
                  <p role="alert" className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-sm text-danger">
                    {localizedError(i18n, error)}
                  </p>
                ) : null}
              </div>
              <div className="flex flex-wrap items-center gap-2 border-t border-subtle pt-2">
                {!archived ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => setArchiveOpen(true)}
                    disabled={pending !== null}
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
                    disabled={pending !== null}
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
                  disabled={pending !== null}
                  className="motion-reduce:transition-none"
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                  {t("hub.projects.delete")}
                </Button>
                <Button
                  variant="danger"
                  size="sm"
                  onClick={openPermanentDelete}
                  disabled={pending !== null}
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
                  disabled={pending !== null || !name.trim() || !defaultBranch.trim()}
                >
                  {pending === "save" ? t("common.working") : t("hub.projects.save")}
                </Button>
              </DialogFooter>
            </TabsContent>
            <TabsContent value="teams" className="outline-none">
              <TeamsTab api={api} projectId={activeProject.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="roles-agents" className="outline-none">
              <RolesAgentsTab key={activeProject.id} api={api} projectId={activeProject.id}
                canManage={canManage} initialRoleKey={initialRoleKey} />
            </TabsContent>
            <TabsContent value="quota" className="outline-none">
              <QuotaTab api={api} projectId={activeProject.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="budgets" className="outline-none">
              <BudgetBoostsTab api={api} projectId={activeProject.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="schedule" className="outline-none">
              <WorkingHoursTab api={api} projectId={activeProject.id} canManage={canManage} />
            </TabsContent>
            <TabsContent value="members" className="outline-none">
              <MembersTab api={api} projectId={activeProject.id} canManage={canManage} />
            </TabsContent>
          </Tabs>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={archiveOpen}
        onOpenChange={setArchiveOpen}
        title={t("hub.projects.archiveTitle")}
        description={t("hub.projects.archiveDesc")}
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
        description={t("hub.projects.deleteDesc")}
        consequences={[
          t("hub.projects.deleteConsequence1"),
          t("hub.projects.deleteConsequence2"),
          t("hub.projects.deleteConsequence3"),
        ]}
        confirmLabel={pending === "delete" ? t("common.working") : t("hub.projects.delete")}
        cancelLabel={t("common.cancel")}
        tone="destructive"
        loading={pending === "delete"}
        onConfirm={handleDelete}
      />

      <PermanentDeleteDialog
        open={permanentDeleteOpen}
        onOpenChange={(next) => {
          setPermanentDeleteOpen(next);
          if (!next) setPermanentDeleteError(null);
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
        expectedName={activeProject.name}
        confirmLabel={t("hub.projects.permanentDelete")}
        workingLabel={t("common.working")}
        cancelLabel={t("common.cancel")}
        loading={pending === "permanent-delete"}
        error={
          permanentDeleteError ? (
            <p
              role="alert"
              data-testid="permanent-delete-error"
              className="rounded-sm border border-danger-border bg-danger-bg px-2 py-1 text-sm text-danger"
            >
              {localizedError(i18n, permanentDeleteError)}
            </p>
          ) : null
        }
        extra={
          <>
            <ArchiveWarning query={replacements} />
            {replacements.error ? (
              <div role="alert" className="text-sm text-danger">
                {localizedError(i18n, replacements.error)}
                <Button size="sm" onClick={() => void replacements.refetch()}>{t("common.retry")}</Button>
              </div>
            ) : null}
            {replacementOptions.length > 0 ? (
              <label
                className="grid gap-1 text-sm text-secondary"
                htmlFor="hub-project-permanent-replacement"
              >
                {t("hub.projects.permanentDeleteReplacement")}
                <Select
                  id="hub-project-permanent-replacement"
                  value={replacementId}
                  onChange={(event) => setReplacementId(event.target.value)}
                  disabled={pending === "permanent-delete"}
                >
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
        onConfirm={handlePermanentDelete}
      />
    </>
  );
}
