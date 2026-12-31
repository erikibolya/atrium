import * as React from "react";
import {
  Activity,
  BarChart3,
  BookOpen,
  Camera,
  ChevronDown,
  ClipboardList,
  FileText,
  FolderKanban,
  Menu,
  MoreHorizontal,
  Palette,
  PenTool,
  Plus,
  RefreshCw,
  Server,
  Timer,
} from "lucide-react";
import { QueryClient, QueryClientProvider, useQueryClient } from "@tanstack/react-query";
import { useHubProjects, useHubSession } from "./useHubProjects";
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  Input,
  Select,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Textarea,
  cn,
} from "@atrium/ui";
import { queryKeys } from "../../lib/events/reconcile";
import { AuditsPanel } from "./AuditsPanel";
import { ArchiveWarning } from "./ArchiveWarning";
import { AutonomyPanel } from "./AutonomyPanel";
import { EnvironmentsPanel } from "./EnvironmentsPanel";
import { BoardView, type BoardLocation } from "./BoardView";
import { WorkspaceHeader } from "../WorkspaceHeader";
import { BudgetStatusBar } from "./BudgetStatusBar";
import type { HubMessageKey, TranslateParams } from "./catalog";
import { isNetworkError, isRevokedError, localizedError } from "./errors";
import { HubI18nProvider, useHubI18n } from "./i18n";
import { KnowledgePanel } from "./KnowledgePanel";
import { MetricsPanel } from "./MetricsPanel";
import { derivePermissions, principalHasScope } from "./permissions";
import type { AtriumApiClient } from "../../lib/api/client";
import { ProjectRosterPanel } from "./ProjectRosterPanel";
import { ReadyWaitNotice } from "./ReadyWaitNotice";
import {
  ProjectSettingsDialog,
  type ProjectSettingsTab,
} from "./ProjectSettingsDialog";
import { RunsPanel } from "./RunsPanel";
import { TaskDetail } from "./TaskDetail";
import { TeamAccess, useTeamFilter, WorkspaceTeamFilter } from "./TeamFilter";
import { HubPreferencesProvider, useHubPreferences } from "./theme";
import { ThemeSettingsPanel } from "./ThemeSettingsPanel";
import type {
  AccountPreferencesView,
  HubApi,
  HubLocale,
  PreferencesCache,
  ProjectView,
} from "./types";

export type HubView =
  | "board"
  | "knowledge"
  | "runs"
  | "autonomy"
  | "audits"
  | "environments"
  | "metrics"
  | "theme";

export interface HubModuleProps {
  /** Injectable API adapter (real transport or test fake). */
  api: HubApi;
  /** Account-bound JSON and binary transport for on-demand visual comparisons. */
  proofClient?: AtriumApiClient;
  /** Fallback locale before cached/server preferences are available. */
  locale?: HubLocale;
  initialProjectId?: string;
  /** Controlled selection from the shell/Hub workspace. `undefined` keeps local state. */
  selectedProjectId?: string | null;
  onSelectProject?: (projectId: string) => void;
  /** Shared TanStack query client (shell provider); a local one is used when omitted. */
  queryClient?: QueryClient;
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
  proofClient,
  locale = "en",
  initialProjectId,
  selectedProjectId,
  onSelectProject,
  queryClient,
  initialView = "board",
  initialTaskId,
  preferencesCache,
  onOpenModule,
  onPreferencesSynced,
  connectionSlot,
  onRetrySession,
  className,
}: HubModuleProps) {
  const localClient = React.useMemo(
    () =>
      queryClient ??
      new QueryClient({
        defaultOptions: {
          queries: { retry: false, refetchOnWindowFocus: false, staleTime: 5_000 },
        },
      }),
    [api, queryClient],
  );
  const [connection, setConnection] = React.useState({ api, localClient, version: 0 });
  if (connection.api !== api || connection.localClient !== localClient) {
    setConnection({ api, localClient, version: connection.version + 1 });
  }
  return (
    <QueryClientProvider key={connection.version} client={localClient}>
      <HubPreferencesProvider
        api={api}
        initialLocale={locale}
        {...(preferencesCache ? { cache: preferencesCache } : {})}
        {...(onPreferencesSynced ? { onPreferencesSynced } : {})}
      >
        <HubLocaleBridge>
          <HubShell
            key={selectedProjectId ?? "unselected"}
            api={api}
            proofClient={proofClient}
            initialProjectId={initialProjectId}
            controlledProjectId={selectedProjectId}
            onSelectProject={onSelectProject}
            initialView={initialView}
            initialTaskId={initialTaskId}
            onOpenModule={onOpenModule}
            connectionSlot={connectionSlot}
            onRetrySession={onRetrySession}
            className={className}
          />
        </HubLocaleBridge>
      </HubPreferencesProvider>
    </QueryClientProvider>
  );
}

