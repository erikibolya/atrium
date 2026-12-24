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
import { RuntimeShell } from "./runtime-shell";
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
  const queryClient = React.useMemo(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: {
            retry: false,
            refetchOnWindowFocus: false,
            staleTime: 5_000,
          },
        },
      }),
    [],
  );

  return (
    <QueryClientProvider client={queryClient}>
      <SettingsProvider bridge={runtime.native} initialSettings={initialSettings}>
        <RuntimeProviders
          windowLabel={windowLabel}
          runtime={runtime}
          queryClient={queryClient}
          localeOverride={localeOverride}
        />
      </SettingsProvider>
    </QueryClientProvider>
  );
}

function RuntimeProviders({
  windowLabel,
  runtime,
  queryClient,
  localeOverride,
}: {
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
  queryClient: QueryClient;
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
      <ToastProvider>
        <TooltipProvider delayDuration={300}>
          <ThemeProvider
            preference={settings.theme_preference}
            onPreferenceChange={onPreferenceChange}
            onThemeChange={onThemeChange}
          >
            <DesktopUpdates native={runtime.native} windowLabel={windowLabel}>
              <AuthGate windowLabel={windowLabel} runtime={runtime} queryClient={queryClient} />
            </DesktopUpdates>
          </ThemeProvider>
        </TooltipProvider>
      </ToastProvider>
    </I18nProvider>
  );
}

function AuthGate({
  windowLabel,
  runtime,
  queryClient,
}: {
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
  queryClient: QueryClient;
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
        queryClient={queryClient}
        cleanupRef={cleanupRef}
      />
    </AuthProvider>
  );
}

function AuthenticatedGate({
  windowLabel,
  runtime,
  queryClient,
  cleanupRef,
}: {
  windowLabel: WindowLabel;
  runtime: DesktopRuntime;
  queryClient: QueryClient;
  cleanupRef: React.MutableRefObject<() => void>;
}) {
  const auth = useAuth();
  if (auth.phase === "authenticated" && auth.session && auth.profile) {
    return (
      <RuntimeShell
        windowLabel={windowLabel}
        runtime={runtime}
        queryClient={queryClient}
        cleanupRef={cleanupRef}
      />
    );
  }
  return <LoginScreen />;
}
