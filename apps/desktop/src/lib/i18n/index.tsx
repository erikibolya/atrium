import * as React from "react";

import { CATALOGS, DEFAULT_LOCALE, LOCALES, type Locale, type MessageKey } from "./catalogs";

export { CATALOGS, DEFAULT_LOCALE, LOCALES, MESSAGES } from "./catalogs";
export type { Locale, MessageKey, MessageCatalog } from "./catalogs";

export type MessageParams = Record<string, string | number>;

/** Locale used for Intl formatting (EN-US / CS-CZ). */
export function intlLocale(locale: Locale): string {
  return locale === "cs" ? "cs-CZ" : "en-US";
}

/** Interpolates `{name}` placeholders; missing params are left intact rather than throwing. */
export function interpolate(template: string, params?: MessageParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, key: string) =>
    Object.prototype.hasOwnProperty.call(params, key) ? String(params[key]) : match,
  );
}

/** Translates a message key in a locale; falls back to EN then the key itself. */
export function translate(locale: Locale, key: MessageKey | string, params?: MessageParams): string {
  const catalog = CATALOGS[locale] ?? CATALOGS[DEFAULT_LOCALE];
  const template =
    (catalog as Record<string, string>)[key] ??
    (CATALOGS[DEFAULT_LOCALE] as Record<string, string>)[key] ??
    key;
  return interpolate(template, params);
}

function parseDate(value: Date | string | number): Date | null {
  const date = value instanceof Date ? value : new Date(value);
  return Number.isNaN(date.getTime()) ? null : date;
}

/** Locale date/time formatting (short). Invalid input returns an em dash. */
export function formatDateTime(locale: Locale, value: Date | string | number): string {
  const date = parseDate(value);
  if (!date) return "—";
  try {
    return new Intl.DateTimeFormat(intlLocale(locale), {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(date);
  } catch {
    return date.toISOString();
  }
}

/** Locale time-only formatting. */
export function formatTime(locale: Locale, value: Date | string | number): string {
  const date = parseDate(value);
  if (!date) return "—";
  try {
    return new Intl.DateTimeFormat(intlLocale(locale), { timeStyle: "short" }).format(date);
  } catch {
    return date.toISOString();
  }
}

/** Locale number formatting. */
export function formatNumber(locale: Locale, value: number): string {
  if (!Number.isFinite(value)) return "—";
  try {
    return new Intl.NumberFormat(intlLocale(locale)).format(value);
  } catch {
    return String(value);
  }
}

/** Returns catalog keys missing from another locale (used by key-completeness tests). */
export function catalogCompleteness(): { locale: Locale; missing: string[]; extra: string[] }[] {
  const baseKeys = Object.keys(CATALOGS.en).sort();
  return LOCALES.map((locale) => {
    const keys = Object.keys(CATALOGS[locale]).sort();
    const baseSet = new Set(baseKeys);
    const localeSet = new Set(keys);
    return {
      locale,
      missing: baseKeys.filter((key) => !localeSet.has(key)),
      extra: keys.filter((key) => !baseSet.has(key)),
    };
  });
}

export interface I18nContextValue {
  locale: Locale;
  setLocale: (locale: Locale) => void;
  t: (key: MessageKey | string, params?: MessageParams) => string;
  formatDate: (value: Date | string | number) => string;
  formatTime: (value: Date | string | number) => string;
  formatNumber: (value: number) => string;
}

const I18nContext = React.createContext<I18nContextValue | null>(null);

export interface I18nProviderProps {
  children: React.ReactNode;
  locale: Locale;
  onLocaleChange?: (locale: Locale) => void;
}

export function I18nProvider({ children, locale, onLocaleChange }: I18nProviderProps) {
  const value = React.useMemo<I18nContextValue>(() => {
    const safeLocale: Locale = LOCALES.includes(locale) ? locale : DEFAULT_LOCALE;
    return {
      locale: safeLocale,
      setLocale: (next) => onLocaleChange?.(next),
      t: (key, params) => translate(safeLocale, key, params),
      formatDate: (value) => formatDateTime(safeLocale, value),
      formatTime: (value) => formatTime(safeLocale, value),
      formatNumber: (value) => formatNumber(safeLocale, value),
    };
  }, [locale, onLocaleChange]);
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const context = React.useContext(I18nContext);
  if (!context) {
    throw new Error("useI18n must be used within an I18nProvider from apps/desktop.");
  }
  return context;
}