function HubLocaleBridge({ children }: { children: React.ReactNode }) {
  const { preferences } = useHubPreferences();
  return <HubI18nProvider locale={preferences.locale}>{children}</HubI18nProvider>;
}

function HubShell({
  api,
  proofClient,
  initialProjectId,
  controlledProjectId,
  onSelectProject,
  initialView,
  initialTaskId,
  onOpenModule,
  connectionSlot,
  onRetrySession,
  className,
}: {
  api: HubApi;
  proofClient?: AtriumApiClient;
  initialProjectId?: string;
  controlledProjectId?: string | null;
  onSelectProject?: (projectId: string) => void;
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
  const queryClient = useQueryClient();
  const sessionQuery = useHubSession(api);
  const session = sessionQuery.data ?? null;
  const projectsQuery = useHubProjects(api);
  const projects = projectsQuery.data ?? [];
  const loading = sessionQuery.isPending || projectsQuery.isPending;
  const loadError = sessionQuery.error ?? projectsQuery.error ?? null;
  const selectionControlled = controlledProjectId !== undefined;
  const [internalSelectedProjectId, setInternalSelectedProjectId] = React.useState<
    string | undefined
  >(initialProjectId);
  const selectedProjectId = selectionControlled
    ? (controlledProjectId ?? undefined)
    : internalSelectedProjectId;
  const [view, setView] = React.useState<HubView>(initialView);
  const [selectedTaskId, setSelectedTaskId] = React.useState<string | undefined>(initialTaskId);
  // Removing a query does not clear an active observer's last result.
  // Close the detail and its dialogs on remote deletion or access loss.
  React.useEffect(() => {
    if (!selectedTaskId) return;
    return queryClient.getQueryCache().subscribe(event => {
      if (event.type !== "removed") return;
      const [kind, id] = event.query.queryKey;
      if (kind === "task" && id === selectedTaskId) {
        setSelectedTaskId(current => current === id ? undefined : current);
      }
    });
  }, [queryClient, selectedTaskId]);
  const [boardLocation, setBoardLocation] = React.useState<BoardLocation & { scope: string }>();
  const [createOpen, setCreateOpen] = React.useState(false);
  const [newName, setNewName] = React.useState("");
  const [newSlug, setNewSlug] = React.useState("");
  const [newDescription, setNewDescription] = React.useState("");
  const [newRepositoryUrl, setNewRepositoryUrl] = React.useState("");
  const [newDefaultBranch, setNewDefaultBranch] = React.useState("dev");
  const [newVerifyCommand, setNewVerifyCommand] = React.useState("");
  const [newReviewPolicy, setNewReviewPolicy] = React.useState<"human_approval" | "full_autonomy">(
    "human_approval",
  );
  const [settingsProject, setSettingsProject] = React.useState<string>();
  const [settingsTab, setSettingsTab] = React.useState<ProjectSettingsTab>("general");
  const [rosterRefreshKey, setRosterRefreshKey] = React.useState(0);
  const [rosterDrawerOpen, setRosterDrawerOpen] = React.useState(false);
  const rosterTrigger = React.useRef<HTMLButtonElement>(null);
  const [pending, setPending] = React.useState<string | null>(null);
  const [actionError, setActionError] = React.useState<unknown>(null);
  const [notice, setNotice] = React.useState<{ key: HubMessageKey; params?: TranslateParams } | null>(
    null,
  );

  const selectProject = React.useCallback(
    (projectId: string | undefined) => {
      if (selectionControlled) {
        if (projectId && onSelectProject) onSelectProject(projectId);
      } else {
        setInternalSelectedProjectId(projectId);
      }
      setSelectedTaskId(undefined);
      setNotice(null);
    },
    [selectionControlled, onSelectProject],
  );

  React.useEffect(() => {
    if (selectionControlled || projectsQuery.isPending) return;
    if (selectedProjectId && projects.some((project) => project.id === selectedProjectId)) {
      return;
    }
    const candidates = [selectedProjectId, initialProjectId].filter(
      (id): id is string => Boolean(id),
    );
    let next: string | undefined;
    for (const candidate of candidates) {
      if (projects.some((project) => project.id === candidate)) {
        next = candidate;
        break;
      }
    }
    if (!next) {
      next = (projects.find((project) => project.status === "active") ?? projects[0])?.id;
    }
    if (next !== selectedProjectId) {
      setInternalSelectedProjectId(next);
      setSelectedTaskId(undefined);
    }
  }, [
    selectionControlled,
    projectsQuery.isPending,
    projects,
    selectedProjectId,
    initialProjectId,
  ]);

  const selectedProject = projects.find((project) => project.id === selectedProjectId);
  const workspaceFilter = React.useContext(WorkspaceTeamFilter);
  const localFilter = useTeamFilter(api, loadError ? null : session, selectedProject?.id, !workspaceFilter);
  const teamFilter = workspaceFilter ?? localFilter;
  // The existing read-only roster uses the server-authorized project list.
  // The filter additionally needs a confirmed PAT project grant.
  const showRoster = principalHasScope(session, "project:read");
  const showProjectSlug = selectedProject && projects.some(
    (project) =>
      project.id !== selectedProject.id &&
      project.name.trim().toLowerCase() === selectedProject.name.trim().toLowerCase(),
  );
  const permissions = React.useMemo(
    () => derivePermissions(session, selectedProject),
    [session, selectedProject],
  );
  React.useEffect(() => {
    if (selectedProject && view === "environments" && !permissions.canReadEnvironments) setView("board");
  }, [permissions.canReadEnvironments, selectedProject, view]);

  const handleRetry = () => {
    onRetrySession?.();
    void sessionQuery.refetch();
    void projectsQuery.refetch();
  };

  const updateProjectsCache = (updater: (previous: ProjectView[]) => ProjectView[]) => {
    queryClient.setQueryData<ProjectView[]>(queryKeys.projects, (previous) =>
      updater(Array.isArray(previous) ? previous : []),
    );
    void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
    void queryClient.invalidateQueries({ queryKey: queryKeys.access });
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
        ...(newDefaultBranch.trim() ? { default_branch: newDefaultBranch.trim() } : {}),
        ...(newRepositoryUrl.trim() ? { repository_url: newRepositoryUrl.trim() } : {}),
        ...(newVerifyCommand.trim() ? { verify_command: newVerifyCommand.trim() } : {}),
        review_policy: newReviewPolicy,
      })
      .then((created) => {
        updateProjectsCache((previous) => [
          created,
          ...previous.filter((project) => project.id !== created.id),
        ]);
        selectProject(created.id);
        setView("board");
        setCreateOpen(false);
        setNewName("");
        setNewSlug("");
        setNewDescription("");
        setNewRepositoryUrl("");
        setNewDefaultBranch("dev");
        setNewVerifyCommand("");
        setNewReviewPolicy("human_approval");
        setNotice({ key: "hub.projects.created" });
      })
      .catch((caught: unknown) => setActionError(caught))
      .finally(() => setPending(null));
  };

  const handleViewChange = (next: string) => {
    setView(next as HubView);
    setSelectedTaskId(undefined);
  };

  const openSettings = React.useCallback((tab: ProjectSettingsTab = "general") => {
    setActionError(null);
    setRosterDrawerOpen(false);
    setSettingsTab(tab);
    setSettingsProject(selectedProjectId);
  }, [selectedProjectId]);

  const handleOpenModule = (
    module: "design" | "capture" | "brief",
    projectId: string,
  ) => {
    onOpenModule?.(module, { projectId });
  };

  React.useEffect(() => {
    setRosterDrawerOpen(false);
    setBoardLocation(undefined);
    setSettingsProject(undefined);
  }, [selectedProjectId]);

  const stateKind = isRevokedError(loadError)
    ? "revoked"
    : isNetworkError(loadError)
      ? "offline"
      : "error";

  return (
    <TeamAccess.Provider value={teamFilter.scope}>
    <div
      data-hub-module="hub"
      data-hub-state={selectedTaskId ? "task" : view}
      className={cn(
        "flex min-h-0 min-w-0 flex-1 flex-col bg-window text-primary",
        className,
      )}
    >
      {loading && !loadError ? (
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
          className="flex min-h-0 min-w-0 flex-1 overflow-hidden"
        >
          {selectedProject && showRoster ? (
            <ProjectRosterPanel
              api={api}
              project={selectedProject}
              permissions={permissions}
              onOpenSettings={openSettings}
              refreshKey={rosterRefreshKey}
              drawerOpen={rosterDrawerOpen}
              drawerTrigger={rosterTrigger}
              onCloseDrawer={() => setRosterDrawerOpen(false)}
            />
          ) : null}
          <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          <WorkspaceHeader
            workspace="hub"
            data-hub-header="merged"
            className="gap-1 px-2"
          >
              <h1 data-hub-project-name="true" className="sr-only">
                {selectedProject?.name ?? t("hub.projects.none")}
                {selectedProject && showProjectSlug ? ` · ${selectedProject.slug}` : null}
              </h1>
              {selectedProject && showRoster ? (
                <Button
                  variant="ghost"
                  size="xs"
                  aria-label={t("hub.roster.open")}
                  ref={rosterTrigger}
                  aria-haspopup="dialog"
                  aria-expanded={rosterDrawerOpen}
                  data-hub-roster-toggle="true"
                  onClick={() => setRosterDrawerOpen(true)}
                  className="px-1.5 lg:hidden motion-reduce:transition-none"
                >
                  <Menu className="size-3.5" aria-hidden="true" />
                </Button>
              ) : null}
              <TabsList
                aria-label={t("hub.nav.aria")}
                className="h-auto min-w-0 shrink overflow-x-auto border-none bg-transparent p-1"
              >
                {([["board", FolderKanban], ["runs", Activity], ["knowledge", BookOpen]] as const).map(([id, Icon]) => (
                  <TabsTrigger
                    key={id}
                    value={id}
                    className="h-7 text-sm data-[state=active]:bg-selected data-[state=active]:text-brand motion-reduce:transition-none"
                  >
                    <Icon className="size-3.5" aria-hidden="true" />
                    {t(`hub.nav.${id}`)}
                  </TabsTrigger>
                ))}
                <div role="group" aria-label={t("hub.nav.advanced")} className="ml-1 flex gap-1 border-l border-subtle pl-1.5">
                  {([["autonomy", Timer], ["audits", ClipboardList], ["environments", Server], ["metrics", BarChart3], ["theme", Palette]] as const)
                    .filter(([id]) => id !== "environments" || permissions.canReadEnvironments).map(([id, Icon]) => (
                    <TabsTrigger
                      key={id}
                      value={id}
                      aria-label={t(`hub.nav.${id}`)}
                      title={t(`hub.nav.${id}`)}
                      className="min-h-7 min-w-7 px-1.5 text-sm data-[state=active]:bg-selected data-[state=active]:text-brand motion-reduce:transition-none"
                    >
                      <Icon className="size-3.5" aria-hidden="true" />
                      <span className={view === id ? undefined : "hidden xl:inline"}>{t(`hub.nav.${id}`)}</span>
                    </TabsTrigger>
                  ))}
                </div>
              </TabsList>
              {selectedProject?.status === "archived" ? (
                <Badge variant="warning" data-project-archived="true">
                  {t("hub.projects.archived")}
                </Badge>
              ) : null}
            <div className="ml-auto flex shrink-0 items-center gap-1.5">
              {pending ? (
                <span role="status" className="text-xs text-muted">
                  {t("common.working")}
                </span>
              ) : null}
              {connectionSlot !== undefined ? connectionSlot : (
                <span
                  data-connection={offline ? "offline" : "online"}
                  title={t("hub.connection")}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-full border px-1.5 py-0.5 text-xs",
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
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button
                    variant="secondary"
                    size="sm"
                    aria-label={t("hub.header.openIn")}
                    className="motion-reduce:transition-none"
                  >
                    <span>{t("hub.header.openIn")}</span>
                    <ChevronDown className="size-3" aria-hidden="true" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="w-52">
                  <DropdownMenuLabel>{t("hub.header.openIn")}</DropdownMenuLabel>
                  <DropdownMenuItem
                    disabled={!selectedProject}
                    onSelect={() => {
                      if (selectedProject) handleOpenModule("design", selectedProject.id);
                    }}
                  >
                    <PenTool aria-hidden="true" />
                    {t("hub.header.openDesign")}
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    disabled={!selectedProject}
                    onSelect={() => {
                      if (selectedProject) handleOpenModule("capture", selectedProject.id);
                    }}
                  >
                    <Camera aria-hidden="true" />
                    {t("hub.header.openCapture")}
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    disabled={!selectedProject}
                    onSelect={() => {
                      if (selectedProject) handleOpenModule("brief", selectedProject.id);
                    }}
                  >
                    <FileText aria-hidden="true" />
                    {t("hub.header.openBrief")}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>

              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button
                    variant="ghost"
                    size="sm"
                    aria-label={t("hub.header.more")}
                    data-hub-overflow-trigger="true"
                    className="size-7 px-0 motion-reduce:transition-none"
                  >
                    <MoreHorizontal className="size-4" aria-hidden="true" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="w-48">
                  <DropdownMenuLabel>{t("hub.header.actions")}</DropdownMenuLabel>
                  {selectedProject ? (
                    <DropdownMenuItem onSelect={() => openSettings("general")}>
                      {t("hub.projects.settings")}
                    </DropdownMenuItem>
                  ) : null}
                  {permissions.canCreateProject ? (
                    <>
                      {selectedProject ? <DropdownMenuSeparator /> : null}
                      <DropdownMenuItem
                        onSelect={() => {
                          setActionError(null);
                          setCreateOpen(true);
                        }}
                      >
                        <Plus aria-hidden="true" />
                        {t("hub.projects.new")}
                      </DropdownMenuItem>
                    </>
                  ) : null}
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          </WorkspaceHeader>

          <ArchiveWarning query={projectsQuery} />

          {selectedProject?.status === "archived" ? (
            <div
              role="status"
              data-project-readonly="true"
              className="shrink-0 border-b border-warning-border bg-warning-bg px-3 py-1.5 text-xs text-warning"
            >
              {t("hub.projects.readOnly")}
            </div>
          ) : null}

          {notice ? (
            <div
              role="status"
              aria-live="polite"
              data-hub-notice={notice.key}
              className="shrink-0 border-b border-success-border bg-success-bg px-3 py-1.5 text-xs text-success"
            >
              {t(notice.key, notice.params)}
            </div>
          ) : null}
          {actionError ? (
            <div
              role="alert"
              className="shrink-0 border-b border-danger-border bg-danger-bg px-3 py-1.5 text-xs text-danger"
            >
              {localizedError(i18n, actionError)}
            </div>
          ) : null}
          {selectedProject ? (
            <ReadyWaitNotice
              key={selectedProject.id}
              api={api}
              projectId={selectedProject.id}
              projectName={showProjectSlug ? `${selectedProject.name} (${selectedProject.slug})` : selectedProject.name}
              canResume={permissions.canManageSettings && session?.principal.kind === "session" &&
                selectedProject.status === "active"}
            />
          ) : null}

          {selectedProject ? (
            <BudgetStatusBar
              api={api}
              projectId={selectedProject.id}
              {...(selectedTaskId ? { taskId: selectedTaskId } : {})}
            />
          ) : null}

            {projects.length === 0 && !projectsQuery.archiveError ? (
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
                key={`${session.account.id}:${selectedProject.id}:${selectedTaskId}`}
                api={api}
                proofClient={permissions.authenticated && (
                  session.principal.kind === "session" ||
                  (session.principal.project_ids.includes(selectedProject.id) &&
                    ["task:read", "run:read", "capture:read"].some(scope => principalHasScope(session, scope)))
                ) ? proofClient : undefined}
                projectId={selectedProject.id}
                taskId={selectedTaskId}
                permissions={permissions}
                currentAccountId={session.account.id}
                onBack={() => setSelectedTaskId(undefined)}
                onSelectTask={setSelectedTaskId}
                onDeleted={() => {
                  setSelectedTaskId(undefined);
                  setNotice({ key: "task.deleted" });
                  void queryClient.invalidateQueries({ queryKey: queryKeys.board(selectedProject.id) });
                }}
                onOpenModule={onOpenModule}
              />
            ) : selectedProject ? (
              <>
                <TabsContent value="board" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <BoardView
                    key={teamFilter.dataScope}
                    teamFilter={teamFilter}
                    currentAccountId={session.account.id}
                    api={api}
                    projectId={selectedProject.id}
                    permissions={permissions}
                    initialLocation={boardLocation?.scope === teamFilter.dataScope ? boardLocation : undefined}
                    onSelectTask={(taskId, location) => {
                      setBoardLocation({ ...location, scope: teamFilter.dataScope });
                      setSelectedTaskId(taskId);
                    }}
                  />
                </TabsContent>
                <TabsContent value="knowledge" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <KnowledgePanel
                    api={api}
                    projectId={selectedProject.id}
                    permissions={permissions}
                    currentAccountId={session.account.id}
                  />
                </TabsContent>
                <TabsContent value="runs" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <RunsPanel
                    key={selectedProject.id}
                    api={api}
                    projectId={selectedProject.id}
                    permissions={permissions}
                    onSelectTask={(taskId) => setSelectedTaskId(taskId)}
                  />
                </TabsContent>
                <TabsContent value="autonomy" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <AutonomyPanel
                    api={api}
                    projectId={selectedProject.id}
                    reviewPolicy={selectedProject.review_policy}
                    permissions={permissions}
                    onSelectTask={(taskId) => setSelectedTaskId(taskId)}
                  />
                </TabsContent>
                <TabsContent value="audits" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <AuditsPanel
                    api={api}
                    projectId={selectedProject.id}
                    permissions={permissions}
                    onSelectTask={(taskId) => setSelectedTaskId(taskId)}
                  />
                </TabsContent>
                <TabsContent value="environments" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  {permissions.canReadEnvironments && <EnvironmentsPanel
                    key={selectedProject.id}
                    api={api}
                    projectId={selectedProject.id}
                    currentAccountId={session.account.id}
                    permissions={permissions}
                  />}
                </TabsContent>
                <TabsContent value="metrics" className="flex min-h-0 min-w-0 flex-1 flex-col outline-none">
                  <MetricsPanel
                    key={teamFilter.dataScope}
                    teamFilter={teamFilter}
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
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-repository-url">
              {t("hub.projects.repositoryUrl")}
              <Input
                id="hub-new-project-repository-url"
                value={newRepositoryUrl}
                onChange={(event) => setNewRepositoryUrl(event.target.value)}
              />
            </label>
            <div className="grid gap-2 sm:grid-cols-2">
              <label
                className="grid gap-1 text-xs text-secondary"
                htmlFor="hub-new-project-default-branch"
              >
                {t("hub.projects.defaultBranch")}
                <Input
                  id="hub-new-project-default-branch"
                  value={newDefaultBranch}
                  onChange={(event) => setNewDefaultBranch(event.target.value)}
                />
              </label>
              <label
                className="grid gap-1 text-xs text-secondary"
                htmlFor="hub-new-project-review-policy"
              >
                {t("hub.projects.reviewPolicy")}
                <Select
                  id="hub-new-project-review-policy"
                  value={newReviewPolicy}
                  onChange={(event) =>
                    setNewReviewPolicy(
                      event.target.value === "full_autonomy" ? "full_autonomy" : "human_approval",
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
            <label className="grid gap-1 text-xs text-secondary" htmlFor="hub-new-project-verify-command">
              {t("hub.projects.verifyCommand")}
              <Input
                id="hub-new-project-verify-command"
                value={newVerifyCommand}
                onChange={(event) => setNewVerifyCommand(event.target.value)}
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

      <ProjectSettingsDialog
        api={api}
        project={selectedProject ?? null}
        session={session}
        open={!!settingsProject && settingsProject === selectedProjectId}
        initialTab={settingsTab}
        onOpenChange={(open) => {
          setSettingsProject(open ? selectedProjectId : undefined);
          if (!open) setRosterRefreshKey((key) => key + 1);
        }}
        onDeleted={(deletedId) => {
          setSettingsProject(undefined);
          setSelectedTaskId(undefined);
          if (!selectionControlled && selectedProjectId === deletedId) {
            const next = projects.find((project) => project.id !== deletedId);
            setInternalSelectedProjectId(next?.id);
          }
          setNotice({ key: "hub.projects.deleted" });
        }}
      />
    </div>
    </TeamAccess.Provider>
  );
}
