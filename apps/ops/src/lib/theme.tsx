import * as React from "react";
import {
  applyThemeToDocument,
  ThemeProvider,
  useTheme,
} from "@atrium/ui";
import { BUILT_IN_THEMES, validateTheme, type Theme } from "@atrium/tokens";
import {
  createBrowserPreferencesCache,
  defaultLocalePreferences,
  OpsApiError,
} from "./api";
import type {
  AccountPreferencesView,
  OpsApi,
  OpsLocale,
  PreferencesCache,
  UpdatePreferencesRequest,
} from "./types";

export type PreferencesSource = "server" | "cache" | "default";

export interface OpsPreferencesContextValue {
  preferences: AccountPreferencesView;
  source: PreferencesSource;
  loading: boolean;
  syncing: boolean;
  offline: boolean;
  ignoredCustomThemes: number;
  customThemes: readonly Theme[];
  notice: "saved" | "localOnly" | "invalidCustom" | null;
  setTheme: (themeId: string) => Promise<boolean>;
  setLocale: (locale: OpsLocale) => Promise<boolean>;
  updatePreferences: (patch: Partial<UpdatePreferencesRequest>) => Promise<boolean>;
  reload: () => Promise<void>;
  clearNotice: () => void;
}

const PreferencesContext = React.createContext<OpsPreferencesContextValue | null>(null);

function mergePreferences(
  current: AccountPreferencesView,
  patch: Partial<UpdatePreferencesRequest>,
): AccountPreferencesView {
  return {
    ...current,
    ...(patch.theme_id !== undefined ? { theme_id: patch.theme_id } : {}),
    ...(patch.accent_override !== undefined
      ? { accent_override: patch.accent_override ?? undefined }
      : {}),
    ...(patch.density !== undefined ? { density: patch.density } : {}),
    ...(patch.locale !== undefined ? { locale: patch.locale } : {}),
    ...(patch.layout !== undefined ? { layout: patch.layout } : {}),
    ...(patch.custom_themes !== undefined ? { custom_themes: patch.custom_themes } : {}),
  };
}

function buildRequest(
  preferences: AccountPreferencesView,
  patch: Partial<UpdatePreferencesRequest>,
): UpdatePreferencesRequest {
  const merged = mergePreferences(preferences, patch);
  return {
    schema_version: 1,
    theme_id: merged.theme_id,
    accent_override: merged.accent_override ?? null,
    density: merged.density,
    locale: merged.locale,
    layout: merged.layout,
    custom_themes: merged.custom_themes,
  };
}

function AccentOverrideEffect({ accentOverride }: { accentOverride?: string }) {
  const { theme } = useTheme();
  React.useEffect(() => {
    if (typeof document === "undefined") return;
    applyThemeToDocument(theme, document);
    if (accentOverride) {
      document.documentElement.style.setProperty("--atrium-brand", accentOverride);
    }
  }, [theme, accentOverride]);
  return null;
}

