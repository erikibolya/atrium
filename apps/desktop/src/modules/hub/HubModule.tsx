import * as React from "react";
import {
  Archive,
  BarChart3,
  BookOpen,
  FolderGit2,
  FolderKanban,
  Palette,
  Plus,
  RefreshCw,
} from "lucide-react";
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
  cn,
} from "@atrium/ui";
import { BoardView } from "./BoardView";
import type { HubMessageKey, TranslateParams } from "./catalog";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { HubI18nProvider, useHubI18n } from "./i18n";
import { KnowledgePanel } from "./KnowledgePanel";
import { MetricsPanel } from "./MetricsPanel";
import { derivePermissions } from "./permissions";
import { TaskDetail } from "./TaskDetail";
import { HubPreferencesProvider, useHubPreferences } from "./theme";
import { ThemeSettingsPanel } from "./ThemeSettingsPanel";
import type {
  AccountPreferencesView,
  HubApi,
  HubLocale,
  PreferencesCache,
  ProjectView,
  SessionView,
} from "./types";

export type HubView = "board" | "knowledge" | "metrics" | "theme";

export interface HubModuleProps {
  /** Injectable API adapter (real transport or test fake). */
  api: HubApi;
  /** Fallback locale before cached/server preferences are available. */
  locale?: HubLocale;
  initialProjectId?: string;
  initialView?: HubView;
  initialTaskId?: string;
  /** Non-secret local appearance cache; defaults to localStorage. */
  preferencesCache?: PreferencesCache;
  onOpenModule?: (
    module: "design" | "capture" | "brief" | "ops" | "hub",
    context?: { taskId?: string; projectId?: string },
  ) => void;
  onPreferencesSynced?: (preferences: AccountPreferencesView) => void;
  connectionSlot?: React.ReactNode;
  onRetrySession?: () => void;
  className?: string;
}

export function HubModule({
  api,
  locale = "en",
  initialProjectId,
  initialView = "board",
  initialTaskId,
  preferencesCache,
  onOpenModule,
  onPreferencesSynced,
  connectionSlot,
  onRetrySession,
  className,
}: HubModuleProps) {
  return (
    <HubPreferencesProvider
      api={api}
      initialLocale={locale}
      {...(preferencesCache ? { cache: preferencesCache } : {})}
      {...(onPreferencesSynced ? { onPreferencesSynced } : {})}
    >
      <HubLocaleBridge>
        <HubShell
          api={api}
          initialProjectId={initialProjectId}
          initialView={initialView}
          initialTaskId={initialTaskId}
          onOpenModule={onOpenModule}
          connectionSlot={connectionSlot}
          onRetrySession={onRetrySession}
          className={className}
        />
      </HubLocaleBridge>
    </HubPreferencesProvider>
  );
}

function HubLocaleBridge({ children }: { children: React.ReactNode }) {
  const { preferences } = useHubPreferences();
  return <HubI18nProvider locale={preferences.locale}>{children}</HubI18nProvider>;
}

