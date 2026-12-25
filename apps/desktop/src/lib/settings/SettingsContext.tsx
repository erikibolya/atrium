import * as React from "react";

import type { DesktopSettings, SettingsPatch } from "../runtime/types";
import { DEFAULT_SETTINGS, SETTINGS_EVENTS } from "../runtime/types";

export interface SettingsContextValue {
  settings: DesktopSettings;
  loading: boolean;
  saving: boolean;
  error: string | null;
  update: (patch: SettingsPatch) => Promise<DesktopSettings>;
  setLocale: (locale: DesktopSettings["locale"]) => Promise<void>;
  refresh: () => Promise<void>;
}

const SettingsContext = React.createContext<SettingsContextValue | null>(null);

export interface SettingsProviderProps {
  bridge: {
    settingsGet(): Promise<DesktopSettings>;
    settingsUpdate(patch: SettingsPatch): Promise<DesktopSettings>;
    onEvent?<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  };
  initialSettings?: DesktopSettings;
  children: React.ReactNode;
}

export function SettingsProvider({
  bridge,
  initialSettings,
  children,
}: SettingsProviderProps) {
  const [settings, setSettings] = React.useState<DesktopSettings>(
    initialSettings ?? DEFAULT_SETTINGS,
  );
  const [loading, setLoading] = React.useState(!initialSettings);
  const [saving, setSaving] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const bridgeRef = React.useRef(bridge);
  bridgeRef.current = bridge;

  const refresh = React.useCallback(async () => {
    try {
      const next = await bridgeRef.current.settingsGet();
      setSettings(next);
      setError(null);
    } catch {
      setError("settings_load_failed");
    } finally {
      setLoading(false);
    }
  }, []);

  React.useEffect(() => {
    if (!initialSettings) {
      void refresh();
    }
    const subscribe = bridgeRef.current.onEvent;
    if (!subscribe) return undefined;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const handler = (payload: unknown) => {
      if (payload && typeof payload === "object" && "version" in payload) {
        setSettings(payload as DesktopSettings);
      }
    };
    void subscribe(SETTINGS_EVENTS.settingsChanged, handler).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [initialSettings, refresh]);

  const update = React.useCallback(async (patch: SettingsPatch): Promise<DesktopSettings> => {
    setSaving(true);
    try {
      const next = await bridgeRef.current.settingsUpdate(patch);
      setSettings(next);
      setError(null);
      return next;
    } catch {
      setError("settings_save_failed");
      throw new Error("settings_save_failed");
    } finally {
      setSaving(false);
    }
  }, []);

  const setLocale = React.useCallback(
    async (locale: DesktopSettings["locale"]) => {
      await update({ locale });
    },
    [update],
  );

  const value = React.useMemo<SettingsContextValue>(
    () => ({ settings, loading, saving, error, update, setLocale, refresh }),
    [settings, loading, saving, error, update, setLocale, refresh],
  );

  return <SettingsContext.Provider value={value}>{children}</SettingsContext.Provider>;
}

export function useSettings(): SettingsContextValue {
  const context = React.useContext(SettingsContext);
  if (!context) {
    throw new Error("useSettings must be used within SettingsProvider.");
  }
  return context;
}
