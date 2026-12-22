import * as React from "react";
import {
  BarChart3,
  BellRing,
  FileSearch,
  HardDrive,
  KeyRound,
  Languages,
  LayoutDashboard,
  ListTree,
  LogOut,
  Palette,
  RefreshCw,
  ScrollText,
  Server,
  ShieldCheck,
} from "lucide-react";
import {
  ActivityRail,
  AppShell,
  Button,
  Select,
  StatusBar,
  StatusBarItem,
  TitleBar,
  type ActivityRailItem,
} from "@atrium/ui";
import { BUILT_IN_THEMES } from "@atrium/tokens";
import { availableThemeOptions, OpsPreferencesProvider, useOpsPreferences } from "../lib/theme";
import { OpsI18nProvider, useOpsI18n } from "../lib/i18n";
import { deriveOpsPermissions, type OpsPermissions } from "../lib/permissions";
import { isForbiddenError, isRevokedError } from "../lib/errors";
import type { OpsActionContext, OpsActionRenderer } from "../features/action-slot";
import {
  OpsActionRuntimeProvider,
  markBuiltInOpsActionRenderer,
  opsActionRenderer,
} from "../features/actions";
import type {
  OpsApi,
  OpsLocale,
  PreferencesCache,
  SessionView,
} from "../lib/types";
import type { OpsView } from "./view-types";
import { ForbiddenScreen, LoginScreen } from "./AuthGate";
import { OverviewView } from "./views/OverviewView";
import { WorkersView } from "./views/WorkersView";
import { QueueRunsView } from "./views/QueueRunsView";
import { LogsView } from "./views/LogsView";
import { MetricsView } from "./views/MetricsView";
import { AlertsView } from "./views/AlertsView";
import { StorageView } from "./views/StorageView";
import { AccessView } from "./views/AccessView";

export interface OpsAppProps {
  api: OpsApi;
  initialLocale?: OpsLocale;
  preferencesCache?: PreferencesCache;
  initialView?: OpsView;
  /** P7-03 seam: optional action controls injected into worker/run/token/session slots. */
  renderAction?: OpsActionRenderer;
}

type AuthState =
  | { kind: "loading" }
  | { kind: "login"; reason?: "expired" | "network" }
  | { kind: "forbidden"; session?: SessionView; patMode: boolean }
  | { kind: "ready"; session: SessionView; permissions: OpsPermissions; patMode: boolean };