export function OpsPreferencesProvider({
  api,
  syncEnabled,
  accountId,
  initialLocale = "en",
  cache,
  children,
}: {
  api: OpsApi;
  /** True only for authenticated admin cookie sessions (mutating prefs needs CSRF). */
  syncEnabled: boolean;
  accountId?: string;
  initialLocale?: OpsLocale;
  cache?: PreferencesCache;
  children: React.ReactNode;
}) {
  const resolvedCache = React.useMemo(
    () => cache ?? createBrowserPreferencesCache(),
    [cache],
  );
  const [initial] = React.useState<{
    preferences: AccountPreferencesView;
    source: PreferencesSource;
  }>(() => {
    const cached = resolvedCache.load();
    if (cached) return { preferences: cached, source: "cache" };
    return {
      preferences: defaultLocalePreferences(initialLocale),
      source: "default",
    };
  });
  const [preferences, setPreferences] = React.useState<AccountPreferencesView>(
    initial.preferences,
  );
  const [source, setSource] = React.useState<PreferencesSource>(initial.source);
  const [loading, setLoading] = React.useState(syncEnabled);
  const [syncing, setSyncing] = React.useState(false);
  const [offline, setOffline] = React.useState(false);
  const [notice, setNotice] = React.useState<
    "saved" | "localOnly" | "invalidCustom" | null
  >(null);
  const mountedRef = React.useRef(true);
  const preferencesRef = React.useRef(preferences);
  preferencesRef.current = preferences;
  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const reload = React.useCallback(async () => {
    if (!syncEnabled) {
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      const snapshot = await api.getPreferences();
      if (!mountedRef.current) return;
      setPreferences(snapshot.preferences);
      setSource("server");
      setOffline(false);
      resolvedCache.save(snapshot.preferences);
    } catch (caught) {
      if (!mountedRef.current) return;
      if (
        caught instanceof OpsApiError &&
        (caught.code === "network_error" || caught.status === 0)
      ) {
        setOffline(true);
      }
    } finally {
      if (mountedRef.current) setLoading(false);
    }
  }, [api, resolvedCache, syncEnabled]);

  React.useEffect(() => {
    if (syncEnabled) {
      void reload();
    } else {
      setLoading(false);
    }
  }, [reload, syncEnabled, accountId]);

  const updatePreferences = React.useCallback(
    async (patch: Partial<UpdatePreferencesRequest>): Promise<boolean> => {
      const previous = preferencesRef.current;
      const optimistic = mergePreferences(previous, patch);
      setPreferences(optimistic);
      resolvedCache.save(optimistic);
      setNotice(null);
      if (!syncEnabled) {
        setSource("cache");
        setNotice("localOnly");
        return true;
      }
      setSyncing(true);
      try {
        const request = buildRequest(previous, patch);
        const snapshot = await api.putPreferences(request, previous.revision);
        if (!mountedRef.current) return false;
        setPreferences(snapshot.preferences);
        setSource("server");
        setOffline(false);
        resolvedCache.save(snapshot.preferences);
        setNotice("saved");
        return true;
      } catch (caught) {
        if (!mountedRef.current) return false;
        if (
          caught instanceof OpsApiError &&
          (caught.code === "network_error" || caught.status === 0)
        ) {
          setOffline(true);
          setSource("cache");
          setNotice("localOnly");
          return true;
        }
        if (caught instanceof OpsApiError && caught.code === "revision_conflict") {
          await reload();
          setNotice("localOnly");
          return false;
        }
        setPreferences(previous);
        resolvedCache.save(previous);
        setNotice("localOnly");
        return false;
      } finally {
        if (mountedRef.current) setSyncing(false);
      }
    },
    [api, reload, resolvedCache, syncEnabled],
  );

  const setTheme = React.useCallback(
    (themeId: string) => updatePreferences({ theme_id: themeId }),
    [updatePreferences],
  );
  const setLocale = React.useCallback(
    (locale: OpsLocale) => updatePreferences({ locale }),
    [updatePreferences],
  );

  const customValidation = React.useMemo(() => {
    const themes: Theme[] = [];
    let ignored = 0;
    for (const doc of preferences.custom_themes) {
      const result = validateTheme(doc);
      if (result.ok) {
        themes.push(result.theme);
      } else {
        ignored += 1;
      }
    }
    return { themes, ignored };
  }, [preferences.custom_themes]);

  const clearNotice = React.useCallback(() => setNotice(null), []);

  const value = React.useMemo<OpsPreferencesContextValue>(
    () => ({
      preferences,
      source,
      loading,
      syncing,
      offline,
      ignoredCustomThemes: customValidation.ignored,
      customThemes: customValidation.themes,
      notice:
        customValidation.ignored > 0 && notice === null ? "invalidCustom" : notice,
      setTheme,
      setLocale,
      updatePreferences,
      reload,
      clearNotice,
    }),
    [
      preferences,
      source,
      loading,
      syncing,
      offline,
      customValidation,
      notice,
      setTheme,
      setLocale,
      updatePreferences,
      reload,
      clearNotice,
    ],
  );

  return (
    <PreferencesContext.Provider value={value}>
      <ThemeProvider
        defaultTheme="atrium-dark"
        preference={preferences.theme_id}
        customThemes={customValidation.themes}
        onPreferenceChange={(next) => {
          void setTheme(next);
        }}
      >
        <AccentOverrideEffect accentOverride={preferences.accent_override} />
        {children}
      </ThemeProvider>
    </PreferencesContext.Provider>
  );
}

export function useOpsPreferences(): OpsPreferencesContextValue {
  const value = React.useContext(PreferencesContext);
  if (!value) {
    throw new Error("useOpsPreferences must be used within OpsPreferencesProvider.");
  }
  return value;
}

/** Built-in + custom theme choices for the Ops appearance menu. */
export function availableThemeOptions(
  customThemes: readonly Theme[],
): Array<{ id: string; name: string; custom: boolean }> {
  return [
    ...BUILT_IN_THEMES.map((theme) => ({ id: theme.id, name: theme.name, custom: false })),
    ...customThemes.map((theme) => ({ id: theme.id, name: theme.name, custom: true })),
  ];
}
