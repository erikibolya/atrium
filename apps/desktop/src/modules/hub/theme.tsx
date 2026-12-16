import * as React from "react";
import { ThemeProvider, applyThemeToDocument, useTheme } from "@atrium/ui";
import type { Theme } from "@atrium/tokens";
import { createBrowserPreferencesCache } from "./api";
import {
  HubApiError,
  type AccountPreferencesView,
  type HubApi,
  type HubLocale,
  type PreferencesCache,
  type UpdatePreferencesRequest,
} from "./types";

export const DEFAULT_PREFERENCES: AccountPreferencesView = {
  schema_version: 1,
  revision: 0,
  theme_id: "atrium-dark",
  density: "compact",
  locale: "en",
  layout: {},
  custom_themes: [],
};

export type PreferencesSource = "server" | "cache" | "default";

export interface HubPreferencesContextValue {
  preferences: AccountPreferencesView;
  source: PreferencesSource;
  loading: boolean;
  syncing: boolean;
  offline: boolean;
  authError: boolean;
  conflictRevision?: number;
  error?: HubApiError;
  updatePreferences: (patch: Partial<UpdatePreferencesRequest>) => Promise<boolean>;
  reload: () => Promise<void>;
  savePreferences: (next: UpdatePreferencesRequest) => Promise<boolean>;
}

const PreferencesContext = React.createContext<HubPreferencesContextValue | null>(null);

export interface HubPreferencesProviderProps {
  api: HubApi;
  initialLocale?: HubLocale;
  cache?: PreferencesCache;
  onPreferencesSynced?: (preferences: AccountPreferencesView) => void;
  children: React.ReactNode;
}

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
    ...(merged.accent_override ? { accent_override: merged.accent_override } : { accent_override: null }),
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
    applyThemeToDocument(theme as Theme, document);
    if (accentOverride) {
      document.documentElement.style.setProperty("--atrium-brand", accentOverride);
    }
  }, [theme, accentOverride]);
  return null;
}