function HubShell({
  api,
  initialProjectId,
  initialView,
  initialTaskId,
  onOpenModule,
  connectionSlot,
  onRetrySession,
  className,
}: {
  api: HubApi;
  initialProjectId?: string;
  initialView: HubView;
  initialTaskId?: string;
  onOpenModule?: HubModuleProps["onOpenModule"];
  connectionSlot?: React.ReactNode;
  onRetrySession?: () => void;
  className?: string;
}) {
  const i18n = useHubI18n();
  const { t } = i18n;
  const { offline } = useHubPreferences();
  const [session, setSession] = React.useState<SessionView | null>(null);
  const [projects, setProjects] = React.useState<ProjectView[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [loadError, setLoadError] = React.useState<unknown>(null);
  const [reloadKey, setReloadKey] = React.useState(0);
  const [selectedProjectId, setSelectedProjectId] = React.useState<string | undefined>(
    initialProjectId,
  );
  const [view, setView] = React.useState<HubView>(initialView);
  const [selectedTaskId, setSelectedTaskId] = React.useState<string | undefined>(initialTaskId);
  const [createOpen, setCreateOpen] = React.useState(false);
  const [newName, setNewName] = React.useState("");
  const [newSlug, setNewSlug] = React.useState("");
  const [newDescription, setNewDescription] = React.useState("");
  const [archiveOpen, setArchiveOpen] = React.useState(false);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<{ key: HubMessageKey; params?: TranslateParams } | null>(
    null,
  );

  React.useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    Promise.all([api.getSession(), api.listProjects()])
      .then(([sessionResult, projectsResult]) => {
        if (cancelled) return;
        setSession(sessionResult);
        setProjects(projectsResult);
        setSelectedProjectId((previous) => {
          const candidates = [previous, initialProjectId].filter(
            (id): id is string => Boolean(id),
          );
          for (const candidate of candidates) {
            if (projectsResult.some((project) => project.id === candidate)) return candidate;
          }
          const active = projectsResult.find((project) => project.status === "active");
          return active?.id ?? projectsResult[0]?.id;
        });
        setLoading(false);
      })
      .catch((caught: unknown) => {
        if (cancelled) return;
        setLoadError(caught);
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, initialProjectId, reloadKey]);

  const selectedProject = projects.find((project) => project.id === selectedProjectId);
  const permissions = React.useMemo(
    () => derivePermissions(session, selectedProject),
    [session, selectedProject],
  );

  const handleRetry = () => {
    onRetrySession?.();
    setReloadKey((key) => key + 1);
  };

  const handleCreateProject = () => {
    if (!newName.trim() || pending) return;
    setPending("create");
    setActionError(null);
    api
      .createProject({
        name: newName.trim(),
        ...(newSlug.trim() ? { slug: newSlug.trim() } : {}),
        ...(newDescription.trim() ? { description: newDescription.trim() } : {}),
      })
      .then((created) => {
        setProjects((previous) => [created, ...previous]);
        setSelectedProjectId(created.id);
        setSelectedTaskId(undefined);
        setView("board");
        setCreateOpen(false);
        setNewName("");
        setNewSlug("");
        setNewDescription("");
        setNotice({ key: "hub.projects.created" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleArchiveProject = () => {
    if (!selectedProject || pending) return;
    setPending("archive");
    setActionError(null);
    api
      .archiveProject(selectedProject.id, selectedProject.revision)
      .then((archived) => {
        setProjects((previous) =>
          previous.map((project) =>
            project.id === archived.id
              ? { ...archived, status: "archived" as const, archived_at: archived.archived_at ?? new Date().toISOString() }
              : project,
          ),
        );
        setArchiveOpen(false);
        setNotice({ key: "hub.projects.archivedDone" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleViewChange = (next: string) => {
    setView(next as HubView);
    setSelectedTaskId(undefined);
  };

  const stateKind = isRevokedError(loadError)
    ? "revoked"
    : isNetworkError(loadError)
      ? "offline"
      : "error";

  return (
    <div
      data-hub-module="hub"
      data-hub-state={selectedTaskId ? "task" : view}
      className={cn(
        "flex min-h-0 min-w-0 flex-1 flex-col bg-window text-primary",
        className,
      )}
    >
      {loading && !session ? (
        <div
          role="status"
          className="flex flex-1 items-center justify-center p-6 text-sm text-secondary"
        >
          {t("hub.loading")}
        </div>
      ) : null}

      {loadError ? (
        <div className="flex flex-1 items-center justify-center p-4">
          <div
            role="alert"
            data-hub-state={stateKind}
            className="grid max-w-md gap-3 rounded-md border border-danger-border bg-panel p-4 text-sm"
          >
            <h2 className="text-base font-semibold text-primary">
              {stateKind === "revoked"
                ? t("hub.session.revokedTitle")
                : stateKind === "offline"
                  ? t("hub.session.offlineTitle")
                  : t("common.error")}
            </h2>
            <p className="text-xs text-secondary">
              {stateKind === "revoked"
                ? t("hub.session.revokedBody")
                : stateKind === "offline"
                  ? t("hub.session.offlineBody")
                  : localizedError(i18n, loadError)}
            </p>
            <div>
              <Button
                variant="primary"
                size="sm"
                onClick={handleRetry}
                className="motion-reduce:transition-none"
              >
                <RefreshCw className="size-3.5" aria-hidden="true" />
                {t("common.retry")}
              </Button>
            </div>
          </div>
        </div>
      ) : null}

      {!loading && !loadError && session ? (
        <Tabs
          value={view}
          onValueChange={handleViewChange}
          className="flex min-h-0 min-w-0 flex-1 flex-col"
        >
          <header className="flex flex-wrap items-center gap-2 border-b border-subtle bg-toolbar px-2 py-1.5">
            <div className="flex items-center gap-1.5">
              <FolderGit2 className="size-3.5 text-muted" aria-hidden="true" />
              <label htmlFor="hub-project-switcher" className="sr-only">
                {t("hub.projects.label")}
              </label>
              <Select
                id="hub-project-switcher"
                aria-label={t("hub.projects.switchLabel")}
                value={selectedProjectId ?? ""}
                onChange={(event) => {
                  setSelectedProjectId(event.target.value || undefined);
                  setSelectedTaskId(undefined);
                  setNotice(null);
                }}
                wrapperClassName="w-52"
                disabled={projects.length === 0}
              >
                {projects.length === 0 ? (
                  <option value="">{t("hub.projects.empty")}</option>
                ) : null}
                {projects.map((project) => (
                  <option key={project.id} value={project.id}>
                    {project.status === "archived"
                      ? `${project.name} · ${t("hub.projects.archived")}`
                      : project.name}
                  </option>
                ))}
              </Select>
              {selectedProject?.status === "archived" ? (
                <Badge variant="warning" data-project-archived="true">
                  {t("hub.projects.archived")}
                </Badge>
              ) : null}
            </div>

            <TabsList aria-label={t("hub.nav.aria")}>
              <TabsTrigger value="board" className="motion-reduce:transition-none">
                <FolderKanban className="size-3.5" aria-hidden="true" />
                {t("hub.nav.board")}
              </TabsTrigger>
              <TabsTrigger value="knowledge" className="motion-reduce:transition-none">
                <BookOpen className="size-3.5" aria-hidden="true" />
                {t("hub.nav.knowledge")}
              </TabsTrigger>
              <TabsTrigger value="metrics" className="motion-reduce:transition-none">
                <BarChart3 className="size-3.5" aria-hidden="true" />
                {t("hub.nav.metrics")}
              </TabsTrigger>
              <TabsTrigger value="theme" className="motion-reduce:transition-none">
                <Palette className="size-3.5" aria-hidden="true" />
                {t("hub.nav.theme")}
              </TabsTrigger>
            </TabsList>

            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              {pending ? (
                <span role="status" className="text-xs text-muted">
                  {t("common.working")}
                </span>
              ) : null}
              {connectionSlot ?? (
                <span
                  data-connection={offline ? "offline" : "online"}
                  title={t("hub.connection")}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-full border px-1.5 py-0.5 text-[10px]",
                    offline
                      ? "border-warning-border bg-warning-bg text-warning"
                      : "border-success-border bg-success-bg text-success",
                  )}
                >
                  <span
                    aria-hidden="true"
                    className={cn(
                      "size-1.5 rounded-full",
                      offline ? "bg-warning" : "bg-success",
                    )}
                  />
                  {offline ? t("hub.connection.offline") : t("hub.connection.synced")}
                </span>
              )}
              {permissions.canCreateProject ? (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    setActionError(null);
                    setCreateOpen(true);
                  }}
                  className="motion-reduce:transition-none"
                >
                  <Plus className="size-3.5" aria-hidden="true" />
                  {t("hub.projects.new")}
                </Button>
              ) : null}
              {selectedProject && permissions.canArchiveProject ? (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setActionError(null);
                    setArchiveOpen(true);
                  }}
                  className="motion-reduce:transition-none"
                >
                  <Archive className="size-3.5" aria-hidden="true" />
                  {t("hub.projects.archive")}
                </Button>
              ) : null}
            </div>
          </header>

          {selectedProject?.status === "archived" ? (
            <div
              role="status"
              data-project-readonly="true"
              className="border-b border-warning-border bg-warning-bg px-3 py-1.5 text-xs text-warning"
            >
              {t("hub.projects.readOnly")}
            </div>
          ) : null}

          {notice ? (
            <div
              role="status"
              aria-live="polite"
              data-hub-notice={notice.key}
              className="border-b border-success-border bg-success-bg px-3 py-1.5 text-xs text-success"
            >
              {t(notice.key, notice.params)}
            </div>
          ) : null}
          {actionError ? (
            <div
              role="alert"
              className="border-b border-danger-border bg-danger-bg px-3 py-1.5 text-xs text-danger"
            >
              {localizedError(i18n, actionError)}
            </div>
          ) : null}

          <div className="flex min-h-0 min-w-0 flex-1 flex-col">
            {projects.length === 0 ? (
              <div
                data-hub-state="empty"
                className="m-3 grid gap-2 rounded-md border border-dashed border-default bg-panel p-4 text-sm text-secondary"
              >
                <p>{t("hub.projects.empty")}</p>
                {permissions.canCreateProject ? (
                  <div>
                    <Button
                      variant="primary"
                      size="sm"
                      onClick={() => setCreateOpen(true)}
                      className="motion-reduce:transition-none"
                    >
                      <Plus className="size-3.5" aria-hidden="true" />
                      {t("hub.projects.new")}
                    </Button>
                  </div>
                ) : null}
              </div>
            ) : selectedTaskId && selectedProject ? (
              <TaskDetail
                api={api}
                projectId={selectedProject.id}
                taskId={selectedTaskId}
                permissions={permissions}
                currentAccountId={session.account.id}
                onBack={() => setSelectedTaskId(undefined)}
                onOpenModule={onOpenModule}
              />
            ) : selectedProject ? (
              <>
                <TabsContent value="board" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <BoardView
                    api={api}
                    projectId={selectedProject.id}
                    permissions={permissions}
                    onSelectTask={(taskId) => setSelectedTaskId(taskId)}
                  />
                </TabsContent>
                <TabsContent value="knowledge" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <KnowledgePanel
                    api={api}
                    projectId={selectedProject.id}
                    permissions={permissions}
                  />
                </TabsContent>
                <TabsContent value="metrics" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <MetricsPanel
                    api={api}
                    projectId={selectedProject.id}
                    onOpenModule={onOpenModule}
                  />
                </TabsContent>
                <TabsContent value="theme" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <ThemeSettingsPanel api={api} />
                </TabsContent>
              </>
            ) : null}
          </div>
        </Tabs>
      ) : null}

      <Dialog open={createOpen} onOpenChange={setCreateOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("hub.projects.createTitle")}</DialogTitle>
          </DialogHeader>
          <div className="grid gap-2">
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-name">
              {t("hub.projects.name")}
              <Input
                id="hub-new-project-name"
                value={newName}
                onChange={(event) => setNewName(event.target.value)}
                required
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-slug">
              {t("hub.projects.slug")}
              <Input
                id="hub-new-project-slug"
                value={newSlug}
                onChange={(event) => setNewSlug(event.target.value)}
              />
            </label>
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-description">
              {t("hub.projects.description")}
              <Textarea
                id="hub-new-project-description"
                value={newDescription}
                onChange={(event) => setNewDescription(event.target.value)}
              />
            </label>
            {actionError ? (
              <p role="alert" className="text-xs text-danger">
                {localizedError(i18n, actionError)}
              </p>
            ) : null}
          </div>
          <DialogFooter>
            <Button
              variant="secondary"
              onClick={() => setCreateOpen(false)}
              disabled={pending === "create"}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={handleCreateProject}
              disabled={pending === "create" || !newName.trim()}
            >
              {pending === "create" ? t("common.working") : t("hub.projects.create")}
            </Button>
          </DialogFooter>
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
        onConfirm={handleArchiveProject}
      />
    </div>
  );
}
