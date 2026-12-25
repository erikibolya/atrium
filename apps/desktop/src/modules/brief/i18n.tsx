import * as React from "react";

import { createBriefI18n, type BriefI18n } from "./catalog";
import type { BriefLocale } from "./types";

const BriefI18nContext = React.createContext<BriefI18n | null>(null);

export interface BriefI18nProviderProps {
  locale: BriefLocale;
  children: React.ReactNode;
}

export function BriefI18nProvider({ locale, children }: BriefI18nProviderProps) {
  const value = React.useMemo(() => createBriefI18n(locale), [locale]);
  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale === "cs" ? "cs" : "en";
    }
  }, [locale]);
  return <BriefI18nContext.Provider value={value}>{children}</BriefI18nContext.Provider>;
}

export function useBriefI18n(): BriefI18n {
  const value = React.useContext(BriefI18nContext);
  if (!value) {
    throw new Error("useBriefI18n must be used within BriefI18nProvider.");
  }
  return value;
}
