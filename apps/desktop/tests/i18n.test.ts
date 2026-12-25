import { describe, expect, it } from "vitest";

import {
  CATALOGS,
  catalogCompleteness,
  formatDateTime,
  formatNumber,
  formatTime,
  intlLocale,
  interpolate,
  translate,
} from "../src/lib/i18n";

function placeholders(template: string): string[] {
  return [...template.matchAll(/\{(\w+)\}/g)].map((match) => match[1]!).sort();
}

describe("EN/CS i18n catalogs", () => {
  it("has identical key sets in both locales with no empty values", () => {
    const report = catalogCompleteness();
    for (const entry of report) {
      expect(entry.missing).toEqual([]);
      expect(entry.extra).toEqual([]);
    }
    for (const locale of ["en", "cs"] as const) {
      const catalog = CATALOGS[locale];
      expect(Object.keys(catalog).length).toBeGreaterThan(120);
      for (const [key, value] of Object.entries(catalog)) {
        expect(value.trim(), `${locale}:${key}`).not.toBe("");
      }
    }
  });

  it("keeps interpolation placeholders aligned between EN and CS", () => {
    for (const key of Object.keys(CATALOGS.en) as Array<keyof typeof CATALOGS.en>) {
      expect(placeholders(CATALOGS.cs[key]), key).toEqual(placeholders(CATALOGS.en[key]));
    }
  });

  it("actually localizes shell/auth/notification strings into Czech", () => {
    expect(translate("en", "settings.title")).toBe("Settings");
    expect(translate("cs", "settings.title")).toBe("Nastavení");
    expect(translate("en", "auth.login.title")).toBe("Sign in to Atrium");
    expect(translate("cs", "auth.login.title")).toBe("Přihlásit se do Atria");
    expect(translate("en", "connection.live")).toBe("Live updates");
    expect(translate("cs", "connection.live")).toBe("Živé aktualizace");
    expect(translate("cs", "shell.account.label", { name: "Erik" })).toBe("Účet: Erik");
    expect(translate("cs", "shell.notifications.label", { count: 3 })).toContain("3");
    expect(translate("en", "notifications.kind.review_ready.title")).toBe("Review ready");
    expect(translate("cs", "notifications.kind.review_ready.title")).toBe("Připraveno k recenzi");
  });

  it("falls back to English and then the key for missing messages", () => {
    expect(translate("cs", "settings.title")).not.toBe("settings.title");
    expect(translate("en", "unknown.key")).toBe("unknown.key");
    expect(translate("cs", "shell.project.switch", { project: "Checkout" })).toBe(
      "Přepnout projekt (aktuální: Checkout)",
    );
  });

  it("interpolates named parameters safely", () => {
    expect(interpolate("Hello {name}, {count} items", { name: "Erik", count: 2 })).toBe(
      "Hello Erik, 2 items",
    );
    expect(interpolate("Keep {missing}", { name: "x" })).toBe("Keep {missing}");
    expect(interpolate("No params")).toBe("No params");
  });

  it("formats dates and numbers per locale", () => {
    expect(intlLocale("en")).toBe("en-US");
    expect(intlLocale("cs")).toBe("cs-CZ");
    const timestamp = "2026-12-16T10:00:00.000Z";
    expect(formatNumber("en", 12345)).toBe("12,345");
    expect(formatNumber("cs", 12345)).toBe("12\u00a0345");
    expect(formatDateTime("en", timestamp)).not.toBe(formatDateTime("cs", timestamp));
    expect(formatDateTime("en", "not-a-date")).toBe("—");
    expect(formatTime("cs", "not-a-date")).toBe("—");
    expect(formatNumber("en", Number.NaN)).toBe("—");
  });
});
