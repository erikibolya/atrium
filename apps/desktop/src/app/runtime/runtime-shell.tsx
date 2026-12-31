import * as React from "react";
import { version as desktopVersion } from "../../../package.json";
import { useQuery, type QueryClient } from "@tanstack/react-query";
import {
  ExternalLink,
  Layers,
  Plus,
  Search,
  Settings,
  X,
} from "lucide-react";
import {
  ActivityRail,
  AppShell,
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  CommandPalette,
  CommandPaletteFooter,
  CommandPaletteGroup,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  CommandPaletteSeparator,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  StatusBar,
  StatusBarItem,
  TitleBar,
  TooltipProvider,
  cn,
  useTheme,
  useToast,
  type StatusTone,
} from "@atrium/ui";

import { createApiClient, type BoardSnapshot } from "../../lib/api/client";
import { toAtriumApiError } from "../../lib/api/errors";
import { createModelDefaultsApi } from "../../lib/models/model-defaults";
import {
  createWatchedCaptureStorage,
  deriveActivityBadges,
  formatActivityBadgeLabel,
  normalizeDesignActivity,
  type ActivityTranslate,
} from "../../lib/activity";
import { useAuth } from "../../lib/auth/AuthContext";
import { normalizeDeepLinkAction } from "../../lib/auth/validation";
import { createBridgeSseTransport } from "../../lib/events/transport";
import { RealtimeStreamClient, type ConnectionState } from "../../lib/events/client";
import { forgetProject, forgetProjectData, queryKeys, RealtimeQueryBridge, refreshAccess } from "../../lib/events/reconcile";
import { useProjectAttention } from "../../modules/hub/taskData";
import { useTeamFilter, WorkspaceTeamFilter } from "../../modules/hub/TeamFilter";
import { projectSnapshotPending } from "../../lib/events/projects";
import { isStudioEvent, type EventEnvelope } from "../../lib/events/types";
import { translate, useI18n, type Locale } from "../../lib/i18n";
import { createHttpNotificationsAdapter } from "../../lib/notifications/adapter";
import { NotificationDelivery } from "../../lib/notifications/delivery";
import { NotificationsStore } from "../../lib/notifications/store";
import { createTrayBadgeSyncer } from "../../lib/notifications/tray";
import type { NotificationsSnapshot, NotificationView } from "../../lib/notifications/types";
import { SETTINGS_EVENTS } from "../../lib/runtime/types";
import type {
  AccountScope,
  AuthSessionView,
  DeepLinkAction,
  DesktopRuntime,
  NotificationPreferences,
} from "../../lib/runtime/types";
import { useSettings } from "../../lib/settings/SettingsContext";
import type {
  BriefDesignStudyRequest,
  BriefDesignStudyResult,
  BriefNavigationTarget,
} from "../../modules/brief";
import type {
  CaptureCreateDesignStudyRequest,
  CaptureDesignStudyResult,
  CaptureNavigationLock,
  CaptureProjectOption,
  CaptureRuntimeContext,
  CaptureDraftSummary,
} from "../../modules/capture";
import { createCaptureDesignStudy } from "../../modules/capture/design-study";
import {
  PairingConnection,
  createDesktopPairingClient,
} from "../../modules/capture/connection";
import {
  HubI18nProvider,
  ArchiveWarning,
  useActiveRuns,
  useHubProjects,
  useHubSession,
  ProjectSettingsDialog,
  createHubApi,
  derivePermissions,
  type HubModuleProps,
  type ProjectView,
  type SessionView,
} from "../../modules/hub";
import type {
  StudioBriefNavigationTarget,
  StudioProjectView,
  StudioRealtimeEvent,
  StudioSessionView,
} from "../../modules/studio";
import { createStudioApi } from "../../modules/studio/api";
import {
  designStudyDeepLink,
  normalizeBriefSelectionState,
} from "../../lib/deep-links";
import { MODULES, moduleForLabel, moduleForWindowLabel } from "../modules";
import type { ModuleId } from "../mock-data";
import type { WindowLabel } from "../window";
import {
  briefConnectionState,
  captureConnectionState,
  createCaptureDefaultsForRuntime,
  createHubBridgeTransport,
  createStudioBridgeTransport,
} from "./module-clients";
import { CreateProjectDialog } from "./create-project-dialog";
import { ModuleErrorBoundary } from "./module-error-boundary";
import { NotificationBell, NotificationCenter } from "./notification-center";
import { useWorkerSignIns, WorkerSignIn } from "./worker-sign-in";
import { ProjectSwitcher } from "./project-switcher";
import { RuntimeHub } from "./runtime-hub";
import { SettingsDialog } from "./settings-dialog";
import { useDesktopUpdates } from "./desktop-updates";
import { deferredView } from "./deferred-view";

const BriefModule = deferredView(() => import("./brief-view").then(m => m.BriefView));
const CaptureModule = deferredView(() => import("../../modules/capture/CaptureModule").then(m => m.CaptureModule));
const StudioModule = deferredView(() => import("./studio-view").then(m => m.StudioView));

const systemNow = () => new Date();
const defaultPreferences: NotificationPreferences = {
  enabled: false,
  muted: false,
  do_not_disturb: false,
  quiet_hours_enabled: false,
  quiet_hours_start: "22:00",
  quiet_hours_end: "07:00",
};

type AccountSnapshot = {
  request: ReturnType<NotificationsStore["beginSnapshot"]>;
  data: NotificationsSnapshot;
};

export interface RuntimeShellProps {
  subscribeLink: (handler: (link: DeepLinkAction) => void) => () => void;
  initialBrief?: BriefNavigationTarget;
  initialStudio?: ReturnType<typeof import("../../modules/studio").parseStudioRouteParams>;
  owner: AccountScope;
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
  queryClient: QueryClient;
  cleanupRef: React.MutableRefObject<() => void>;
}

const CONNECTION_TONE: Record<ConnectionState, StatusTone> = {
  idle: "neutral",
  connecting: "info",
  live: "success",
  reconnecting: "warning",
  offline: "danger",
  revoked: "danger",
  error: "danger",
  closed: "neutral",
};

function activeRunStatusKey(
  status: string,
): "shell.runStatus.starting" | "shell.runStatus.running" | "shell.runStatus.waiting_for_approval" {
  if (status === "starting") return "shell.runStatus.starting";
  if (status === "waiting_for_approval") return "shell.runStatus.waiting_for_approval";
  return "shell.runStatus.running";
}

function connectionKey(state: ConnectionState): string {
  switch (state) {
    case "live":
      return "connection.live";
    case "connecting":
      return "shell.status.connecting";
    case "reconnecting":
      return "connection.reconnecting";
    case "offline":
      return "connection.offline";
    case "revoked":
      return "shell.status.updatesRestricted";
    case "error":
      return "connection.error";
    default:
      return "connection.idle";
  }
}

export function combineConnectionState(
  account: ConnectionState,
  project: ConnectionState,
): ConnectionState {
  const states = [account, project];
  if (states.includes("revoked")) return "revoked";
  if (states.includes("offline")) return "offline";
  if (states.includes("reconnecting")) return "reconnecting";
  if (states.includes("connecting")) return "connecting";
  if (states.includes("error")) return "error";
  if (account === "live" && (project === "live" || project === "idle" || project === "closed")) {
    return "live";
  }
  if (account === "idle" || account === "closed") return "idle";
  return account;
}

function isNotificationEvent(event: EventEnvelope): boolean {
  return event.type.startsWith("notification.");
}

function connectionDotClass(state: ConnectionState): string {
  switch (state) {
    case "live":
      return "bg-success";
    case "connecting":
    case "reconnecting":
      return "bg-warning";
    case "offline":
    case "revoked":
    case "error":
      return "bg-danger";
    default:
      return "bg-muted";
  }
}