export function OpsApp({
  api,
  initialLocale = "en",
  preferencesCache,
  initialView,
  renderAction,
}: OpsAppProps) {
  const [auth, setAuth] = React.useState<AuthState>({ kind: "loading" });
  const [hubProject] = React.useState(() => {
    const id = new URLSearchParams(window.location.search).get("project_id");
    return id && /^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/i.test(id) ? id.toLowerCase() : "";
  });
  const sessionRef = React.useRef<SessionView | undefined>(undefined);
  sessionRef.current = auth.kind === "ready" || auth.kind === "forbidden" ? auth.session : undefined;
  const patModeRef = React.useRef(false);

  const applySession = React.useCallback(
    (session: SessionView, mode: "session" | "pat", patToken?: string) => {
      const permissions = deriveOpsPermissions(session);
      if (mode === "pat") {
        patModeRef.current = true;
        api.setCredentials?.(patToken ? { bearerToken: patToken } : {});
      } else {
        patModeRef.current = false;
        api.setCredentials?.(session.csrf_token ? { csrfToken: session.csrf_token } : {});
      }
      if (!permissions.canView) {
        setAuth({ kind: "forbidden", session, patMode: mode === "pat" });
        return;
      }
      setAuth({ kind: "ready", session, permissions, patMode: mode === "pat" });
    },
    [api],
  );

  React.useEffect(() => {
    const controller = new AbortController();
    let active = true;
    api
      .getSession(controller.signal)
      .then((session) => {
        if (!active) return;
        applySession(session, session.principal.kind === "pat" ? "pat" : "session");
      })
      .catch((error: unknown) => {
        if (!active) return;
        if (error instanceof Error && error.name === "AbortError") return;
        api.setCredentials?.({});
        if (isRevokedError(error)) {
          setAuth({ kind: "login" });
        } else {
          setAuth({ kind: "login", reason: "network" });
        }
      });
    return () => {
      active = false;
      controller.abort();
    };
  }, [api, applySession]);

  const handleAuthError = React.useCallback((error: unknown): boolean => {
    if (isRevokedError(error)) {
      api.setCredentials?.({});
      setAuth({ kind: "login", reason: "expired" });
      return true;
    }
    if (isForbiddenError(error)) {
      const session = sessionRef.current;
      setAuth({ kind: "forbidden", session, patMode: patModeRef.current });
      return true;
    }
    return false;
  }, [api]);

  const signOut = React.useCallback(() => {
    const session = sessionRef.current;
    const patMode = patModeRef.current;
    if (!patMode && session?.principal.kind === "session") {
      void api.logout(session.csrf_token).catch(() => undefined);
    }
    api.setCredentials?.({});
    sessionRef.current = undefined;
    patModeRef.current = false;
    setAuth({ kind: "login" });
  }, [api]);

  const syncEnabled =
    auth.kind === "ready" &&
    auth.session.principal.kind === "session" &&
    auth.permissions.canView;
  const accountId =
    auth.kind === "ready" || auth.kind === "forbidden"
      ? auth.session?.account.id
      : undefined;

  return (
    <OpsPreferencesProvider
      api={api}
      syncEnabled={syncEnabled}
      {...(accountId ? { accountId } : {})}
      initialLocale={initialLocale}
      {...(preferencesCache ? { cache: preferencesCache } : {})}
    >
      <OpsLocaleBridge>
        {auth.kind === "loading" ? (
          <AuthLoading />
        ) : auth.kind === "login" ? (
          <LoginScreen
            api={api}
            {...(auth.reason ? { reason: auth.reason } : {})}
            onAuthenticated={applySession}
          />
        ) : auth.kind === "forbidden" ? (
          <ForbiddenScreen
            {...(auth.session ? { session: auth.session } : {})}
            patMode={auth.patMode}
            onSignOut={signOut}
          />
        ) : (
          <OpsShell
            api={api}
            permissions={auth.permissions}
            patMode={auth.patMode}
            session={auth.session}
            initialView={initialView ?? (hubProject ? "queue" : "overview")}
            hubProject={hubProject}
            onAuthError={handleAuthError}
            onSignOut={signOut}
            {...(renderAction ? { renderAction } : {})}
          />
        )}
      </OpsLocaleBridge>
    </OpsPreferencesProvider>
  );
}

function OpsLocaleBridge({ children }: { children: React.ReactNode }) {
  const { preferences } = useOpsPreferences();
  return <OpsI18nProvider locale={preferences.locale}>{children}</OpsI18nProvider>;
}

function AuthLoading() {
  const { t } = useOpsI18n();
  return (
    <div
      role="status"
      data-testid="ops-auth-loading"
      className="flex min-h-screen items-center justify-center bg-window text-xs text-secondary"
    >
      {t("app.loading")}
    </div>
  );
}

