import * as React from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ThemeProvider, ToastProvider, TooltipProvider } from "@atrium/ui";

import { AuthProvider, useAuth } from "../../lib/auth/AuthContext";
import { LoginScreen } from "../../lib/auth/LoginScreen";
import { I18nProvider, type Locale } from "../../lib/i18n";
import { SettingsProvider, useSettings } from "../../lib/settings/SettingsContext";
import type { DesktopRuntime, DesktopSettings } from "../../lib/runtime/types";
import { syncThemeToNative } from "../../lib/theme/native";
import type { WindowLabel } from "../window";
import { RuntimeShell, type RuntimeShellProps } from "./runtime-shell";
import { DesktopUpdates } from "./desktop-updates";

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
function AccountWorkspace(props: Omit<RuntimeShellProps, "queryClient">) {
  const [queryClient] = React.useState(() => new QueryClient({
    defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false, staleTime: 5_000 } },
  }));
  React.useEffect(() => () => queryClient.clear(), [queryClient]);
  return (
    <QueryClientProvider client={queryClient}>
      <ToastProvider>
        <RuntimeShell {...props} queryClient={queryClient} />
      </ToastProvider>
    </QueryClientProvider>
  );
}
