import * as React from "react";
import { createStudioI18n, type StudioI18n } from "./catalog";
import type { StudioLocale } from "./types";

const StudioI18nContext = React.createContext<StudioI18n | null>(null);

export interface StudioI18nProviderProps {
  locale: StudioLocale;
  children: React.ReactNode;
}

export function StudioI18nProvider({ locale, children }: StudioI18nProviderProps) {
  const value = React.useMemo(() => createStudioI18n(locale), [locale]);
  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale;
    }
  }, [locale]);
  return <StudioI18nContext.Provider value={value}>{children}</StudioI18nContext.Provider>;
}

export function useStudioI18n(): StudioI18n {
  const value = React.useContext(StudioI18nContext);
  if (!value) {
    throw new Error("useStudioI18n must be used within StudioI18nProvider.");
  }
  return value;
}
