import * as React from "react";
import { createCaptureI18n, type CaptureI18n } from "./catalog";
import type { CaptureLocale } from "./types";

const CaptureI18nContext = React.createContext<CaptureI18n | null>(null);

export interface CaptureI18nProviderProps {
  locale: CaptureLocale;
  children: React.ReactNode;
}

export function CaptureI18nProvider({ locale, children }: CaptureI18nProviderProps) {
  const value = React.useMemo(() => createCaptureI18n(locale), [locale]);
  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale === "cs" ? "cs" : "en";
    }
  }, [locale]);
  return <CaptureI18nContext.Provider value={value}>{children}</CaptureI18nContext.Provider>;
}

export function useCaptureI18n(): CaptureI18n {
  const value = React.useContext(CaptureI18nContext);
  if (!value) {
    throw new Error("useCaptureI18n must be used within CaptureI18nProvider.");
  }
  return value;
}