export function HubPreferencesProvider({
  api,
  initialLocale,
  cache,
  onPreferencesSynced,
  children,
}: HubPreferencesProviderProps) {
  const resolvedCache = React.useMemo(
    () => cache ?? createBrowserPreferencesCache(),
    [cache],
  );
  const [initial] = React.useState<{ preferences: AccountPreferencesView; source: PreferencesSource }>(() => {
    const cached = resolvedCache.load();
    if (cached) return { preferences: cached, source: "cache" };
    return {
      preferences: { ...DEFAULT_PREFERENCES, locale: initialLocale ?? DEFAULT_PREFERENCES.locale },
      source: "default",
    };
  });
  const [preferences, setPreferences] = React.useState<AccountPreferencesView>(initial.preferences);
  const [source, setSource] = React.useState<PreferencesSource>(initial.source);
  const [loading, setLoading] = React.useState(true);
  const [syncing, setSyncing] = React.useState(false);
  const [offline, setOffline] = React.useState(false);
  const [authError, setAuthError] = React.useState(false);
  const [conflictRevision, setConflictRevision] = React.useState<number | undefined>(undefined);
  const [error, setError] = React.useState<HubApiError | undefined>(undefined);
  const syncedRef = React.useRef(onPreferencesSynced);
  syncedRef.current = onPreferencesSynced;
  const mountedRef = React.useRef(true);
  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);
  const preferencesRef = React.useRef(preferences);
  preferencesRef.current = preferences;

  const reload = React.useCallback(async () => {
    setLoading(true);
    try {
      const snapshot = await api.getPreferences();
      if (!mountedRef.current) return;
      setPreferences(snapshot.preferences);
      setSource("server");
      setOffline(false);
      setAuthError(false);
      setError(undefined);
      setConflictRevision(undefined);
      resolvedCache.save(snapshot.preferences);
      syncedRef.current?.(snapshot.preferences);
    } catch (caught) {
      if (!mountedRef.current) return;
      const apiError = caught instanceof HubApiError ? caught : new HubApiError(0, { code: "network_error", message: String(caught) });
      setError(apiError);
      if (apiError.code === "network_error" || apiError.status === 0) {
        setOffline(true);
      } else if (
        apiError.status === 401 ||
        apiError.code === "invalid_token" ||
        apiError.code === "session_expired" ||
        apiError.code === "auth_required"
      ) {
        setAuthError(true);
      }
    } finally {
      if (mountedRef.current) setLoading(false);
    }
  }, [api, resolvedCache]);

  React.useEffect(() => {
    void reload();
  }, [reload]);

  const savePreferences = React.useCallback(
    async (next: UpdatePreferencesRequest): Promise<boolean> => {
      const previous = preferencesRef.current;
      const expectedRevision = previous.revision;
      const optimistic: AccountPreferencesView = {
        ...previous,
        theme_id: next.theme_id,
        accent_override: next.accent_override ?? undefined,
        density: next.density,
        locale: next.locale,
        layout: next.layout,
        custom_themes: next.custom_themes,
      };
      setPreferences(optimistic);
      setSyncing(true);
      setError(undefined);
      setConflictRevision(undefined);
      try {
        const snapshot = await api.putPreferences(next, expectedRevision);
        if (!mountedRef.current) return false;
        setPreferences(snapshot.preferences);
        setSource("server");
        setOffline(false);
        setAuthError(false);
        resolvedCache.save(snapshot.preferences);
        syncedRef.current?.(snapshot.preferences);
        return true;
      } catch (caught) {
        if (!mountedRef.current) return false;
        const apiError =
          caught instanceof HubApiError
            ? caught
            : new HubApiError(0, { code: "network_error", message: String(caught) });
        setError(apiError);
        if (apiError.code === "network_error" || apiError.status === 0) {
          // Keep the local change cached for offline startup; sync later.
          setOffline(true);
          resolvedCache.save(optimistic);
        } else if (apiError.code === "revision_conflict" || apiError.status === 409) {
          setConflictRevision(apiError.revision);
        } else if (
          apiError.status === 401 ||
          apiError.code === "invalid_token" ||
          apiError.code === "session_expired" ||
          apiError.code === "auth_required"
        ) {
          setPreferences(previous);
          setAuthError(true);
        } else {
          // Validation/authorization failures: server state is authoritative.
          setPreferences(previous);
        }
        return false;
      } finally {
        if (mountedRef.current) setSyncing(false);
      }
    },
    [api, resolvedCache],
  );

  const updatePreferences = React.useCallback(
    async (patch: Partial<UpdatePreferencesRequest>): Promise<boolean> => {
      const request = buildRequest(preferencesRef.current, patch);
      return savePreferences(request);
    },
    [savePreferences],
  );

  const value = React.useMemo<HubPreferencesContextValue>(
    () => ({
      preferences,
      source,
      loading,
      syncing,
      offline,
      authError,
      ...(conflictRevision !== undefined ? { conflictRevision } : {}),
      ...(error ? { error } : {}),
      updatePreferences,
      reload,
      savePreferences,
    }),
    [
      preferences,
      source,
      loading,
      syncing,
      offline,
      authError,
      conflictRevision,
      error,
      updatePreferences,
      reload,
      savePreferences,
    ],
  );

  return (
    <PreferencesContext.Provider value={value}>
      <ThemeProvider
        preference={preferences.theme_id}
        customThemes={preferences.custom_themes}
        onPreferenceChange={(next) => {
          void updatePreferences({ theme_id: next });
        }}
      >
        <AccentOverrideEffect accentOverride={preferences.accent_override} />
        {children}
      </ThemeProvider>
    </PreferencesContext.Provider>
  );
}

export function useHubPreferences(): HubPreferencesContextValue {
  const value = React.useContext(PreferencesContext);
  if (!value) {
    throw new Error("useHubPreferences must be used within HubPreferencesProvider.");
  }
  return value;
}