/** Maps the P6-01 auth session view to the Studio module's preloaded session context. */
export function toStudioSession(session: AuthSessionView | null): StudioSessionView | null {
  if (!session) return null;
  const globalRole =
    session.account.global_role === "owner" || session.account.global_role === "admin"
      ? session.account.global_role
      : "member";
  const principalKind =
    session.principal.kind === "session" ||
    session.principal.kind === "pat" ||
    session.principal.kind === "agent_token"
      ? session.principal.kind
      : "session";
  const projectRole = (role: string | null | undefined) =>
    role === "manager" || role === "member" || role === "viewer" || role === "tester"
      ? role
      : undefined;
  return {
    account: {
      id: session.account.id,
      email: session.account.email,
      display_name: session.account.display_name,
      global_role: globalRole,
      status: session.account.status === "disabled" ? "disabled" : "active",
      ...(typeof session.account.revision === "number"
        ? { revision: session.account.revision }
        : {}),
    },
    principal: {
      kind: principalKind,
      ...(session.principal.account_id ? { account_id: session.principal.account_id } : {}),
      ...(session.principal.global_role === "owner" ||
      session.principal.global_role === "admin" ||
      session.principal.global_role === "member"
        ? { global_role: session.principal.global_role }
        : {}),
      scopes: Array.isArray(session.principal.scopes) ? [...session.principal.scopes] : [],
      project_ids: Array.isArray(session.principal.project_ids)
        ? [...session.principal.project_ids]
        : [],
      read_only: Boolean(session.principal.read_only),
    },
    available_projects: (session.available_projects ?? []).map((project) => {
      const role = projectRole(project.role);
      return {
        id: project.id,
        name: project.name,
        slug: project.slug,
        status: project.status === "archived" ? "archived" : "active",
        ...(role ? { role } : {}),
      };
    }),
    ...(session.server_time ? { server_time: session.server_time } : {}),
  };
}

export function toStudioProjects(projects: readonly ProjectView[]): StudioProjectView[] {
  return projects.map((project) => ({
    id: project.id,
    name: project.name,
    ...(typeof project.slug === "string" ? { slug: project.slug } : {}),
    ...(typeof project.description === "string" ? { description: project.description } : {}),
    status: project.status === "archived" ? "archived" : "active",
    ...(typeof project.default_branch === "string"
      ? { default_branch: project.default_branch }
      : {}),
    ...(typeof project.revision === "number" ? { revision: project.revision } : {}),
  }));
}

export function toCaptureProjects(projects: readonly ProjectView[]): CaptureProjectOption[] {
  return projects.map((project) => ({
    id: project.id,
    name: project.name,
    ...(typeof project.slug === "string" ? { slug: project.slug } : {}),
    archived: project.status === "archived",
  }));
}

function connectionPill(
  connection: ConnectionState,
  label: string,
  locale: Locale,
): React.ReactNode {
  return (
    <span
      role="status"
      data-connection-state={connection}
      lang={locale}
      className="inline-flex h-6 items-center gap-1 rounded-full border border-default bg-panel-raised px-2 text-[11px] text-secondary"
    >
      <span
        aria-hidden="true"
        className={`size-1.5 rounded-full ${connectionDotClass(connection)}`}
      />
      {label}
    </span>
  );
}

/** Keep module names visible when the window has room. Only a user action persists a choice. */
function useWideWorkspace() {
  const query = React.useMemo(() => window.matchMedia?.("(min-width: 80rem)"), []);
  const [wide, setWide] = React.useState(query?.matches ?? false);
  React.useEffect(() => {
    if (!query) return;
    const resize = () => setWide(query.matches);
    query.addEventListener("change", resize);
    resize();
    return () => query.removeEventListener("change", resize);
  }, [query]);
  return wide;
}

