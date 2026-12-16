import * as React from "react";
import { useQuery, type QueryClient } from "@tanstack/react-query";
import {
  ChevronDown,
  FolderGit2,
  Layers,
  Plus,
  Search,
  Settings,
  X,
} from "lucide-react";
import {
  ActivityRail,
  AppShell,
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
  IconButton,
  Inspector,
  StatusBar,
  StatusBarItem,
  ThemePicker,
  TitleBar,
  TooltipProvider,
  cn,
  useTheme,
  useToast,
  type StatusTone,
} from "@atrium/ui";

import { createApiClient, type BoardSnapshot } from "../../lib/api/client";
import { toAtriumApiError } from "../../lib/api/errors";
import { useAuth } from "../../lib/auth/AuthContext";
import { normalizeDeepLinkAction } from "../../lib/auth/validation";
import { createBridgeSseTransport } from "../../lib/events/transport";
import { RealtimeStreamClient, type ConnectionState } from "../../lib/events/client";
import { queryKeys, RealtimeQueryBridge } from "../../lib/events/reconcile";
import type { EventEnvelope } from "../../lib/events/types";
import { translate, useI18n, type Locale } from "../../lib/i18n";
import { createHttpNotificationsAdapter } from "../../lib/notifications/adapter";
import { NotificationDelivery } from "../../lib/notifications/delivery";
import { NotificationsStore } from "../../lib/notifications/store";
import { createTrayBadgeSyncer } from "../../lib/notifications/tray";
import {
  EMPTY_NOTIFICATIONS_SNAPSHOT,
  type NotificationsSnapshot,
  type NotificationView,
} from "../../lib/notifications/types";
import type {
  AuthSessionView,
  DeepLinkAction,
  DesktopRuntime,
  NotificationPreferences,
} from "../../lib/runtime/types";
import { SETTINGS_EVENTS } from "../../lib/runtime/types";
import { useSettings } from "../../lib/settings/SettingsContext";
import { BriefModule, createBriefApi, createProxyBriefTransport } from "../../modules/brief";
import { CaptureModule, type CaptureProjectOption, type CaptureRuntimeContext } from "../../modules/capture";
import {
  PairingConnection,
  createDesktopPairingClient,
} from "../../modules/capture/connection";
import {
  HubI18nProvider,
  ProjectSettingsDialog,
  createHubApi,
  derivePermissions,
  type HubModuleProps,
  type ProjectView,
  type SessionView,
} from "../../modules/hub";
import {
  StudioModule,
  createStudioApi,
  parseStudioRouteParams,
  type StudioProjectView,
  type StudioSessionView,
} from "../../modules/studio";
import { MODULES, moduleForLabel, moduleForWindowLabel } from "../modules";
import type { ModuleId } from "../mock-data";
import { WINDOW_META, type WindowLabel } from "../window";
import {
  briefConnectionState,
  captureConnectionState,
  createCaptureDefaultsForRuntime,
  createHubBridgeTransport,
  createStudioBridgeTransport,
} from "./module-clients";
import { ModuleErrorBoundary } from "./module-error-boundary";
import { NotificationBell, NotificationCenter } from "./notification-center";
import { RuntimeHub } from "./runtime-hub";
import { SettingsDialog } from "./settings-dialog";

const systemNow = () => new Date();
const defaultPreferences: NotificationPreferences = {
  enabled: false,
  muted: false,
  do_not_disturb: false,
  quiet_hours_enabled: false,
  quiet_hours_start: "22:00",
  quiet_hours_end: "07:00",
};

