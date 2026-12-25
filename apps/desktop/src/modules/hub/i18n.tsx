import * as React from "react";
import { createHubI18n, type HubI18n } from "./catalog";
import type { HubLocale } from "./types";

const I18nContext = React.createContext<HubI18n | null>(null);

export interface HubI18nProviderProps {
  locale: HubLocale;
  children: React.ReactNode;
}

export function HubI18nProvider({ locale, children }: HubI18nProviderProps) {
  const value = React.useMemo(() => createHubI18n(locale), [locale]);
  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale;
    }
  }, [locale]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useHubI18n(): HubI18n {
  const value = React.useContext(I18nContext);
  if (!value) {
    throw new Error("useHubI18n must be used within HubI18nProvider.");
  }
  return value;
}
