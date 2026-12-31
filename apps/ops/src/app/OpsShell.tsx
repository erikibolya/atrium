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
import { availableThemeOptions, useOpsPreferences } from "../lib/theme";
import { useOpsI18n } from "../lib/i18n";
import type { OpsActionContext, OpsActionRenderer } from "../features/action-slot";
import {
  OpsActionRuntimeProvider,
  markBuiltInOpsActionRenderer,
  opsActionRenderer,
} from "../features/actions";
import type { OpsApi, OpsLocale, SessionView } from "../lib/types";
import type { OpsPermissions } from "../lib/permissions";
import type { OpsView } from "./view-types";
import { lazyView } from "./lazyView";
import { AlertsView } from "./views/AlertsView";
import { StorageView } from "./views/StorageView";
import { OverviewView } from "./views/OverviewView";
import type { AccessTab } from "./views/AccessView";

const WorkersView = lazyView(() => import("./views/WorkersView").then(m => m.WorkersView));
const QueueRunsView = lazyView(() => import("./views/QueueRunsView").then(m => m.QueueRunsView));
const LogsView = lazyView(() => import("./views/LogsView").then(m => m.LogsView));
const MetricsView = lazyView(() => import("./views/MetricsView").then(m => m.MetricsView));
const AccessView = lazyView(() => import("./views/AccessView").then(m => m.AccessView));

export function OpsShell({
  hubProject,
  api,
  permissions,
  patMode,
  session,
  initialView,
  onAuthError,
  onSignOut,
  renderAction: requestedRenderer,
}: {
  api: OpsApi;
  permissions: OpsPermissions;
  patMode: boolean;
  session: SessionView;
  initialView: OpsView;
  hubProject: string;
  onAuthError: (error: unknown) => boolean;
  onSignOut: () => void;
  renderAction?: OpsActionRenderer | "builtin";
}) {
  const renderAction = requestedRenderer === "builtin" ? opsActionRenderer : requestedRenderer;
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
  const [section, setSection] = React.useState<Exclude<OpsView, "audit">>(
    initialView === "audit" ? "access" : initialView,
  );
  const [accessTab, setAccessTab] = React.useState<AccessTab>(
    initialView === "audit" ? "audit" : "accounts",
  );
  const view = section === "access" && accessTab === "audit" ? "audit" : section;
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
    setSection(next === "audit" ? "access" : next);
    if (next !== view && (next === "audit" || next === "access")) {
      setAccessTab(next === "audit" ? "audit" : "accounts");
    }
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
      case "audit":
        return <AccessView {...common} tab={accessTab} onTabChange={setAccessTab} />;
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
            className="overflow-y-auto"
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
            <React.Suspense key={section} fallback={<div role="status">{t("app.loading")}</div>}>
              {viewContent}
            </React.Suspense>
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