function OpsShell({
  hubProject,
  api,
  permissions,
  patMode,
  session,
  initialView,
  onAuthError,
  onSignOut,
  renderAction,
}: {
  api: OpsApi;
  permissions: OpsPermissions;
  patMode: boolean;
  session: SessionView;
  initialView: OpsView;
  hubProject: string;
  onAuthError: (error: unknown) => boolean;
  onSignOut: () => void;
  renderAction?: OpsActionRenderer;
}) {
  const i18n = useOpsI18n();
  const { t } = i18n;
  const {
    preferences,
    setLocale,
    setTheme,
    customThemes,
    syncing,
    notice,
    clearNotice,
  } = useOpsPreferences();
  const [view, setView] = React.useState<OpsView>(initialView);
  const [refreshKey, setRefreshKey] = React.useState(0);
  const mainRef = React.useRef<HTMLDivElement>(null);

  const navItems: Array<{ id: OpsView; label: string; icon: React.ReactNode }> = [
    { id: "overview", label: t("app.nav.overview"), icon: <LayoutDashboard aria-hidden="true" /> },
    { id: "workers", label: t("app.nav.workers"), icon: <Server aria-hidden="true" /> },
    { id: "queue", label: t("app.nav.queue"), icon: <ListTree aria-hidden="true" /> },
    { id: "logs", label: t("app.nav.logs"), icon: <ScrollText aria-hidden="true" /> },
    { id: "metrics", label: t("app.nav.metrics"), icon: <BarChart3 aria-hidden="true" /> },
    { id: "alerts", label: t("app.nav.alerts"), icon: <BellRing aria-hidden="true" /> },
    { id: "storage", label: t("app.nav.storage"), icon: <HardDrive aria-hidden="true" /> },
    { id: "access", label: t("app.nav.access"), icon: <KeyRound aria-hidden="true" /> },
    { id: "audit", label: t("app.nav.audit"), icon: <FileSearch aria-hidden="true" /> },
  ];
  const railItems: ActivityRailItem[] = navItems.map((item) => ({
    id: item.id,
    label: item.label,
    icon: item.icon,
  }));

  const themeOptions = React.useMemo(() => {
    const custom = availableThemeOptions(customThemes).filter((option) => option.custom);
    return {
      builtIn: BUILT_IN_THEMES,
      custom,
    };
  }, [customThemes]);

  const navigate = (next: OpsView) => {
    setView(next);
    mainRef.current?.focus();
  };

  const noticeText =
    notice === "saved"
      ? t("theme.saved")
      : notice === "localOnly"
        ? t("theme.localOnly")
        : notice === "invalidCustom"
          ? t("theme.invalidCustom")
          : undefined;

  const actionRenderer = React.useMemo<OpsActionRenderer | undefined>(() => {
    if (!renderAction) return undefined;
    const wrapped: OpsActionRenderer = (context: OpsActionContext) =>
      renderAction({ ...context, refresh: () => setRefreshKey((key) => key + 1) });
    return renderAction === opsActionRenderer
      ? markBuiltInOpsActionRenderer(wrapped)
      : wrapped;
  }, [renderAction]);

  const viewContent = (() => {
    const common = {
      api,
      permissions,
      refreshKey,
      onAuthError,
      onNavigate: navigate,
      ...(actionRenderer ? { renderAction: actionRenderer } : {}),
    };
    switch (view) {
      case "overview":
        return <OverviewView {...common} />;
      case "workers":
        return <WorkersView {...common} />;
      case "queue":
        return <QueueRunsView {...common} initialProjectId={hubProject} />;
      case "logs":
        return <LogsView {...common} initialProjectId={hubProject} />;
      case "metrics":
        return <MetricsView {...common} />;
      case "alerts":
        return <AlertsView {...common} />;
      case "storage":
        return <StorageView {...common} />;
      case "access":
        return <AccessView key="access" {...common} initialTab="accounts" />;
      case "audit":
        return <AccessView key="audit" {...common} initialTab="audit" />;
      default:
        return null;
    }
  })();

  return (
    <>
      <a
        href="#ops-main"
        className="sr-only focus:not-sr-only focus:absolute focus:left-2 focus:top-2 focus:z-[var(--atrium-z-toast)] focus:rounded-sm focus:border focus:border-default focus:bg-panel-raised focus:px-2 focus:py-1 focus:text-xs focus:text-primary"
      >
        {t("app.skipToContent")}
      </a>
      <AppShell
        data-testid="ops-shell"
        titleBar={
          <TitleBar
            className="h-auto min-h-8 flex-wrap py-1 [&_[data-slot=titlebar-right]]:max-w-full [&_[data-slot=titlebar-right]]:flex-wrap"
            title={t("app.title")}
            subtitle={t("app.subtitle")}
            icon={<ShieldCheck aria-hidden="true" className="size-4 text-brand" />}
            right={
              <>
                <LabeledSelect
                  icon={<Palette aria-hidden="true" className="size-3.5 text-brand" />}
                  label={t("app.themeLabel")}
                  value={preferences.theme_id}
                  onChange={(value) => void setTheme(value)}
                  options={[
                    { value: "system", label: t("app.theme.system") },
                    ...themeOptions.builtIn.map((theme) => ({
                      value: theme.id,
                      label: theme.name,
                    })),
                    ...themeOptions.custom.map((theme) => ({
                      value: theme.id,
                      label: theme.name,
                    })),
                  ]}
                />
                <LabeledSelect
                  icon={<Languages aria-hidden="true" className="size-3.5 text-muted" />}
                  label={t("app.localeLabel")}
                  value={preferences.locale}
                  onChange={(value) => void setLocale(value as OpsLocale)}
                  options={[
                    { value: "en", label: t("app.locale.en") },
                    { value: "cs", label: t("app.locale.cs") },
                  ]}
                />
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() => setRefreshKey((key) => key + 1)}
                  aria-label={t("app.refresh")}
                >
                  <RefreshCw aria-hidden="true" className="size-3" />
                  {t("app.refresh")}
                </Button>
                <span
                  className="hidden max-w-48 truncate text-xs text-secondary lg:inline"
                  title={session.account.email}
                >
                  {session.account.email}
                </span>
                <Button variant="ghost" size="xs" onClick={onSignOut}>
                  <LogOut aria-hidden="true" className="size-3" />
                  {patMode ? t("app.patClear") : t("app.signOut")}
                </Button>
              </>
            }
          />
        }
        activityRail={
          <ActivityRail
            items={railItems}
            activeId={view}
            onSelect={(id) => navigate(id as OpsView)}
            ariaLabel={t("app.navAria")}
          />
        }
        statusBar={
          <StatusBar
            label={t("app.statusAria")}
            left={
              <>
                <StatusBarItem tone="brand" dot>
                  {t("app.title")}
                </StatusBarItem>
                <StatusBarItem>{t(`app.nav.${view}`)}</StatusBarItem>
                {syncing ? (
                  <StatusBarItem tone="info">{t("theme.saving")}</StatusBarItem>
                ) : noticeText ? (
                  <StatusBarItem
                    tone={notice === "saved" ? "success" : "warning"}
                    onClick={clearNotice}
                  >
                    {noticeText}
                  </StatusBarItem>
                ) : null}
              </>
            }
            right={
              <>
                <StatusBarItem tone={permissions.readOnly ? "warning" : "neutral"}>
                  {permissions.readOnly
                    ? t("app.patMode")
                    : t("app.themeLabel") + ": " + preferences.theme_id}
                </StatusBarItem>
                <StatusBarItem tone="neutral">{session.account.email}</StatusBarItem>
              </>
            }
          />
        }
      >
        <div
          id="ops-main"
          ref={mainRef}
          tabIndex={-1}
          className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden outline-none"
        >
          {hubProject && (
            <div className="flex shrink-0 flex-wrap items-center gap-x-3 border-b border-subtle bg-panel px-2 py-1 text-xs text-secondary">
              <a className="text-brand underline" href={`atrium://open?window=hub&project_id=${hubProject}`}>
                {t("app.backToHub")}
              </a>
              <span className="min-w-0 wrap-anywhere">{t("app.hubProject")}: {hubProject}</span>
              <span>{t("app.projectScope")}</span>
            </div>
          )}
          {permissions.readOnly ? (
            <div
              role="note"
              data-slot="ops-readonly-banner"
              className="shrink-0 border-b border-warning-border bg-warning-bg px-2 py-1 text-xs text-warning"
            >
              {t("app.readOnlyBanner")}
            </div>
          ) : null}
          <OpsActionRuntimeProvider
            api={api}
            onAuthError={onAuthError}
            readOnly={permissions.readOnly}
          >
            {viewContent}
          </OpsActionRuntimeProvider>
        </div>
      </AppShell>
    </>
  );
}

function LabeledSelect({
  icon,
  label,
  value,
  onChange,
  options,
}: {
  icon: React.ReactNode;
  label: string;
  value: string;
  onChange: (value: string) => void;
  options: Array<{ value: string; label: string }>;
}) {
  return (
    <span className="inline-flex items-center gap-1">
      <span aria-hidden="true" className="inline-flex items-center">
        {icon}
      </span>
      <Select
        aria-label={label}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="w-36"
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </Select>
    </span>
  );
}