export function RuntimeShell({
  subscribeLink,
  initialBrief,
  initialStudio,
  owner,
  windowLabel,
  runtime,
  queryClient,
  cleanupRef,
}: RuntimeShellProps) {
  const auth = useAuth();
  const wideWorkspace = useWideWorkspace();
  const { t, locale, formatNumber } = useI18n();
  const { builtInThemes, setPreference } = useTheme();
  const { settings } = useSettings();
  const { toast } = useToast();
  const now = runtime.now ?? systemNow;

  const { profileId, accountId } = owner;
  const localeRef = React.useRef(locale);
  localeRef.current = locale;
  const toastRef = React.useRef(toast);
  toastRef.current = toast;
  const markRevokedRef = React.useRef(auth.markRevoked);
  markRevokedRef.current = auth.markRevoked;
  // A scoped token can read a workspace without permission to subscribe to
  // every stream. A forbidden feed stops independently of the login.
  const onStreamRevoked = React.useCallback((error: { status: number | null; code: string }) => {
    if (error.status !== 403 && error.code !== "forbidden" && error.code !== "insufficient_scope") {
      markRevokedRef.current(error.code);
    }
  }, []);

  const apiClient = React.useMemo(
    () => createApiClient(runtime.native, () => owner.profileId, owner),
    [runtime.native, owner],
  );
  const hubApi = React.useMemo(() => createHubApi(createHubBridgeTransport(apiClient)), [apiClient]);
  const access = useHubSession(hubApi, auth.session as SessionView | null);
  const shellSession = access.data ?? null;
  React.useEffect(() => {
    if (access.error && toAtriumApiError(access.error).status === 401) {
      markRevokedRef.current("session_expired");
    }
  }, [access.error]);
  const modelDefaultsApi = React.useMemo(
    () => createModelDefaultsApi(apiClient),
    [apiClient],
  );
  const studioApi = React.useMemo(
    () => createStudioApi(createStudioBridgeTransport(apiClient)),
    [apiClient],
  );
  const pairingClient = React.useMemo(
    () => createDesktopPairingClient(apiClient),
    [apiClient],
  );
  const captureBaseDefaults = React.useMemo(
    () => createCaptureDefaultsForRuntime(runtime, owner),
    [runtime, owner],
  );
  const watchedCaptureStorage = React.useMemo(
    () => createWatchedCaptureStorage(captureBaseDefaults.storage),
    [captureBaseDefaults.storage],
  );
  const captureDefaults = React.useMemo(
    () => ({ ...captureBaseDefaults, storage: watchedCaptureStorage.storage }),
    [captureBaseDefaults, watchedCaptureStorage],
  );
  const [studioTarget, setStudioTarget] = React.useState(initialStudio ?? {});
  const [briefTarget, setBriefTarget] = React.useState<BriefNavigationTarget>(initialBrief ?? {});
  const [linkGeneration, reopenLink] = React.useReducer((value: number) => value + 1, 0);
  const designEventListenersRef = React.useRef(
    new Set<(event: StudioRealtimeEvent) => void>(),
  );
  const subscribeDesignEvents = React.useCallback(
    (listener: (event: StudioRealtimeEvent) => void) => {
      designEventListenersRef.current.add(listener);
      return () => {
        designEventListenersRef.current.delete(listener);
      };
    },
    [],
  );
  const dispatchDesignEvent = React.useCallback((event: EventEnvelope) => {
    if (!isStudioEvent(event.type) && event.type !== "task.status_changed") return;
    const studioEvent: StudioRealtimeEvent = {
      id: event.id,
      type: event.type,
      project_id: event.project_id,
      occurred_at: event.occurred_at,
      ...(event.resource ? { resource: event.resource } : {}),
      payload: event.payload,
    };
    for (const listener of [...designEventListenersRef.current]) {
      try {
        listener(studioEvent);
      } catch {
        // A listener failure must never break realtime reconciliation.
      }
    }
  }, []);

  const notificationsStore = React.useMemo(
    () => new NotificationsStore(createHttpNotificationsAdapter(apiClient), now),
    [apiClient, now],
  );
  const preferencesRef = React.useRef(settings.notifications);
  preferencesRef.current = settings.notifications;
  const delivery = React.useMemo(
    () =>
      new NotificationDelivery({
        store: notificationsStore,
        getPreferences: () => preferencesRef.current,
        native: runtime.native,
        translate: (key, params) => translate(localeRef.current, key, params),
        now,
        onFallback: (item: NotificationView) => {
          toastRef.current({
            title: item.title,
            description: item.summary || item.kind,
            variant: "info",
          });
        },
      }),
    [notificationsStore, runtime.native, now],
  );
  const traySyncer = React.useMemo(
    () => createTrayBadgeSyncer(runtime.native),
    [runtime.native],
  );
  // The account feed is independent of the selected project. Only the shared
  // needs-attention query below owns the project projection and its cache.
  const fetchNotifications = React.useCallback(async () => {
    const request = notificationsStore.beginSnapshot(true);
    try {
      const { snapshot: data, streamSeq } = await apiClient.listNotificationsSnapshot();
      return { snapshot: { request, data }, asOfSeq: streamSeq };
    } catch (error) {
      request.fail(error);
      throw error;
    }
  }, [apiClient, notificationsStore]);
  const applyNotifications = React.useCallback(({ request, data }: AccountSnapshot) => {
    if (request.apply(data)) delivery.markSnapshotLoaded(data.items.map(item => item.id));
  }, [delivery]);
  const reloadNotifications = React.useCallback(() => {
    void fetchNotifications().then(({ snapshot }) => applyNotifications(snapshot), () => {
      // The current request publishes its own error and retry state.
    });
  }, [fetchNotifications, applyNotifications]);
  const queryBridge = React.useMemo(
    () =>
      new RealtimeQueryBridge(queryClient, {
        accountId,
        onMembershipRemoved: (projectId) => {
          toastRef.current({
            title: t("shell.project.none"),
            description: projectId,
            variant: "warning",
          });
        },
      }),
    [queryClient, t, accountId],
  );

  const [notificationsState, setNotificationsState] = React.useState(
    notificationsStore.getState(),
  );
  React.useEffect(
    () => notificationsStore.subscribe(setNotificationsState),
    [notificationsStore],
  );
  const [accountConnection, setAccountConnection] = React.useState<ConnectionState>("idle");
  const [projectConnection, setProjectConnection] = React.useState<ConnectionState>("idle");
  const accountClientRef = React.useRef<RealtimeStreamClient<AccountSnapshot> | null>(null);
  const projectClientRef = React.useRef<RealtimeStreamClient<BoardSnapshot> | null>(null);

  const [selectedProjectId, setSelectedProjectId] = React.useState<string | null>(null);
  const selectedProjectRef = React.useRef<string | null>(selectedProjectId);
  selectedProjectRef.current = selectedProjectId;
  const selectProject = React.useCallback((projectId: string | null) => {
    const changed = selectedProjectRef.current !== projectId;
    const initial = selectedProjectRef.current === null;
    setSelectedProjectId(projectId);
    if (changed) {
      setBriefTarget(previous => {
        if (!Object.keys(previous).length || previous.projectId === projectId) return previous;
        // A missing project must not open another project's primary document automatically.
        return initial && projectId ? { projectId } : {};
      });
      setStudioTarget((previous) => (!Object.keys(previous).length || previous.projectId === projectId ? previous : {}));
    }
  }, []);
  const profile = auth.profile ?? undefined;
  const [activeModule, setActiveModule] = React.useState<ModuleId>(
    () => moduleForWindowLabel(windowLabel).id,
  );
  const recoveryOwner = JSON.stringify([profileId, owner.serverUrl, accountId]);
  const signInOwner = recoveryOwner && shellSession?.account.global_role === "owner" &&
    shellSession.principal.kind === "session" && !shellSession.principal.read_only
    ? JSON.stringify([recoveryOwner, auth.session?.session_id])
    : undefined;
  const signIns = useWorkerSignIns(apiClient, signInOwner);
  const [connectedWorker, setConnectedWorker] = React.useState<string>();
  const unreadCount = notificationsState.unreadCount + signIns.count;
  const densityKey = ["desktop-density", profileId, accountId] as const;
  const density = useQuery({
    queryKey: densityKey,
    enabled: Boolean(profileId && accountId && activeModule !== "hub"),
    queryFn: async () => (await hubApi.getPreferences()).preferences.density,
    staleTime: 60_000,
    retry: false,
  });
  React.useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.density = density.data ?? "comfortable";
    return () => { delete root.dataset.density; };
  }, [density.data]);
  const projectsQuery = useHubProjects(hubApi);
  const teamFilter = useTeamFilter(
    hubApi, access.error || projectsQuery.error ? null : shellSession, selectedProjectId ?? undefined,
    activeModule === "hub",
  );
  const attentionQuery = useProjectAttention(hubApi, profileId ? selectedProjectId : null, teamFilter.dataScope);
  // The account feed may include other projects. Share the selected project's
  // projection directly across the rail, tray, status bar and notification center.
  const attention = selectedProjectId && !attentionQuery.isError ? attentionQuery.data : undefined;
  const attentionCount = attention?.count ?? 0;
  React.useLayoutEffect(() => {
    void traySyncer.sync(unreadCount, attentionCount);
  }, [traySyncer, unreadCount, attentionCount]);
  const activeRunsQuery = useActiveRuns(hubApi, profileId ? selectedProjectId : null);
  const activeRuns = activeRunsQuery.isSuccess ? activeRunsQuery.data.items : [];
  const leadActiveRun = activeRuns[0];
  const designActivityQuery = useQuery({
    queryKey: queryKeys.designActivity(selectedProjectId ?? "none"),
    queryFn: async () => {
      if (!selectedProjectId) return null;
      const activity = await studioApi.getActivity(selectedProjectId);
      return normalizeDesignActivity(activity, selectedProjectId);
    },
    enabled: Boolean(profileId && selectedProjectId),
  });
  const designActivity =
    selectedProjectId &&
    !designActivityQuery.isError &&
    designActivityQuery.data?.project_id === selectedProjectId
      ? designActivityQuery.data
      : null;

  const [captureDrafts, setCaptureDrafts] = React.useState<CaptureDraftSummary[]>([]);
  const captureRefreshSeq = React.useRef(0);
  React.useEffect(() => {
    if (!profileId) {
      setCaptureDrafts([]);
      return undefined;
    }
    let disposed = false;
    const refresh = async () => {
      const seq = ++captureRefreshSeq.current;
      try {
        const drafts = await watchedCaptureStorage.storage.list();
        if (!disposed && seq === captureRefreshSeq.current) setCaptureDrafts(drafts);
      } catch {
        if (!disposed && seq === captureRefreshSeq.current) setCaptureDrafts([]);
      }
    };
    setCaptureDrafts([]);
    void refresh();
    const unsubscribe = watchedCaptureStorage.subscribe(() => {
      void refresh();
    });
    if (typeof window !== "undefined") window.addEventListener("focus", refresh);
    return () => {
      disposed = true;
      unsubscribe();
      if (typeof window !== "undefined") window.removeEventListener("focus", refresh);
    };
  }, [profileId, watchedCaptureStorage]);

  const [hubTaskId, setHubTaskId] = React.useState<string | null>(null);
  const dirtyRef = React.useRef(false);
  const { setDraftDirty, isRestarting } = useDesktopUpdates();
  const discardRecoveryRef = React.useRef<(() => void) | null>(null);
  const onDirtyChange = React.useCallback((dirty: boolean) => {
    dirtyRef.current = dirty;
    setDraftDirty(dirty);
  }, [setDraftDirty]);
  const [pendingNavigation, setPendingNavigation] = React.useState<(() => void) | null>(null);
  const captureLock = React.useRef<CaptureNavigationLock>(null);
  const onCaptureLockChange = React.useCallback((lock: CaptureNavigationLock) => {
    captureLock.current = lock;
  }, []);
  const captureIsBusy = React.useCallback(() => {
    if (!captureLock.current) return false;
    const message = captureLock.current === "recording" ? "shell.toast.finishRecording" : "shell.toast.waitForCapture";
    toastRef.current({ title: translate(localeRef.current, message), variant: "warning" });
    return true;
  }, []);
  // Capture owns a local draft independent of the shell project. Remount only on discard.
  const [captureGeneration, resetCapture] = React.useReducer((value: number) => value + 1, 0);
  const navigate = React.useCallback((apply: () => void) => {
    if (captureIsBusy()) return;
    if (dirtyRef.current) {
      setPendingNavigation((current) => current ?? apply);
    } else {
      apply();
    }
  }, [captureIsBusy]);
  const signOut = (revoke: boolean) => navigate(() => void auth.logout(revoke));
  React.useLayoutEffect(() => {
    onDirtyChange(false);
    setPendingNavigation(null);
    return () => setDraftDirty(false);
  }, [activeModule, onDirtyChange, setDraftDirty]);
  const [commandOpen, setCommandOpen] = React.useState(false);
  const [settingsOpen, setSettingsOpen] = React.useState(false);
  const [projectSettings, setProjectSettings] = React.useState<"general" | "designer" | null>(null);
  const [createProjectOpen, setCreateProjectOpen] = React.useState(false);
  const [notificationsOpen, setNotificationsOpen] = React.useState(false);
  React.useEffect(() => setConnectedWorker(undefined), [notificationsOpen, signInOwner]);
  const [permissionState, setPermissionState] = React.useState("unavailable");

  // Shared project list (active + archived) with HubModule/RuntimeHub.
  const projects = projectsQuery.data ?? [];
  const previousVisibility = React.useRef({ session: shellSession, projects: projectsQuery.data });
  React.useLayoutEffect(() => {
    const previous = previousVisibility.current;
    previousVisibility.current = { session: shellSession, projects: projectsQuery.data };
    const removed = new Set<string>();
    if (previous.projects && projectsQuery.data) {
      const visible = new Set(projectsQuery.data.map(project => project.id));
      for (const project of previous.projects) if (!visible.has(project.id)) removed.add(project.id);
    }
    if (previous.session && shellSession) {
      const allowed = new Set(shellSession.available_projects.map(project => project.id));
      for (const { id } of previous.session.available_projects) if (!allowed.has(id)) removed.add(id);
      if (shellSession.principal.kind === "pat") {
        const grants = new Set(shellSession.principal.project_ids);
        for (const id of previous.session.principal.project_ids) if (!grants.has(id)) removed.add(id);
      }
    }
    if (!removed.size) return;
    // A project may disappear without a final event. Invalidate pending REST
    // and stream responses before fetching the new account-wide count.
    for (const id of removed) {
      if (projectsQuery.data?.some(row => row.id === id)) forgetProject(queryClient, id);
      else forgetProjectData(queryClient, id);
    }
    notificationsStore.clear();
    reloadNotifications();
    if (selectedProjectId && !removed.has(selectedProjectId)) {
      void queryClient.invalidateQueries({queryKey: queryKeys.needsAttention(selectedProjectId)});
    }
  }, [shellSession, projectsQuery.data, selectedProjectId, queryClient, notificationsStore, reloadNotifications]);
  const projectsRef = React.useRef(projectsQuery.data);
  projectsRef.current = projectsQuery.data;
  const pendingLink = React.useRef<(() => void) | null>(null);
  const defaultProject = projects.find(project => project.status !== "archived") ?? projects[0];
  const studioStudyId = selectedProjectId === (studioTarget.projectId ?? defaultProject?.id)
    ? studioTarget.studyId : undefined;
  const selectedProject =
    projects.find((project) => project.id === selectedProjectId) ?? null;
  const briefProject = React.useMemo(
    () => selectedProject ? { id: selectedProject.id, name: selectedProject.name } : null,
    [selectedProject],
  );
  const shellPermissions = React.useMemo(
    () => derivePermissions(shellSession, selectedProject),
    [shellSession, selectedProject],
  );

  // Keep one valid project selected across shell top dropdown, Hub left list, Hub select,
  // Capture and Brief.
  React.useEffect(() => {
    setProjectSettings(null);
  }, [selectedProjectId]);

  React.useEffect(() => {
    if (projectsQuery.isPending) return;
    if (pendingLink.current && projectsQuery.data) {
      const open = pendingLink.current;
      pendingLink.current = null;
      navigate(open);
      return;
    }
    if (selectedProjectId && projects.some((project) => project.id === selectedProjectId)) {
      return;
    }
    if (projects.length === 0) {
      if (selectedProjectId !== null) {
        selectProject(null);
        setHubTaskId(null);
      }
      return;
    }
    const next =
      (!selectedProjectId
        ? projects.find(project => project.id === (briefTarget.projectId ?? studioTarget.projectId))
        : undefined) ??
      defaultProject;
    if (next && next.id !== selectedProjectId) {
      selectProject(next.id);
      setHubTaskId(null);
    }
  }, [projects, projectsQuery.data, projectsQuery.isPending, selectedProjectId, briefTarget.projectId, studioTarget.projectId, defaultProject, selectProject, navigate]);

  React.useEffect(() => {
    document.title = activeModule === "hub" ? "Atrium" : moduleForLabel(activeModule).productName;
  }, [activeModule]);

  React.useEffect(() => {
    let active = true;
    runtime.native
      .notificationPermission()
      .then((state) => {
        if (active) setPermissionState(state);
      })
      .catch(() => {
        if (active) setPermissionState("unavailable");
      });
    return () => {
      active = false;
    };
  }, [runtime.native, settingsOpen]);

  // The server closes streams when their visibility changes. A deleted project
  // or revoked membership cannot send a final project event to the old reader.
  const recheckWorkspace = React.useCallback(() => {
    refreshAccess(queryClient);
    void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
  }, [queryClient]);

  // Account stream: notifications + loop alerts from `/api/v1/me/events` (fallback `/api/v1/events`).
  React.useEffect(() => {
    if (!profileId) return undefined;
    let disconnected = false;
    const client = new RealtimeStreamClient<AccountSnapshot>({
      streamKey: "account",
      profileId,
      path: "/api/v1/me/events",
      fallbackPath: "/api/v1/events",
      transport: createBridgeSseTransport(runtime.native, owner),
      snapshot: { fetch: fetchNotifications, apply: applyNotifications },
      onEvent: (event) => {
        if (isNotificationEvent(event)) {
          if (
            typeof event.payload.needs_attention_count === "number" &&
            Number.isFinite(event.payload.needs_attention_count)
          ) {
            void queryClient.invalidateQueries({
              queryKey: queryKeys.needsAttention(selectedProjectRef.current ?? undefined),
            });
          }
          const hasInlineNotification =
            event.payload.notification !== null &&
            typeof event.payload.notification === "object";
          if (event.type === "notification.created" && !hasInlineNotification) {
            // Server `notification.created` payload carries ids/kind only; refresh the
            // authoritative notification snapshot so the center shows the real row.
            reloadNotifications();
          }
          void delivery.handleRealtimeEvent(event);
        } else {
          queryBridge.apply(event);
          dispatchDesignEvent(event);
        }
      },
      onStateChange: state => {
        setAccountConnection(state);
        if (state === "reconnecting" || state === "offline") {
          disconnected = true;
          recheckWorkspace();
        } else if (disconnected && state === "live") {
          disconnected = false;
          recheckWorkspace();
          reloadNotifications();
        }
      },
      onRevoked: onStreamRevoked,
    });
    accountClientRef.current = client;
    client.start();
    return () => {
      client.stop();
      if (accountClientRef.current === client) accountClientRef.current = null;
      setAccountConnection("idle");
    };
  }, [
    fetchNotifications,
    applyNotifications,
    reloadNotifications,
    delivery,
    dispatchDesignEvent,
    onStreamRevoked,
    owner,
    profileId,
    queryBridge,
    queryClient,
    recheckWorkspace,
    runtime.native,
  ]);

  // Project stream when a project is selected; snapshot is the board snapshot with stream seq.
  React.useEffect(() => {
    if (!profileId || !selectedProjectId) {
      setProjectConnection("idle");
      return undefined;
    }
    const projectId = selectedProjectId;
    let disconnected = false;
    const boardPath = `/api/v1/projects/${encodeURIComponent(projectId)}/board`;
    const client = new RealtimeStreamClient<BoardSnapshot>({
      streamKey: `project:${projectId}`,
      profileId,
      path: `/api/v1/projects/${encodeURIComponent(projectId)}/events`,
      transport: createBridgeSseTransport(runtime.native, owner),
      snapshot: {
        fetch: async () => {
          const response = await apiClient.raw("GET", boardPath);
          let data: BoardSnapshot;
          try {
            data = JSON.parse(response.body) as BoardSnapshot;
          } catch {
            throw new Error("invalid_server_response");
          }
          if (data?.project_id !== projectId) throw new Error("invalid_server_response");
          const asOfSeq =
            response.stream_seq ?? (typeof data.as_of_seq === "number" ? data.as_of_seq : null);
          return { snapshot: data, asOfSeq };
        },
        apply: (snapshot) => {
          // The stream only needs the watermark. Filtered board queries
          // validate and retain their own cards, including recent deletions.
          queryClient.setQueryData(queryKeys.board(projectId), {
            project_id: projectId, revision: snapshot.revision, as_of_seq: snapshot.as_of_seq,
          });
          // Recovery refreshes every affected view when the feed is live.
          if (disconnected) return;
          void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
          void queryClient.invalidateQueries({ queryKey: queryKeys.needsAttention(projectId) });
          void queryClient.invalidateQueries({ queryKey: queryKeys.designActivity(projectId) });
        },
      },
      onEvent: (event) => {
        queryBridge.apply(event);
        dispatchDesignEvent(event);
      },
      onStateChange: state => {
        setProjectConnection(state);
        if (state === "reconnecting" || state === "offline" || state === "revoked") {
          disconnected = true;
          recheckWorkspace();
        } else if (disconnected && state === "live") {
          disconnected = false;
          recheckWorkspace();
          queryBridge.resyncProject(projectId);
        }
      },
      onRevoked: onStreamRevoked,
    });
    projectClientRef.current = client;
    client.start();
    return () => {
      client.stop();
      if (projectClientRef.current === client) projectClientRef.current = null;
      setProjectConnection("idle");
    };
  }, [
    apiClient,
    dispatchDesignEvent,
    onStreamRevoked,
    owner,
    profileId,
    queryBridge,
    queryClient,
    recheckWorkspace,
    runtime.native,
    selectedProjectId,
  ]);

  // Cleanup hook for logout/revocation/profile switch (called via AuthProvider onAuthCleared).
  React.useEffect(() => {
    cleanupRef.current = () => {
      accountClientRef.current?.stop();
      projectClientRef.current?.stop();
      queryBridge.clearAll();
      notificationsStore.clear();
      delivery.reset();
      void traySyncer.clear();
      void runtime.native.eventsCloseAll(owner).catch(() => undefined);
    };
    return () => {
      cleanupRef.current = () => undefined;
    };
  }, [cleanupRef, delivery, notificationsStore, owner, queryBridge, runtime.native, traySyncer]);

  // Tray and global shortcut reuse the Capture window. Keep an existing
  // editor mounted; only a module switch goes through the discard guard.
  React.useEffect(() => {
    if (windowLabel !== "capture" || activeModule === "capture") return;
    let active = true;
    const subscription = runtime.native.onEvent(SETTINGS_EVENTS.activateCapture, () => {
      if (!active || isRestarting()) return;
      navigate(() => {
        if (active && !isRestarting()) setActiveModule("capture");
      });
    }).catch(() => undefined);
    return () => {
      active = false;
      void subscription.then(stop => stop?.());
    };
  }, [windowLabel, activeModule, runtime.native, isRestarting, navigate]);

  // Deep links require an authenticated workspace. Updates also work before sign-in.
  React.useLayoutEffect(() => {
    return subscribeLink(payload => {
      // The OS may have queued the event before native preparation froze new windows.
      if (isRestarting()) return;
      const action = normalizeDeepLinkAction(payload);
      if (!action) return;
      if (action.window !== windowLabel) {
        void runtime.native.windowOpen(action.window).catch(() => undefined);
        return;
      }
      const target = moduleForWindowLabel(action.window).id;
      const open = () => {
        if (isRestarting()) return;
        if (action.project_id && (action.window === "brief" || action.window === "studio")) {
          if (!projectsRef.current) {
            pendingLink.current = open;
            return;
          }
          if (!projectsRef.current.some(project => project.id === action.project_id)) {
            if (!selectedProjectRef.current) selectProject(projectsRef.current.find(p => p.status === "active")?.id ?? projectsRef.current[0]?.id ?? null);
            return;
          }
        }
        if (action.window === "brief" || action.window === "studio") reopenLink();
        setActiveModule(target);
        if (action.project_id) selectProject(action.project_id);
        if (action.window === "studio") {
          setStudioTarget({
            projectId: action.project_id ?? selectedProjectRef.current ?? undefined,
            studyId: action.study_id ?? undefined,
            variantId: action.variant_id ?? undefined,
          });
        }
        if (action.window === "brief") {
          setBriefTarget({
            projectId: action.project_id ?? selectedProjectRef.current ?? undefined,
            briefId: action.brief_id, revision: action.brief_revision,
            nodeId: action.node_id, screen: action.screen,
            studyId: action.study_id, variantId: action.variant_id,
            state: normalizeBriefSelectionState(action),
          });
        }
        setHubTaskId(action.task_id ?? null);
        toastRef.current({
          title: translate(localeRef.current, "shell.deepLink.opened"),
          description: action.study_id ?? action.task_id ?? action.run_id ?? action.round_id ?? action.project_id,
          variant: "info",
        });
      };
      if (target === "brief" || target !== activeModule || (action.project_id && action.project_id !== selectedProjectRef.current)) {
        navigate(open);
      } else {
        open();
      }
    });
  }, [subscribeLink, runtime.native, windowLabel, activeModule, navigate, selectProject, isRestarting]);

  const openOps = async () => {
    try {
      const serverUrl = profile?.server_url;
      if (!serverUrl) throw new Error("Missing server URL");
      const context = selectedProject ? `?project_id=${encodeURIComponent(selectedProject.id)}` : "";
      await runtime.native.externalOpen(`${serverUrl.replace(/\/+$/, "")}/ops${context}`);
      toast({ title: t("shell.toast.ops"), description: t("shell.toast.opsBody"), variant: "info" });
    } catch {
      toast({
        title: locale === "cs" ? "Atrium Ops se nepodařilo otevřít." : "Could not open Atrium Ops.",
        variant: "danger",
      });
    }
  };

  const handleSelectModule = (id: string) => {
    const module = moduleForLabel(id);
    if (module.id === "ops") {
      void openOps();
      return;
    }
    if (module.id !== activeModule) navigate(() => setActiveModule(module.id));
  };

  const handleDetachModule = (id: string) => {
    const module = moduleForLabel(id);
    if (!module.windowLabel) return;
    void runtime.native.windowOpen(module.windowLabel).catch(() => {
      toast({
        title: t("settings.saveFailed"),
        variant: "danger",
      });
    });
  };

  const openHubTask = (projectId: string | undefined, taskId: string | undefined) => {
    navigate(() => {
      if (projectId) selectProject(projectId);
      setHubTaskId(taskId ?? null);
      setActiveModule("hub");
    });
  };

  const handleShellSelectProject = (projectId: string) => {
    if (projectId === selectedProjectId) return;
    navigate(() => {
      setHubTaskId(null);
      selectProject(projectId);
      const project = projects.find((item) => item.id === projectId);
      if (project) {
        toast({
          title: t("shell.project.switched"),
          description: t("shell.project.switchedBody", { project: project.name }),
          variant: "success",
        });
      }
    });
  };

  const handleProjectCreated = (created: ProjectView) => {
    queryClient.setQueryData<ProjectView[]>(queryKeys.projects, (previous) => {
      const list = Array.isArray(previous) ? previous : [];
      return [created, ...list.filter((project) => project.id !== created.id)];
    });
    void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
    void queryClient.invalidateQueries({ queryKey: queryKeys.access });
    navigate(() => {
      setHubTaskId(null);
      selectProject(created.id);
    });
    setCreateProjectOpen(false);
    toast({
      title: t("shell.project.created"),
      description: created.name,
      variant: "success",
    });
  };

  const handleStudioOpenTask = (taskId: string, projectId?: string) => {
    openHubTask(projectId ?? selectedProjectId ?? undefined, taskId);
  };

  const handleCaptureOpenTask = (task: { projectId: string; taskId: string }) => {
    openHubTask(task.projectId, task.taskId);
  };

  const handleOpenStudioStudy = React.useCallback(
    (target: { projectId: string; studyId: string }) => {
      navigate(() => {
        selectProject(target.projectId);
        setHubTaskId(null);
        setStudioTarget(target);
        setActiveModule("design");
      });
    },
    [navigate, selectProject],
  );

  const handleOpenBriefFromStudio = (target: StudioBriefNavigationTarget) => {
    if (target.projectId !== selectedProjectId) return;
    navigate(() => {
      setHubTaskId(null);
      setBriefTarget({ ...target, state: normalizeBriefSelectionState(target.state) });
      setActiveModule("brief");
    });
  };

  const handleOpenDesignStudyFromBrief = React.useCallback((target: BriefNavigationTarget) => {
    if (!target.studyId || !target.projectId || target.projectId !== selectedProjectRef.current) return;
    navigate(() => {
      setHubTaskId(null);
      setBriefTarget(target);
      setStudioTarget({projectId: target.projectId, studyId: target.studyId, variantId: target.variantId});
      setActiveModule("design");
    });
  }, [navigate]);

  const handleCreateDesignStudyFromBrief = React.useCallback(
    async (request: BriefDesignStudyRequest): Promise<BriefDesignStudyResult> => {
      if (typeof studioApi.createStudyFromBrief !== "function") {
        throw new Error("Creating a design study from Brief is unavailable in this build.");
      }
      const result = await studioApi.createStudyFromBrief(request.projectId, request.briefId, {
        brief_revision: request.briefRevision,
        node_id: request.nodeId,
        screen: request.screen,
        state: { ...request.state },
        ...(request.title ? { title: request.title } : {}),
        ...(request.brief ? { brief: request.brief } : {}),
      }, request.idempotencyKey);
      const link = result.brief_link;
      const variantId = link.variant_id;
      const deepLink = designStudyDeepLink({
        projectId: request.projectId,
        studyId: result.study.id,
        ...(variantId ? { variantId } : {}),
      });
      if (link.project_id !== request.projectId || link.study_id !== result.study.id ||
          result.study.project_id !== request.projectId || link.brief_id !== request.briefId ||
          link.brief_revision !== request.briefRevision || link.node_id !== request.nodeId || link.screen !== request.screen) {
        throw new Error("Invalid Brief link");
      }
      const selection = normalizeBriefSelectionState(link.state) ?? request.state;
      void queryClient.invalidateQueries({ queryKey: queryKeys.designActivity(request.projectId) });
      return {
        studyId: result.study.id,
        title: result.study.title,
        state: result.study.state,
        revision: result.study.revision,
        briefId: link.brief_id,
        briefRevision: link.brief_revision,
        nodeId: link.node_id,
        screen: link.screen,
        ...(variantId ? { variantId } : {}),
        selection,
        deepLink,
      };
    },
    [queryClient, studioApi],
  );

  const handleCreateDesignStudyFromCapture = React.useCallback(
    async (request: CaptureCreateDesignStudyRequest): Promise<CaptureDesignStudyResult> => {
      const result = await createCaptureDesignStudy(studioApi, request);
      void queryClient.invalidateQueries({ queryKey: queryKeys.designActivity(request.project_id) });
      return result;
    },
    [studioApi, queryClient],
  );

  const handleHubOpenModule: NonNullable<HubModuleProps["onOpenModule"]> = (
    module,
    context,
  ) => {
    if (context?.projectId) selectProject(context.projectId);
    if (context?.taskId) setHubTaskId(context.taskId);
    if (module === "hub") {
      setActiveModule("hub");
      return;
    }
    if (module === "ops") {
      handleSelectModule("ops");
      return;
    }
    handleSelectModule(module);
  };

  React.useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (!captureIsBusy()) setCommandOpen(true);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && ["1", "2", "3", "4"].includes(event.key)) {
        const nextModule = ["hub", "design", "capture", "brief"][Number(event.key) - 1];
        if (nextModule) {
          event.preventDefault();
          handleSelectModule(nextModule);
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [windowLabel, runtime.native, profile?.server_url, t, activeModule, navigate, captureIsBusy]);

  const handlePaletteTheme = (themeId: string, themeName: string) => {
    setPreference(themeId);
    toast({
      title: t("shell.toast.themeSet", { name: themeName }),
      description: t("shell.toast.themeSetBody"),
      variant: "success",
    });
  };

  const handleOpenNotification = (item: NotificationView) => {
    setNotificationsOpen(false);
    void delivery.openNotification(item);
  };

  const activityProjection = React.useMemo(
    () =>
      deriveActivityBadges({
        projectId: selectedProjectId,
        hubNeedsAttention: attentionCount,
        designActivity,
        captureDrafts,
      }),
    [selectedProjectId, attentionCount, designActivity, captureDrafts],
  );
  const translateActivity: ActivityTranslate = React.useCallback(
    (key, params) => t(key, params),
    [t],
  );
  const railItems = MODULES.map((module) => {
    const Icon = module.icon;
    const label = t(`shell.modules.${module.id}`);
    const projectionBadge = activityProjection.badges[module.id];
    const activityBadge = projectionBadge
      ? {
          label: formatActivityBadgeLabel(projectionBadge, translateActivity, formatNumber),
          tone: projectionBadge.tone,
          count: projectionBadge.count,
          dot: projectionBadge.dot,
          status: projectionBadge.status,
        }
      : undefined;
    return {
      id: module.id,
      label,
      icon: <Icon aria-hidden="true" />,
      shortcut: module.shortcut,
      ...(activityBadge ? { activityBadge } : {}),
      ...(module.windowLabel
        ? { detachLabel: t("shell.rail.detach", { module: label }) }
        : {}),
    };
  });

  const displayName =
    auth.session?.account.display_name ||
    auth.session?.account.email ||
    profile?.name ||
    t("shell.project.none");
  const accountLabel = t("shell.account.label", { name: displayName });
  const connection = combineConnectionState(accountConnection, projectConnection);
  const connectionTone = CONNECTION_TONE[connection];
  const moduleConnectionSlot = connection === "live" ? null : connectionPill(
    connection,
    t(connectionKey(connection)),
    locale,
  );
  const captureProjects = React.useMemo(() => toCaptureProjects(projects), [projects]);
  const studioProjects = React.useMemo(() => toStudioProjects(projects), [projects]);
  const studioSession = React.useMemo(() => {
    const session = toStudioSession(shellSession);
    if (session && projectSnapshotPending(selectedProject)) session.principal.read_only = true;
    return session;
  }, [shellSession, selectedProject]);
  const captureRuntime: CaptureRuntimeContext = {
    authStatus: auth.phase,
    connection: captureConnectionState(connection),
    profileId: auth.activeProfileId,
    ...(profile?.name ? { profileName: profile.name } : {}),
    ...(profile?.server_url ? { serverUrl: profile.server_url } : {}),
    keyring: auth.keyring,
    projects: captureProjects,
    activeProjectId: selectedProjectId,
    projectLoadError: projectsQuery.isError ? "projects_load_failed" : null,
  };
  const studioRuntime = {
    projectSelectionInShell: true,
    configureDesigner: shellPermissions.canManageSettings && selectedProject?.status === "active"
      ? () => setProjectSettings("designer") : null,
    onDraftDirtyChange: onDirtyChange,
    session: studioSession,
    projects: studioProjects,
    locale,
    openTask: handleStudioOpenTask,
    openBrief: handleOpenBriefFromStudio,
    openModule: (module: "hub" | "design", context?: { projectId?: string; taskId?: string }) =>
      handleHubOpenModule(module, context),
    openExternal: (url: string) => {
      void runtime.native.externalOpen(url).catch(() => undefined);
    },
    subscribeEvents: subscribeDesignEvents,
    connectionSlot: moduleConnectionSlot,
  };
  const errorBoundaryLabels = {
    titleLabel: t("shell.module.error.title"),
    body: t("shell.module.error.body"),
    retryLabel: t("shell.module.error.retry"),
  };

  return (
    <TooltipProvider delayDuration={300}>
      <AppShell
        className="relative"
        titleBar={
          <TitleBar
            icon={
              <span
                data-slot="brand-mark"
                className="inline-flex size-5 items-center justify-center rounded-sm bg-brand text-on-brand"
              >
                <Layers className="size-3" aria-hidden="true" />
              </span>
            }
            title="Atrium"
            left={
              <>
                <span
                  aria-hidden="true"
                  className="mx-0.5 hidden h-4 w-px bg-subtle sm:inline-block"
                />
                <ProjectSwitcher
                  projects={projects}
                  selectedProjectId={selectedProjectId}
                  canManageProject={shellPermissions.canManageProject}
                  canCreateProject={shellPermissions.canCreateProject}
                  onSelectProject={handleShellSelectProject}
                  onOpenProjectSettings={() => { if (!captureIsBusy()) setProjectSettings("general"); }}
                  onCreateProject={() => { if (!captureIsBusy()) setCreateProjectOpen(true); }}
                />
              </>
            }
            center={
              <button
                type="button"
                aria-label={t("shell.command.open")}
                aria-keyshortcuts="Control+K Meta+K"
                onClick={() => { if (!captureIsBusy()) setCommandOpen(true); }}
                className="hidden h-6 w-full max-w-md items-center gap-2 rounded-sm border border-subtle bg-panel px-2 text-xs text-muted transition-colors hover:border-default hover:bg-hover hover:text-secondary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring md:flex"
              >
                <Search className="size-3.5 shrink-0" aria-hidden="true" />
                <span className="truncate">{t("shell.command.trigger")}</span>
                <kbd className="ml-auto shrink-0 rounded-sm border border-default bg-toolbar px-1 font-mono text-[10px] text-muted">
                  Ctrl K
                </kbd>
              </button>
            }
            right={
              <NotificationBell
                unreadCount={unreadCount}
                open={notificationsOpen}
                onToggle={() => { if (notificationsOpen || !captureIsBusy()) setNotificationsOpen(!notificationsOpen); }}
              />
            }
          />
        }
        activityRail={
          <ActivityRail
            items={railItems}
            activeId={activeModule}
            className="group/rail"
            defaultExpanded={wideWorkspace}
            onSelect={handleSelectModule}
            onDetach={handleDetachModule}
            ariaLabel={t("shell.modules")}
            expandLabel={t("shell.rail.expand")}
            collapseLabel={t("shell.rail.collapse")}
            footer={
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <button
                    type="button"
                    aria-label={accountLabel}
                    className="flex items-center gap-2 rounded-sm text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring group-data-[expanded=true]/rail:p-1"
                  >
                    <span className="flex size-7 shrink-0 items-center justify-center rounded-full border border-default bg-panel-raised text-[10px] font-semibold">
                      {displayName.slice(0, 2).toUpperCase()}
                    </span>
                    <span className="hidden truncate text-sm group-data-[expanded=true]/rail:block">
                      {t("shell.account.menu")}
                    </span>
                  </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent side="right" align="end" className="w-64">
                  <DropdownMenuLabel>
                    <span className="block text-xs font-medium text-primary">
                      {t("shell.account.signedInAs", { name: displayName })}
                    </span>
                    <span className="block truncate text-[10px] text-muted">
                      {auth.session?.account.email ?? profile?.server_url ?? ""}
                    </span>
                  </DropdownMenuLabel>
                  <DropdownMenuSeparator />
                  <DropdownMenuItem onSelect={() => { if (!captureIsBusy()) setSettingsOpen(true); }}>
                    {t("shell.account.settings")}
                  </DropdownMenuItem>
                  {auth.profiles.length > 1 ? (
                    <>
                      <DropdownMenuSeparator />
                      <DropdownMenuLabel>{t("shell.account.switchProfile")}</DropdownMenuLabel>
                      <DropdownMenuRadioGroup
                        value={auth.activeProfileId ?? ""}
                        onValueChange={(next) => {
                          if (next !== auth.activeProfileId) {
                            navigate(() => void auth.setActiveProfile(next).catch(() => {
                              toast({ title: t("settings.saveFailed"), variant: "danger" });
                            }));
                          }
                        }}
                      >
                        {auth.profiles.map((item) => (
                          <DropdownMenuRadioItem key={item.id} value={item.id}>
                            {item.name}
                          </DropdownMenuRadioItem>
                        ))}
                      </DropdownMenuRadioGroup>
                    </>
                  ) : null}
                  <DropdownMenuSeparator />
                  <DropdownMenuItem onSelect={() => signOut(false)}>
                    {t("shell.account.signOut")}
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    className="text-danger focus:bg-danger-bg focus:text-danger"
                    onSelect={() => signOut(true)}
                  >
                    {t("shell.account.signOutRevoke")}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            }
          />
        }
        statusBar={
          <StatusBar
            label={t("shell.status.label")}
            left={
              <>
                <StatusBarItem
                  tone={connectionTone}
                  dot
                  data-connection-state={connection}
                  aria-label={t("connection.aria", { state: t(connectionKey(connection)) })}
                >
                  {t(connectionKey(connection))}
                </StatusBarItem>
                <StatusBarItem className="hidden sm:inline-flex">
                  {profile?.name ?? "—"}
                </StatusBarItem>
              </>
            }
            center={
              leadActiveRun ? (
                <>
                  <StatusBarItem
                    tone="info"
                    dot
                    data-slot="status-active-runs"
                    data-active-run-count={activeRuns.length}
                    title={t(
                      activeRuns.length === 1
                        ? "shell.status.activeRunOne"
                        : "shell.status.activeRunOther",
                      { count: formatNumber(activeRuns.length) },
                    )}
                  >
                    {t(
                      activeRuns.length === 1
                        ? "shell.status.activeRunOne"
                        : "shell.status.activeRunOther",
                      { count: formatNumber(activeRuns.length) },
                    )}
                  </StatusBarItem>
                  <StatusBarItem
                    tone="info"
                    data-slot="status-active-run"
                    data-run-id={leadActiveRun.id}
                    data-task-id={leadActiveRun.task_id}
                    data-run-status={leadActiveRun.status}
                    title={leadActiveRun.task_id}
                  >
                    {t("shell.status.activeRunDetail", {
                      task: leadActiveRun.task_id.slice(0, 8),
                      status: t(activeRunStatusKey(leadActiveRun.status)),
                    })}
                  </StatusBarItem>
                </>
              ) : activeRunsQuery.isError ? (
                <StatusBarItem tone="warning">{t("shell.status.runsUnavailable")}</StatusBarItem>
              ) : activeRunsQuery.isPending && selectedProjectId ? (
                <StatusBarItem>{t("shell.status.loadingRuns")}</StatusBarItem>
              ) : (
                <StatusBarItem tone="info">{t("shell.status.noActiveRun")}</StatusBarItem>
              )
            }
            right={
              <>
                <StatusBarItem
                  tone={unreadCount > 0 ? "brand" : "neutral"}
                  data-slot="status-unread"
                >
                  {t("shell.status.unread", {
                    count: formatNumber(unreadCount),
                  })}
                </StatusBarItem>
                <StatusBarItem
                  tone={attentionCount > 0 ? "warning" : "neutral"}
                  dot={attentionCount > 0}
                  data-slot="status-attention"
                  title={t("shell.status.attentionTitle", {
                    count: formatNumber(attentionCount),
                  })}
                >
                  {t("shell.status.attention", {
                    count: formatNumber(attentionCount),
                  })}
                </StatusBarItem>
                <StatusBarItem className="hidden md:inline-flex">
                  {t("shell.status.version", { version: desktopVersion })}
                </StatusBarItem>
                <StatusBarItem icon={<Layers aria-hidden="true" />}>
                  {t("shell.status.zoom")}
                </StatusBarItem>
              </>
            }
          />
        }
      >
        {activeModule !== "hub" && projectsQuery.archiveError && (
          <HubI18nProvider locale={locale}><ArchiveWarning query={projectsQuery} /></HubI18nProvider>
        )}
        {activeModule === "hub" ? (
          <WorkspaceTeamFilter.Provider value={teamFilter}>
            <RuntimeHub
              apiClient={apiClient}
              hubApi={hubApi}
              selectedProjectId={selectedProjectId}
              onSelectProject={(projectId) => {
                setHubTaskId(null);
                selectProject(projectId);
              }}
              initialTaskId={hubTaskId}
              locale={locale}
              onOpenModule={handleHubOpenModule}
              onPreferencesSynced={prefs => queryClient.setQueryData(densityKey, prefs.density)}
              connectionSlot={moduleConnectionSlot}
            />
          </WorkspaceTeamFilter.Provider>
        ) : null}
        {activeModule === "design" ? (
          <ModuleErrorBoundary key="design" title="Atrium Design" {...errorBoundaryLabels}>
            <StudioModule
              key={`studio:${linkGeneration}:${selectedProjectId ?? "none"}:${
                studioStudyId ?? "list"
              }:${studioTarget.variantId ?? "none"}`}
              api={studioApi}
              onOpenBrief={projectId => handleOpenBriefFromStudio({ projectId })}
              locale={locale}
              initialProjectId={selectedProjectId ?? undefined}
              initialStudyId={studioStudyId}
              initialVariantId={studioStudyId ? studioTarget.variantId : undefined}
              runtime={studioRuntime}
              proofClient={apiClient}
              proofOwner={JSON.stringify([recoveryOwner, auth.session?.session_id])}
              onHandoffCreated={() => {
                void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
                if (selectedProjectId) {
                  void queryClient.invalidateQueries({
                    queryKey: queryKeys.board(selectedProjectId),
                  });
                }
              }}
              className="min-h-0 flex-1"
            />
          </ModuleErrorBoundary>
        ) : null}
        {activeModule === "capture" ? (
          <ModuleErrorBoundary key="capture" title="Atrium Capture" {...errorBoundaryLabels}>
            <CaptureModule
              shellStatus
              key={captureGeneration}
              accountId={recoveryOwner}
              discardRecoveryRef={discardRecoveryRef}
              onDirtyChange={onDirtyChange}
              onNavigationLockChange={onCaptureLockChange}
              provider={captureDefaults.provider}
              api={captureDefaults.api}
              storage={captureDefaults.storage}
              runtime={captureRuntime}
              locale={locale}
              now={runtime.now}
              onOpenTask={handleCaptureOpenTask}
              createDesignStudy={handleCreateDesignStudyFromCapture}
              onOpenDesignStudy={handleOpenStudioStudy}
              connectionSlot={
                <PairingConnection
                  locale={locale}
                  profileId={auth.activeProfileId}
                  serverUrl={profile?.server_url}
                  profileName={profile?.name}
                  projects={captureProjects}
                  activeProjectId={selectedProjectId}
                  client={pairingClient}
                />
              }
              className="min-h-0 flex-1"
            />
          </ModuleErrorBoundary>
        ) : null}
        {activeModule === "brief" ? (
          <ModuleErrorBoundary key="brief" title="Atrium Brief" {...errorBoundaryLabels}>
            <BriefModule
              key={JSON.stringify([linkGeneration, auth.session?.session_id])}
              initialBriefId={briefTarget.briefId}
              initialRevision={briefTarget.revision}
              initialNodeId={briefTarget.nodeId}
              initialScreen={briefTarget.screen}
              initialStudyId={briefTarget.studyId}
              initialVariantId={briefTarget.variantId}
              initialSelection={briefTarget.state}
              onClearTarget={() =>
                setBriefTarget((previous) =>
                  previous.projectId ? { projectId: previous.projectId } : {},
                )
              }
              onCreateDesignStudy={handleCreateDesignStudyFromBrief}
              openStudyOnCreate
              onOpenDesignStudy={handleOpenDesignStudyFromBrief}
              showContents={briefTarget.projectId === selectedProjectId && !briefTarget.briefId}
              discardRecoveryRef={discardRecoveryRef}
              accountId={recoveryOwner}
              canManageDocuments={shellPermissions.canManageSettings && selectedProject?.status === "active"}
              canReviewBrief={shellPermissions.canWriteTask}
              onDirtyChange={onDirtyChange}
              authStatus={auth.phase}
              connection={briefConnectionState(connection)}
              project={briefProject}
              locale={locale}
              version={desktopVersion}
              connectionSlot={moduleConnectionSlot}
              onBackToHub={() => handleSelectModule("hub")}
              client={apiClient}
              onOpenTask={(taskId) => openHubTask(selectedProjectId ?? undefined, taskId)}
              className="min-h-0 flex-1"
            />
          </ModuleErrorBoundary>
        ) : null}
      </AppShell>

      <Dialog open={pendingNavigation !== null} onOpenChange={open => {
        if (!open) setPendingNavigation(null);
      }}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {locale === "cs" ? "Zahodit neuložené změny?" : "Discard unsaved changes?"}
            </DialogTitle>
          </DialogHeader>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setPendingNavigation(null)}>
              {locale === "cs" ? "Pokračovat v úpravách" : "Keep editing"}
            </Button>
            <Button onClick={() => {
              setPendingNavigation(null);
              if (captureIsBusy()) return;
              discardRecoveryRef.current?.();
              if (activeModule === "capture") resetCapture();
              pendingNavigation?.();
            }}>
              {locale === "cs" ? "Zahodit změny" : "Discard changes"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {notificationsOpen ? (
        <NotificationCenter
          unreadCount={unreadCount}
          signIns={signIns.notices.length || connectedWorker ? (
            <>
              {connectedWorker && (
                <p role="status" className="px-3 py-2 text-xs text-primary">
                  {t("shell.signIn.connected", { worker: connectedWorker })}
                </p>
              )}
              {signIns.notices.map(notice => (
                <WorkerSignIn
                  key={`${signInOwner}:${notice.worker_id}:${notice.online}`}
                  api={apiClient}
                  notice={notice}
                  hold={signIns.hold}
                  open={url => runtime.native.externalOpen(url)}
                  onConnected={worker => {
                    setConnectedWorker(worker);
                    void signIns.refresh();
                  }}
                />
              ))}
            </>
          ) : null}
          state={{ ...notificationsState, needsAttentionCount: attentionCount, needsAttentionItems: attention?.items ?? [] }}
          onMarkRead={(id) => void notificationsStore.markRead(id)}
          onMarkAllRead={() => void notificationsStore.markAllRead()}
          onOpen={handleOpenNotification}
          onRetry={() => {
            accountClientRef.current?.resync("notifications_retry");
          }}
          onClose={() => setNotificationsOpen(false)}
        />
      ) : null}

      <CommandPalette open={commandOpen} onOpenChange={setCommandOpen}>
        <CommandPaletteInput placeholder={t("shell.command.placeholder")} />
        <CommandPaletteList>
          <CommandPaletteGroup heading={t("shell.command.navigation")}>
            {MODULES.map((module) => {
              const Icon = module.icon;
              return (
                <CommandPaletteItem
                  key={module.id}
                  icon={<Icon aria-hidden="true" />}
                  shortcut={module.shortcut}
                  onSelect={() => handleSelectModule(module.id)}
                >
                  {module.id === "hub"
                    ? t("shell.command.goHub")
                    : t("shell.command.openProduct", { product: module.productName })}
                </CommandPaletteItem>
              );
            })}
          </CommandPaletteGroup>
          <CommandPaletteSeparator />
          <CommandPaletteGroup heading={t("shell.command.newWindow")}>
            {MODULES.filter((module) => module.windowLabel !== null).map((module, index) => (
              <CommandPaletteItem
                key={`detach-${module.id}`}
                value={`${t("shell.command.detachKeywords")} ${t("shell.command.newWindow")} ${index}`}
                icon={<ExternalLink aria-hidden="true" />}
                onSelect={() => handleDetachModule(module.id)}
              >
                {t("shell.rail.detach", { module: module.productName })}
              </CommandPaletteItem>
            ))}
          </CommandPaletteGroup>
          <CommandPaletteSeparator />
          <CommandPaletteGroup heading={t("shell.command.actions")}>
            <CommandPaletteItem
              icon={<Settings aria-hidden="true" />}
              onSelect={() => { if (!captureIsBusy()) setSettingsOpen(true); }}
            >
              {t("shell.command.openSettings")}
            </CommandPaletteItem>
            <CommandPaletteItem
              icon={<Plus aria-hidden="true" />}
              onSelect={() => void notificationsStore.markAllRead()}
            >
              {t("shell.notifications.markAll")}
            </CommandPaletteItem>
            <CommandPaletteItem
              icon={<X aria-hidden="true" />}
              onSelect={() => signOut(false)}
            >
              {t("shell.account.signOut")}
            </CommandPaletteItem>
          </CommandPaletteGroup>
          <CommandPaletteSeparator />
          <CommandPaletteGroup heading={t("shell.command.appearance")}>
            {builtInThemes.map((theme) => (
              <CommandPaletteItem
                key={theme.id}
                icon={
                  <span
                    aria-hidden="true"
                    className="inline-flex size-3.5 rounded-sm border border-default bg-brand"
                  />
                }
                onSelect={() => handlePaletteTheme(theme.id, theme.name)}
              >
                {t("shell.command.switchTheme", { theme: theme.name })}
              </CommandPaletteItem>
            ))}
          </CommandPaletteGroup>
        </CommandPaletteList>
        <CommandPaletteFooter>
          <span>{t("shell.command.footerNavigate")}</span>
          <span>{t("shell.command.footerRun")}</span>
        </CommandPaletteFooter>
      </CommandPalette>

      <SettingsDialog
        open={settingsOpen}
        onOpenChange={setSettingsOpen}
        onAccountChange={navigate}
        permissionState={permissionState}
        modelDefaultsApi={modelDefaultsApi}
      />

      <CreateProjectDialog
        api={hubApi}
        open={createProjectOpen}
        onOpenChange={setCreateProjectOpen}
        onCreated={handleProjectCreated}
      />

      {selectedProject && projectSettings ? (
        <HubI18nProvider locale={locale === "cs" ? "cs" : "en"}>
          <ProjectSettingsDialog
            api={hubApi}
            project={selectedProject}
            open
            initialTab={projectSettings === "designer" ? "roles-agents" : "general"}
            initialRoleKey={projectSettings === "designer" ? "designer" : undefined}
            onOpenChange={(open) => { if (!open) setProjectSettings(null); }}
            session={shellSession}
            onDeleted={() => {
              setProjectSettings(null);
              setHubTaskId(null);
            }}
          />
        </HubI18nProvider>
      ) : null}
    </TooltipProvider>
  );
}