export interface RuntimeShellProps {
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
      return "shell.status.revoked";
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

export function RuntimeShell({
  windowLabel,
  runtime,
  queryClient,
  cleanupRef,
}: RuntimeShellProps) {
  const auth = useAuth();
  const { t, locale, formatNumber } = useI18n();
  const { builtInThemes, setPreference } = useTheme();
  const { settings } = useSettings();
  const { toast } = useToast();
  const now = runtime.now ?? systemNow;

  const activeProfileRef = React.useRef(auth.activeProfileId);
  activeProfileRef.current = auth.activeProfileId;
  const localeRef = React.useRef(locale);
  localeRef.current = locale;
  const toastRef = React.useRef(toast);
  toastRef.current = toast;
  const markRevokedRef = React.useRef(auth.markRevoked);
  markRevokedRef.current = auth.markRevoked;

  const apiClient = React.useMemo(
    () => createApiClient(runtime.native, () => activeProfileRef.current ?? undefined),
    [runtime.native],
  );
  const hubApi = React.useMemo(() => createHubApi(createHubBridgeTransport(apiClient)), [apiClient]);
  const studioApi = React.useMemo(
    () => createStudioApi(createStudioBridgeTransport(apiClient)),
    [apiClient],
  );
  const briefApi = React.useMemo(
    () => createBriefApi(createProxyBriefTransport(apiClient)),
    [apiClient],
  );
  const pairingClient = React.useMemo(
    () => createDesktopPairingClient(apiClient),
    [apiClient],
  );
  const captureDefaults = React.useMemo(
    () => createCaptureDefaultsForRuntime(runtime, () => activeProfileRef.current),
    [runtime],
  );
  const studioRouteParams = React.useMemo(
    () => parseStudioRouteParams(typeof window !== "undefined" ? window.location.search : ""),
    [],
  );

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
  const queryBridge = React.useMemo(
    () =>
      new RealtimeQueryBridge(queryClient, {
        onMembershipRemoved: (projectId) => {
          toastRef.current({
            title: t("shell.project.none"),
            description: projectId,
            variant: "warning",
          });
          void notificationsStore.loadSnapshot();
        },
      }),
    [queryClient, notificationsStore, t],
  );

  const [notificationsState, setNotificationsState] = React.useState(
    notificationsStore.getState(),
  );
  React.useEffect(
    () => notificationsStore.subscribe(setNotificationsState),
    [notificationsStore],
  );
  React.useLayoutEffect(() => {
    void traySyncer.sync(
      notificationsState.unreadCount,
      notificationsState.needsAttentionCount,
    );
  }, [traySyncer, notificationsState.unreadCount, notificationsState.needsAttentionCount]);

  const [accountConnection, setAccountConnection] = React.useState<ConnectionState>("idle");
  const [projectConnection, setProjectConnection] = React.useState<ConnectionState>("idle");
  const accountClientRef = React.useRef<RealtimeStreamClient<NotificationsSnapshot> | null>(null);
  const projectClientRef = React.useRef<RealtimeStreamClient<BoardSnapshot> | null>(null);

  const [selectedProjectId, setSelectedProjectId] = React.useState<string | null>(null);
  const selectedProjectRef = React.useRef<string | null>(selectedProjectId);
  selectedProjectRef.current = selectedProjectId;
  const notificationsFetchedProjectRef = React.useRef<string | null>(null);
  const profile = auth.profile ?? undefined;
  const profileId = profile?.id;
  const attentionQuery = useQuery({
    queryKey: queryKeys.needsAttention(selectedProjectId ?? undefined),
    queryFn: async () => {
      if (!selectedProjectId) return { items: [], count: 0 };
      return hubApi.getNeedsAttention(selectedProjectId);
    },
    enabled: Boolean(profileId && selectedProjectId),
  });
  const attentionCount = selectedProjectId ? (attentionQuery.data?.count ?? 0) : 0;

  React.useEffect(() => {
    if (!selectedProjectId) {
      notificationsStore.clearNeedsAttention();
      return;
    }
    if (attentionQuery.data) {
      notificationsStore.setNeedsAttention(
        attentionQuery.data.items,
        attentionQuery.data.count,
      );
    } else if (attentionQuery.isPending || attentionQuery.isError) {
      notificationsStore.clearNeedsAttention();
    }
  }, [
    notificationsStore,
    selectedProjectId,
    attentionQuery.data,
    attentionQuery.isPending,
    attentionQuery.isError,
  ]);
  const [hubTaskId, setHubTaskId] = React.useState<string | null>(null);
  const [activeModule, setActiveModule] = React.useState<ModuleId>(
    () => moduleForWindowLabel(windowLabel).id,
  );
  const [inspectorOpen, setInspectorOpen] = React.useState(true);
  const [commandOpen, setCommandOpen] = React.useState(false);
  const [settingsOpen, setSettingsOpen] = React.useState(false);
  const [projectSettingsOpen, setProjectSettingsOpen] = React.useState(false);
  const [notificationsOpen, setNotificationsOpen] = React.useState(false);
  const [permissionState, setPermissionState] = React.useState("unavailable");

  // Shared project list (active + archived) with HubModule/RuntimeHub.
  const projectsQuery = useQuery({
    queryKey: queryKeys.projects,
    queryFn: (): Promise<ProjectView[]> => hubApi.listProjects(),
  });
  const projects = projectsQuery.data ?? [];
  const selectedProject =
    projects.find((project) => project.id === selectedProjectId) ?? null;
  const projectLabel = selectedProject?.name ?? t("shell.project.none");
  const projectSettingsPermissions = React.useMemo(() => {
    const session = auth.session
      ? ({
          ...auth.session,
          available_projects: auth.session.available_projects ?? [],
        } as unknown as SessionView)
      : null;
    return derivePermissions(session, selectedProject);
  }, [auth.session, selectedProject]);

  // Keep one valid project selected across shell top dropdown, Hub left list, Hub select,
  // Capture and Brief.
  React.useEffect(() => {
    setProjectSettingsOpen(false);
  }, [selectedProjectId]);

  React.useEffect(() => {
    if (projectsQuery.isPending) return;
    if (selectedProjectId && projects.some((project) => project.id === selectedProjectId)) {
      return;
    }
    if (projects.length === 0) {
      if (selectedProjectId !== null) {
        setSelectedProjectId(null);
        setHubTaskId(null);
      }
      return;
    }
    const next =
      projects.find((project) => project.status !== "archived") ?? projects[0] ?? null;
    if (next && next.id !== selectedProjectId) {
      setSelectedProjectId(next.id);
      setHubTaskId(null);
    }
  }, [projects, projectsQuery.isPending, selectedProjectId]);

  React.useEffect(() => {
    document.title = windowLabel === "hub" ? "Atrium" : WINDOW_META[windowLabel].productName;
  }, [windowLabel]);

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

  // Account stream: notifications + loop alerts from `/api/v1/me/events` (fallback `/api/v1/events`).
  React.useEffect(() => {
    if (!profileId) return undefined;
    const client = new RealtimeStreamClient<NotificationsSnapshot>({
      streamKey: "account",
      profileId,
      path: "/api/v1/me/events",
      fallbackPath: "/api/v1/events",
      transport: createBridgeSseTransport(runtime.native),
      snapshot: {
        fetch: async () => {
          try {
            const projectId = selectedProjectRef.current;
            notificationsFetchedProjectRef.current = projectId;
            const { snapshot, streamSeq } = await apiClient.listNotificationsSnapshot(
              projectId ?? undefined,
            );
            return { snapshot: snapshot ?? EMPTY_NOTIFICATIONS_SNAPSHOT, asOfSeq: streamSeq };
          } catch (error) {
            notificationsStore.setError(toAtriumApiError(error).code);
            throw error;
          }
        },
        apply: (snapshot) => {
          const currentProject = selectedProjectRef.current;
          const staleAttentionScope =
            currentProject !== null &&
            notificationsFetchedProjectRef.current !== currentProject;
          const applied = staleAttentionScope
            ? {
                ...snapshot,
                needs_attention_items: notificationsStore.getState().needsAttentionItems,
                needs_attention_count: notificationsStore.getState().needsAttentionCount,
              }
            : snapshot;
          notificationsStore.applySnapshot(applied);
          if (!staleAttentionScope) {
            queryClient.setQueryData(queryKeys.needsAttention(currentProject ?? undefined), {
              items: applied.needs_attention_items,
              count: applied.needs_attention_count,
            });
          }
          delivery.markSnapshotLoaded(applied.items.map((item) => item.id));
        },
      },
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
            void (async () => {
              const snapshot = await notificationsStore.loadSnapshot(
                selectedProjectRef.current ?? undefined,
              );
              if (snapshot) {
                delivery.markSnapshotLoaded(snapshot.items.map((item) => item.id));
              }
            })();
          }
          void delivery.handleRealtimeEvent(event);
        } else {
          queryBridge.apply(event);
        }
      },
      onStateChange: setAccountConnection,
      onRevoked: (error) => markRevokedRef.current(error.code),
    });
    accountClientRef.current = client;
    client.start();
    return () => {
      client.stop();
      if (accountClientRef.current === client) accountClientRef.current = null;
      setAccountConnection("idle");
    };
  }, [apiClient, delivery, notificationsStore, profileId, queryBridge, queryClient, runtime.native]);

  // Project stream when a project is selected; snapshot is the board snapshot with stream seq.
  React.useEffect(() => {
    if (!profileId || !selectedProjectId) {
      setProjectConnection("idle");
      return undefined;
    }
    const projectId = selectedProjectId;
    const boardPath = `/api/v1/projects/${encodeURIComponent(projectId)}/board`;
    const client = new RealtimeStreamClient<BoardSnapshot>({
      streamKey: `project:${projectId}`,
      profileId,
      path: `/api/v1/projects/${encodeURIComponent(projectId)}/events`,
      transport: createBridgeSseTransport(runtime.native),
      snapshot: {
        fetch: async () => {
          const response = await apiClient.raw("GET", boardPath);
          let data: BoardSnapshot;
          try {
            data = JSON.parse(response.body) as BoardSnapshot;
          } catch {
            throw new Error("invalid_server_response");
          }
          const asOfSeq =
            response.stream_seq ?? (typeof data.as_of_seq === "number" ? data.as_of_seq : null);
          return { snapshot: data, asOfSeq };
        },
        apply: (snapshot) => {
          queryClient.setQueryData(queryKeys.board(projectId), snapshot);
          void queryClient.invalidateQueries({ queryKey: queryKeys.board(projectId) });
        },
      },
      onEvent: (event) => queryBridge.apply(event),
      onStateChange: setProjectConnection,
      onRevoked: (error) => markRevokedRef.current(error.code),
    });
    projectClientRef.current = client;
    client.start();
    return () => {
      client.stop();
      if (projectClientRef.current === client) projectClientRef.current = null;
      setProjectConnection("idle");
    };
  }, [apiClient, profileId, queryBridge, queryClient, runtime.native, selectedProjectId]);

  // Cleanup hook for logout/revocation/profile switch (called via AuthProvider onAuthCleared).
  React.useEffect(() => {
    cleanupRef.current = () => {
      accountClientRef.current?.stop();
      projectClientRef.current?.stop();
      queryBridge.clearAll();
      notificationsStore.clear();
      delivery.reset();
      void traySyncer.clear();
      void runtime.native.eventsCloseAll().catch(() => undefined);
    };
    return () => {
      cleanupRef.current = () => undefined;
    };
  }, [cleanupRef, delivery, notificationsStore, queryBridge, runtime.native, traySyncer]);

  // Deep-link and update-check events from the Rust shell.
  React.useEffect(() => {
    let disposed = false;
    const unsubscribers: Array<() => void> = [];
    const register = <T,>(event: string, handler: (payload: T) => void) => {
      void runtime.native
        .onEvent<T>(event, handler)
        .then((unlisten) => {
          if (disposed) unlisten();
          else unsubscribers.push(unlisten);
        })
        .catch(() => undefined);
    };
    register<DeepLinkAction>(SETTINGS_EVENTS.deepLink, (payload) => {
      const action = normalizeDeepLinkAction(payload);
      if (!action) return;
      if (action.window !== windowLabel) {
        void runtime.native.windowOpen(action.window).catch(() => undefined);
        return;
      }
      if (action.project_id) setSelectedProjectId(action.project_id);
      setHubTaskId(action.task_id ?? null);
      toastRef.current({
        title: translate(localeRef.current, "shell.deepLink.opened"),
        description: action.task_id ?? action.run_id ?? action.round_id ?? action.project_id,
        variant: "info",
      });
    });
    register(SETTINGS_EVENTS.checkUpdates, () => {
      void runtime.native
        .updaterStatus()
        .catch(() => null)
        .then((status) => {
          toastRef.current({
            title: translate(localeRef.current, "shell.toast.checkUpdates"),
            description: translate(localeRef.current, "shell.toast.checkUpdatesBody", {
              status: status?.status ?? "unavailable",
            }),
            variant: "info",
          });
        });
    });
    return () => {
      disposed = true;
      for (const unsubscribe of unsubscribers) unsubscribe();
    };
  }, [runtime.native, windowLabel]);

  const openWindow = (label: WindowLabel) => {
    if (label === windowLabel) return;
    void runtime.native.windowOpen(label).catch(() => {
      toast({
        title: t("settings.saveFailed"),
        variant: "danger",
      });
    });
  };

  const handleSelectModule = (id: string) => {
    const module = moduleForLabel(id);
    if (module.id === "ops") {
      const serverUrl = profile?.server_url;
      if (serverUrl) {
        void runtime.native.externalOpen(`${serverUrl}/ops`).catch(() => undefined);
      }
      toast({
        title: t("shell.toast.ops"),
        description: t("shell.toast.opsBody"),
        variant: "info",
      });
      return;
    }
    if (module.windowLabel) {
      if (module.windowLabel === windowLabel) {
        setActiveModule(module.id);
      } else {
        openWindow(module.windowLabel);
      }
    }
  };

  const openHubTask = (projectId: string | undefined, taskId: string | undefined) => {
    if (projectId) setSelectedProjectId(projectId);
    if (taskId) setHubTaskId(taskId);
    if (windowLabel !== "hub") openWindow("hub");
  };

  const handleStudioOpenTask = (taskId: string, projectId?: string) => {
    openHubTask(projectId ?? selectedProjectId ?? undefined, taskId);
  };

  const handleCaptureOpenTask = (task: { projectId: string; taskId: string }) => {
    openHubTask(task.projectId, task.taskId);
  };

  const handleHubOpenModule: NonNullable<HubModuleProps["onOpenModule"]> = (
    module,
    context,
  ) => {
    if (context?.projectId) setSelectedProjectId(context.projectId);
    if (context?.taskId) setHubTaskId(context.taskId);
    if (module === "hub") {
      if (windowLabel !== "hub") openWindow("hub");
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
        setCommandOpen(true);
        return;
      }
      if ((event.ctrlKey || event.metaKey) && ["1", "2", "3", "4"].includes(event.key)) {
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
  }, [windowLabel, runtime.native, profile?.server_url, t]);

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

  const railItems = MODULES.map((module) => {
    const Icon = module.icon;
    return {
      id: module.id,
      label: t(`shell.modules.${module.id}`),
      icon: <Icon aria-hidden="true" />,
      shortcut: module.shortcut,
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
  const moduleConnectionSlot = connectionPill(
    connection,
    t(connectionKey(connection)),
    locale,
  );
  const captureProjects = React.useMemo(() => toCaptureProjects(projects), [projects]);
  const studioProjects = React.useMemo(() => toStudioProjects(projects), [projects]);
  const studioSession = React.useMemo(() => toStudioSession(auth.session), [auth.session]);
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
    session: studioSession,
    projects: studioProjects,
    locale,
    openTask: handleStudioOpenTask,
    openModule: (module: "hub" | "design", context?: { projectId?: string; taskId?: string }) =>
      handleHubOpenModule(module, context),
    openExternal: (url: string) => {
      void runtime.native.externalOpen(url).catch(() => undefined);
    },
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
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <button
                      type="button"
                      aria-label={t("shell.project.switch", { project: projectLabel })}
                      className="inline-flex h-6 max-w-44 items-center gap-1 rounded-sm border border-subtle bg-panel px-1.5 text-xs text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                    >
                      <FolderGit2 className="size-3 shrink-0 text-muted" aria-hidden="true" />
                      <span className="truncate">{projectLabel}</span>
                      <ChevronDown className="size-3 shrink-0 text-muted" aria-hidden="true" />
                    </button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="start" className="w-56">
                    <DropdownMenuLabel>{t("shell.project.label")}</DropdownMenuLabel>
                    <DropdownMenuRadioGroup
                      value={selectedProjectId ?? ""}
                      onValueChange={(next) => {
                        setHubTaskId(null);
                        setSelectedProjectId(next);
                        const project = projects.find((item) => item.id === next);
                        if (project) {
                          toast({
                            title: t("shell.project.switched"),
                            description: t("shell.project.switchedBody", { project: project.name }),
                            variant: "success",
                          });
                        }
                      }}
                    >
                      {projects.length === 0 ? (
                        <DropdownMenuItem disabled>{t("shell.project.none")}</DropdownMenuItem>
                      ) : (
                        projects.map((project) => (
                          <DropdownMenuRadioItem key={project.id} value={project.id}>
                            {project.name}
                          </DropdownMenuRadioItem>
                        ))
                      )}
                    </DropdownMenuRadioGroup>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                      disabled={!selectedProject}
                      onSelect={() => setProjectSettingsOpen(true)}
                    >
                      {t("shell.project.settings")}
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </>
            }
            center={
              <button
                type="button"
                aria-label={t("shell.command.open")}
                aria-keyshortcuts="Control+K Meta+K"
                onClick={() => setCommandOpen(true)}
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
              <>
                <span
                  aria-label={t("shell.accent")}
                  title={t("shell.accent")}
                  className="hidden h-7 items-center gap-1.5 rounded-sm border border-default bg-panel-raised px-2 text-xs text-secondary lg:inline-flex"
                >
                  <span aria-hidden="true" className="size-2.5 rounded-full bg-brand" />
                  <span>{t("shell.accentName")}</span>
                </span>
                <NotificationBell
                  unreadCount={notificationsState.unreadCount}
                  open={notificationsOpen}
                  onToggle={() => setNotificationsOpen((open) => !open)}
                />
                <ThemePicker triggerLabel={t("settings.theme")} />
                <IconButton
                  label={t("shell.account.settings")}
                  variant="ghost"
                  size="md"
                  onClick={() => setSettingsOpen(true)}
                >
                  <Settings aria-hidden="true" />
                </IconButton>
              </>
            }
          />
        }
        activityRail={
          <ActivityRail
            items={railItems}
            activeId={activeModule}
            onSelect={handleSelectModule}
            ariaLabel={t("shell.modules")}
            footer={
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <button
                    type="button"
                    aria-label={accountLabel}
                    className="flex size-7 items-center justify-center rounded-full border border-default bg-panel-raised text-[10px] font-semibold text-secondary transition-colors hover:bg-hover hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus-ring"
                  >
                    {displayName.slice(0, 2).toUpperCase()}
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
                  <DropdownMenuItem onSelect={() => setSettingsOpen(true)}>
                    {t("shell.account.settings")}
                  </DropdownMenuItem>
                  {auth.profiles.length > 1 ? (
                    <>
                      <DropdownMenuSeparator />
                      <DropdownMenuLabel>{t("shell.account.switchProfile")}</DropdownMenuLabel>
                      <DropdownMenuRadioGroup
                        value={auth.activeProfileId ?? ""}
                        onValueChange={(next) => {
                          void auth.setActiveProfile(next).catch(() => undefined);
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
                  <DropdownMenuItem
                    onSelect={() => {
                      void auth.logout(false);
                    }}
                  >
                    {t("shell.account.signOut")}
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    className="text-danger focus:bg-danger-bg focus:text-danger"
                    onSelect={() => {
                      void auth.logout(true);
                    }}
                  >
                    {t("shell.account.signOutRevoke")}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            }
          />
        }
        inspector={
          inspectorOpen ? (
            <Inspector
              title={t("shell.inspector.title")}
              icon={<Settings aria-hidden="true" />}
              footer={
                <span className="text-[10px] text-muted">
                  {t("shell.account.keyring")}
                </span>
              }
            >
              <section aria-label={t("shell.inspector.account")} className="border-b border-subtle p-2.5">
                <h3 className="mb-1.5 text-[10px] font-semibold uppercase tracking-wide text-muted">
                  {t("shell.inspector.account")}
                </h3>
                <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
                  <dt className="text-muted">{t("shell.inspector.profile")}</dt>
                  <dd className="truncate text-right text-primary">{profile?.name ?? "—"}</dd>
                  <dt className="text-muted">{t("shell.inspector.server")}</dt>
                  <dd className="truncate text-right font-mono text-[10px] text-secondary">
                    {profile?.server_url ?? "—"}
                  </dd>
                  <dt className="text-muted">{t("shell.inspector.connection")}</dt>
                  <dd className="text-right text-primary">{t(connectionKey(connection))}</dd>
                  <dt className="text-muted">{t("shell.account.profile")}</dt>
                  <dd className="text-right text-secondary">
                    {auth.credentialKind === "pat"
                      ? t("shell.account.principalPat")
                      : t("shell.account.principalSession")}
                  </dd>
                  <dt className="text-muted">{t("shell.inspector.locale")}</dt>
                  <dd className="text-right uppercase text-secondary">{locale}</dd>
                </dl>
              </section>
              <section aria-label={t("shell.inspector.unread")} className="p-2.5">
                <dl className="grid grid-cols-[1fr_auto] gap-y-1.5 text-xs">
                  <dt className="text-muted">{t("shell.inspector.unread")}</dt>
                  <dd className="font-mono text-primary" data-slot="inspector-unread">
                    {formatNumber(notificationsState.unreadCount)}
                  </dd>
                  <dt className="text-muted">{t("shell.inspector.attention")}</dt>
                  <dd className="font-mono text-primary" data-slot="inspector-attention">
                    {formatNumber(attentionCount)}
                  </dd>
                </dl>
              </section>
            </Inspector>
          ) : undefined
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
              <StatusBarItem tone="info">{t("shell.status.noActiveRun")}</StatusBarItem>
            }
            right={
              <>
                <StatusBarItem
                  tone={notificationsState.unreadCount > 0 ? "brand" : "neutral"}
                  data-slot="status-unread"
                >
                  {t("shell.status.unread", {
                    count: formatNumber(notificationsState.unreadCount),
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
                  {t("shell.status.version", { version: "0.1.0" })}
                </StatusBarItem>
                <StatusBarItem icon={<Layers aria-hidden="true" />}>
                  {t("shell.status.zoom")}
                </StatusBarItem>
              </>
            }
          />
        }
      >
        {activeModule === "hub" ? (
          <RuntimeHub
            apiClient={apiClient}
            hubApi={hubApi}
            selectedProjectId={selectedProjectId}
            onSelectProject={(projectId) => {
              setHubTaskId(null);
              setSelectedProjectId(projectId);
            }}
            onOpenWindow={openWindow}
            initialTaskId={hubTaskId}
            locale={locale}
            onOpenModule={handleHubOpenModule}
            connectionSlot={moduleConnectionSlot}
          />
        ) : null}
        {activeModule === "design" ? (
          <ModuleErrorBoundary key="design" title="Atrium Design" {...errorBoundaryLabels}>
            <StudioModule
              api={studioApi}
              locale={locale}
              initialProjectId={studioRouteParams.projectId ?? selectedProjectId ?? undefined}
              initialStudyId={studioRouteParams.studyId}
              runtime={studioRuntime}
              onHandoffCreated={() => {
                void queryClient.invalidateQueries({ queryKey: queryKeys.projects });
              }}
              className="min-h-0 flex-1"
            />
          </ModuleErrorBoundary>
        ) : null}
        {activeModule === "capture" ? (
          <ModuleErrorBoundary key="capture" title="Atrium Capture" {...errorBoundaryLabels}>
            <CaptureModule
              provider={captureDefaults.provider}
              api={captureDefaults.api}
              storage={captureDefaults.storage}
              runtime={captureRuntime}
              locale={locale}
              now={runtime.now}
              onOpenTask={handleCaptureOpenTask}
              onOpenHub={() => openWindow("hub")}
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
              authStatus={auth.phase}
              connection={briefConnectionState(connection)}
              project={
                selectedProject ? { id: selectedProject.id, name: selectedProject.name } : null
              }
              locale={locale}
              version="0.1.0"
              connectionSlot={moduleConnectionSlot}
              onBackToHub={() => openWindow("hub")}
              api={briefApi}
              onOpenTask={(taskId) => openHubTask(selectedProjectId ?? undefined, taskId)}
              className="min-h-0 flex-1"
            />
          </ModuleErrorBoundary>
        ) : null}
      </AppShell>

      {notificationsOpen ? (
        <NotificationCenter
          state={notificationsState}
          onMarkRead={(id) => void notificationsStore.markRead(id)}
          onMarkAllRead={() => void notificationsStore.markAllRead()}
          onOpen={handleOpenNotification}
          onRetry={() => {
            void (async () => {
              const snapshot = await notificationsStore.loadSnapshot(
                selectedProjectRef.current ?? undefined,
              );
              if (snapshot) {
                delivery.markSnapshotLoaded(snapshot.items.map((item) => item.id));
              }
              accountClientRef.current?.resync("notifications_retry");
            })();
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
          <CommandPaletteGroup heading={t("shell.command.actions")}>
            <CommandPaletteItem
              icon={<Settings aria-hidden="true" />}
              onSelect={() => setSettingsOpen(true)}
            >
              {t("shell.command.openSettings")}
            </CommandPaletteItem>
            <CommandPaletteItem
              icon={<Layers aria-hidden="true" />}
              shortcut="Ctrl I"
              onSelect={() => setInspectorOpen((open) => !open)}
            >
              {t("shell.command.toggleInspector")}
            </CommandPaletteItem>
            <CommandPaletteItem
              icon={<Plus aria-hidden="true" />}
              onSelect={() => void notificationsStore.markAllRead()}
            >
              {t("shell.notifications.markAll")}
            </CommandPaletteItem>
            <CommandPaletteItem
              icon={<X aria-hidden="true" />}
              onSelect={() => void auth.logout(false)}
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
        permissionState={permissionState}
      />

      {selectedProject && projectSettingsOpen ? (
        <HubI18nProvider locale={locale === "cs" ? "cs" : "en"}>
          <ProjectSettingsDialog
            api={hubApi}
            project={selectedProject}
            open={projectSettingsOpen}
            onOpenChange={setProjectSettingsOpen}
            permissions={projectSettingsPermissions}
            onDeleted={() => {
              setProjectSettingsOpen(false);
              setHubTaskId(null);
            }}
          />
        </HubI18nProvider>
      ) : null}
    </TooltipProvider>
  );
}


