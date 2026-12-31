import * as React from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Button, ThemeProvider, ToastProvider, TooltipProvider } from "@atrium/ui";

import { AuthProvider, useAuth } from "../../lib/auth/AuthContext";
import { LoginScreen } from "../../lib/auth/LoginScreen";
import { I18nProvider, useI18n, type Locale } from "../../lib/i18n";
import { SettingsProvider, useSettings } from "../../lib/settings/SettingsContext";
import { SETTINGS_EVENTS, type DeepLinkAction, type DesktopRuntime, type DesktopSettings } from "../../lib/runtime/types";
import { syncThemeToNative } from "../../lib/theme/native";
import type { WindowLabel } from "../window";
import type { RuntimeShellProps } from "./runtime-shell";
import { deferredView } from "./deferred-view";
import { DesktopUpdates, useDesktopUpdates } from "./desktop-updates";

function ExitWorkspace() {
  const { logout } = useAuth();
  const { t } = useI18n();
  return <Button variant="secondary" onClick={() => void logout(false)}>{t("shell.account.signOut")}</Button>;
}

const loadShell = () => import("./runtime-shell").then(m => m.RuntimeShell);
const Workspace = deferredView(loadShell, ExitWorkspace);
// The route descriptors import their editors. Only detached windows need
// the corresponding parser, before the first project selection.
const BriefWorkspace = deferredView<RuntimeShellProps>(async () => {
  const [Shell, { parseBriefRouteParams }] = await Promise.all([loadShell(), import("./brief-view")]);
  return props => <Shell {...props} initialBrief={parseBriefRouteParams(window.location.search)} />;
}, ExitWorkspace);
const StudioWorkspace = deferredView<RuntimeShellProps>(async () => {
  const [Shell, { parseStudioRouteParams }] = await Promise.all([loadShell(), import("./studio-view")]);
  return props => <Shell {...props} initialStudio={parseStudioRouteParams(window.location.search)} />;
}, ExitWorkspace);

export interface RuntimeAppProps {
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
  locale?: Locale;
  initialSettings?: DesktopSettings;
}

export function RuntimeApp({
  windowLabel,
  runtime,
  locale: localeOverride,
  initialSettings,
}: RuntimeAppProps) {
  return (
    <SettingsProvider bridge={runtime.native} initialSettings={initialSettings}>
      <RuntimeProviders windowLabel={windowLabel} runtime={runtime} localeOverride={localeOverride} />
    </SettingsProvider>
  );
}

function RuntimeProviders({
  windowLabel,
  runtime,
  localeOverride,
}: {
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
  localeOverride?: Locale;
}) {
  const { settings, update } = useSettings();
  const locale = localeOverride ?? settings.locale;
  const localeRef = React.useRef(locale);
  localeRef.current = locale;

  const onLocaleChange = React.useCallback(
    (next: Locale) => {
      if (next === localeRef.current) return;
      void update({ locale: next }).catch(() => undefined);
    },
    [update],
  );

  const onPreferenceChange = React.useCallback(
    (preference: string) => {
      if (preference === settings.theme_preference) return;
      void update({ theme_preference: preference }).catch(() => undefined);
    },
    [settings.theme_preference, update],
  );

  const onThemeChange = React.useCallback(
    (resolved: Parameters<typeof syncThemeToNative>[1]) => {
      void syncThemeToNative(runtime.native, resolved, { persistPreference: false });
    },
    [runtime.native],
  );

  return (
    <I18nProvider locale={locale} onLocaleChange={onLocaleChange}>
      <TooltipProvider delayDuration={300}>
        <ThemeProvider
          preference={settings.theme_preference}
          onPreferenceChange={onPreferenceChange}
          onThemeChange={onThemeChange}
        >
          <DesktopUpdates native={runtime.native} windowLabel={windowLabel}>
            <AuthGate windowLabel={windowLabel} runtime={runtime} />
          </DesktopUpdates>
        </ThemeProvider>
      </TooltipProvider>
    </I18nProvider>
  );
}

function AuthGate({
  windowLabel,
  runtime,
}: {
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
}) {
  const cleanupRef = React.useRef<() => void>(() => undefined);
  const handleAuthCleared = React.useCallback(() => {
    cleanupRef.current();
  }, []);
  return (
    <AuthProvider bridge={runtime.native} onAuthCleared={handleAuthCleared}>
      <AuthenticatedGate
        windowLabel={windowLabel}
        runtime={runtime}
        cleanupRef={cleanupRef}
      />
    </AuthProvider>
  );
}

function AuthenticatedGate({
  windowLabel,
  runtime,
  cleanupRef,
}: {
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
  cleanupRef: React.MutableRefObject<() => void>;
}) {
  const auth = useAuth();
  const profileId = auth.profile?.id;
  const serverUrl = auth.profile?.server_url;
  const accountId = auth.session?.account.id;
  const owner = React.useMemo(
    () => profileId && serverUrl && accountId ? Object.freeze({ profileId, serverUrl, accountId }) : null,
    [profileId, serverUrl, accountId],
  );
  if (auth.phase === "authenticated" && owner && owner.profileId === auth.activeProfileId) {
    return (
      <AccountWorkspace
        key={JSON.stringify(owner)}
        owner={owner}
        windowLabel={windowLabel}
        runtime={runtime}
        cleanupRef={cleanupRef}
      />
    );
  }
  return <LoginScreen />;
}

// Keep late writes from an old workspace out of the new account's UI and cache,
// including switches initiated by another desktop window.
function AccountWorkspace(props: Omit<RuntimeShellProps, "queryClient" | "subscribeLink">) {
  // Subscribe before loading the shell. Keep only the latest target, scoped to
  // this account; the shell still validates it against current project access.
  const { isRestarting } = useDesktopUpdates();
  const pending = React.useRef<DeepLinkAction | null>(null);
  const listener = React.useRef<((link: DeepLinkAction) => void) | null>(null);
  React.useEffect(() => {
    let active = true;
    const subscription = props.runtime.native.onEvent<DeepLinkAction>(SETTINGS_EVENTS.deepLink, link => {
      if (!active || isRestarting()) return;
      if (listener.current) listener.current(link);
      else pending.current = link;
    }).catch(() => undefined);
    return () => {
      active = false;
      void subscription.then(stop => stop?.());
    };
  }, [props.runtime.native, isRestarting]);
  const subscribeLink = React.useCallback((handler: (link: DeepLinkAction) => void) => {
    listener.current = handler;
    if (pending.current) {
      const link = pending.current;
      pending.current = null;
      handler(link);
    }
    return () => { listener.current = null; };
  }, []);
  const RuntimeShell = props.windowLabel === "brief" ? BriefWorkspace
    : props.windowLabel === "studio" ? StudioWorkspace : Workspace;
  const [queryClient] = React.useState(() => new QueryClient({
    defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, staleTime: 5_000 } },
  }));
  React.useEffect(() => () => queryClient.clear(), [queryClient]);
  return (
    <QueryClientProvider client={queryClient}>
      <ToastProvider>
        <RuntimeShell {...props} queryClient={queryClient} subscribeLink={subscribeLink} />
      </ToastProvider>
    </QueryClientProvider>
  );
}
