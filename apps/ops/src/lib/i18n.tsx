import * as React from "react";
import { createOpsI18n, type OpsI18n } from "./catalog";
import type { OpsLocale } from "./types";

const I18nContext = React.createContext<OpsI18n | null>(null);

export function OpsI18nProvider({
  locale,
  children,
}: {
  locale: OpsLocale;
  children: React.ReactNode;
}) {
  const value = React.useMemo(() => createOpsI18n(locale), [locale]);
  React.useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale;
    }
  }, [locale]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useOpsI18n(): OpsI18n {
  const value = React.useContext(I18nContext);
  if (!value) {
    throw new Error("useOpsI18n must be used within OpsI18nProvider.");
  }
  return value;
}
