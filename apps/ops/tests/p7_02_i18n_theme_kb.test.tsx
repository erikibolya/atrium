import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  BUILT_IN_THEMES,
  getBuiltInTheme,
  lintNoRawColors,
  themeToCssVariables,
} from "@atrium/tokens";
import { OpsApp } from "../src/app/OpsApp";
import { catalogs, createOpsI18n, cs, en, type OpsMessageKey } from "../src/lib/catalog";
import {
  createFakeApi,
  createPreferencesCache,
  customThemeDocument,
  emptyPreferences,
  networkError,
  themeBrandValue,
} from "./fakes";
import type {
  AccountPreferencesView,
  UpdatePreferencesRequest,
} from "../src/lib/types";

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function placeholders(template: string): string[] {
  return [...template.matchAll(/\{(\w+)\}/g)].map((match) => match[1]!).sort();
}

describe("Ops i18n catalogs and formatting", () => {
  it("has complete EN/CS catalogs with matching placeholders", () => {
    const enKeys = Object.keys(en).sort();
    const csKeys = Object.keys(cs).sort();
    expect(csKeys).toEqual(enKeys);
    expect(Object.keys(catalogs.en).sort()).toEqual(enKeys);
    for (const key of enKeys as OpsMessageKey[]) {
      expect(en[key].trim().length).toBeGreaterThan(0);
      expect(cs[key].trim().length).toBeGreaterThan(0);
      expect(placeholders(cs[key])).toEqual(placeholders(en[key]));
    }
    expect(enKeys.length).toBeGreaterThan(200);
  });

  it("localizes numbers, durations, bytes, percentages and dates", () => {
    const english = createOpsI18n("en");
    const czech = createOpsI18n("cs");
    expect(english.formatNumber(1234.5, 1)).toBe("1,234.5");
    expect(czech.formatNumber(1234.5, 1).replace(/\s/g, " ")).toBe("1 234,5");
    expect(english.formatDuration(90_000)).toBe("1.5 min");
    expect(czech.formatDuration(90_000)).toBe("1,5 min");
    expect(english.formatBytes(1536)).toBe("1.5 KiB");
    expect(czech.formatBytes(1536)).toBe("1,5 KiB");
    expect(english.formatPercentFromBps(1250)).toBe("12.5%");
    expect(czech.formatPercentFromBps(1250)).toBe("12,5 %");
    expect(english.formatMeasured(1, "boolean")).toBe("Failing");
    expect(czech.formatMeasured(0, "boolean")).toBe("OK");
    expect(english.formatDateTime("2026-12-15T12:35:00.000Z")).toContain("2026");
    expect(czech.formatDateTime("2026-12-15T12:35:00.000Z")).not.toBe(
      english.formatDateTime("2026-12-15T12:35:00.000Z"),
    );
    expect(english.t("alerts.summary", { normal: 7, warning: 1, critical: 1 })).toBe(
      "Normal 7 · Warning 1 · Critical 1",
    );
    expect(czech.t("overview.title")).toBe("Přehled");
  });

  it("renders Czech UI and applies cached custom theme tokens", async () => {
    const preferences: AccountPreferencesView = {
      ...emptyPreferences(),
      theme_id: "ops-custom",
      locale: "cs",
      custom_themes: [customThemeDocument()],
    };
    const cache = createPreferencesCache(preferences);
    const api = createFakeApi({
      getPreferences: vi.fn().mockResolvedValue({ preferences }),
      putPreferences: vi.fn(async (input) => ({
        preferences: { ...input, revision: 3, custom_themes: preferences.custom_themes },
      })),
    });
    render(
      <OpsApp api={api} initialView="overview" preferencesCache={cache} />,
    );
    expect(await screen.findByTestId("ops-shell")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Přehled" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Workeři a služby" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Přehled" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Jazyk" })).toHaveValue("cs");
    await waitFor(() => {
      expect(document.documentElement.dataset.atriumTheme).toBe("ops-custom");
    });
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
      themeBrandValue(),
    );
  });
});

describe("Ops theme selection and preferences sync", () => {
  it("snapshots built-in theme tokens and syncs theme changes through P6-03 preferences", async () => {
    const user = userEvent.setup();
    for (const theme of BUILT_IN_THEMES) {
      const preferences: AccountPreferencesView = {
        ...emptyPreferences(),
        theme_id: theme.id,
      };
      const cache = createPreferencesCache(preferences);
      const api = createFakeApi({
        getPreferences: vi.fn().mockResolvedValue({ preferences }),
      });
      const { unmount } = render(
        <OpsApp api={api} initialView="overview" preferencesCache={cache} />,
      );
      await screen.findByTestId("ops-shell");
      await waitFor(() => {
        expect(document.documentElement.dataset.atriumTheme).toBe(theme.id);
      });
      const vars = themeToCssVariables(theme);
      expect(
        document.documentElement.style.getPropertyValue("--atrium-bg-window"),
      ).toBe(vars["--atrium-bg-window"]);
      unmount();
    }

    const initial: AccountPreferencesView = { ...emptyPreferences(), revision: 2 };
    const cache = createPreferencesCache(initial);
    const saved = vi.fn(
      async (input: UpdatePreferencesRequest, _expectedRevision: number) => ({
        preferences: {
          schema_version: 1,
          revision: 3,
          theme_id: input.theme_id,
          ...(input.accent_override ? { accent_override: input.accent_override } : {}),
          density: input.density,
          locale: input.locale,
          layout: input.layout,
          custom_themes: input.custom_themes,
        },
      }),
    );
    const api = createFakeApi({
      getPreferences: vi.fn().mockResolvedValue({ preferences: initial }),
      putPreferences: saved,
    });
    render(<OpsApp api={api} initialView="overview" preferencesCache={cache} />);
    await screen.findByTestId("ops-shell");
    await user.selectOptions(screen.getByRole("combobox", { name: "Theme" }), "atrium-light");
    await waitFor(() => {
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-light");
    });
    await waitFor(() => {
      expect(saved).toHaveBeenCalled();
    });
    expect(saved.mock.calls[0]?.[0]).toMatchObject({
      theme_id: "atrium-light",
      schema_version: 1,
    });
    expect(saved.mock.calls[0]?.[1]).toBe(2);
    expect(cache.stored?.theme_id).toBe("atrium-light");
  });

  it("falls back to local cache when preference sync fails and keeps the theme applied", async () => {
    const user = userEvent.setup();
    const initial: AccountPreferencesView = { ...emptyPreferences(), revision: 2 };
    const cache = createPreferencesCache(initial);
    const api = createFakeApi({
      getPreferences: vi.fn().mockRejectedValue(networkError()),
      putPreferences: vi.fn().mockRejectedValue(networkError()),
    });
    render(<OpsApp api={api} initialView="overview" preferencesCache={cache} />);
    await screen.findByTestId("ops-shell");
    await user.selectOptions(screen.getByRole("combobox", { name: "Theme" }), "atrium-brand");
    await waitFor(() => {
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-brand");
    });
    expect(cache.stored?.theme_id).toBe("atrium-brand");
    expect(
      await screen.findByText("Saved locally; server sync unavailable."),
    ).toBeInTheDocument();
  });

  it("keeps the accent override token in sync with the selected theme", async () => {
    const preferences: AccountPreferencesView = {
      ...emptyPreferences(),
      theme_id: "atrium-dark",
      accent_override: themeBrandValue(),
    };
    const api = createFakeApi({
      getPreferences: vi.fn().mockResolvedValue({ preferences }),
    });
    render(
      <OpsApp
        api={api}
        initialView="overview"
        preferencesCache={createPreferencesCache(preferences)}
      />,
    );
    await screen.findByTestId("ops-shell");
    await waitFor(() => {
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");
    });
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
      themeBrandValue(),
    );
    const darkTheme = getBuiltInTheme("atrium-dark");
    expect(themeToCssVariables(darkTheme!)["--atrium-brand"]).not.toBeUndefined();
  });
});

describe("Ops accessibility, theme CSS and static asset hygiene", () => {
  it("provides skip link, focusable rail controls and reduced-motion CSS", async () => {
    const api = createFakeApi();
    render(<OpsApp api={api} initialView="overview" preferencesCache={createPreferencesCache()} />);
    await screen.findByTestId("ops-shell");
    const skip = screen.getByRole("link", { name: "Skip to main content" });
    expect(skip).toHaveAttribute("href", "#ops-main");
    expect(document.getElementById("ops-main")).toHaveAttribute("tabindex", "-1");
    const rail = screen.getByRole("navigation", { name: "Ops sections" });
    const buttons = rail.querySelectorAll("button");
    expect(buttons.length).toBe(10);
    expect(rail.querySelector('[data-slot="activity-rail-toggle"]')).not.toBeNull();
    for (const button of buttons) {
      expect(button.className).toContain("focus-visible:ring-2");
    }
    const css = fs.readFileSync(path.join(rootDir, "src/styles.css"), "utf8");
    expect(css).toContain("prefers-reduced-motion: reduce");
    expect(css).toContain("var(--atrium-bg-window)");
    expect(css).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
  });

  it("has no raw color literals in Ops source or tests", () => {
    const files: string[] = [];
    const walk = (directory: string) => {
      for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
        const full = path.join(directory, entry.name);
        if (entry.isDirectory()) {
          if (["node_modules", "dist"].includes(entry.name)) continue;
          walk(full);
        } else if (/\.(ts|tsx|css|html)$/.test(entry.name)) {
          files.push(full);
        }
      }
    };
    walk(path.join(rootDir, "src"));
    walk(path.join(rootDir, "tests"));
    expect(files.length).toBeGreaterThan(10);
    for (const file of files) {
      const findings = lintNoRawColors(fs.readFileSync(file, "utf8"));
      expect(findings, `${path.relative(rootDir, file)}: ${JSON.stringify(findings)}`).toEqual([]);
    }
  });

  const distDir = path.join(rootDir, "dist");
  const indexPath = path.join(distDir, "index.html");
  const optionalBuild = process.env.ATRIUM_OPS_REQUIRE_DIST !== "1";
  it.skipIf(optionalBuild && !fs.existsSync(indexPath))("builds a CSP-compatible static shell with no inline scripts, sources or secrets", () => {
    expect(fs.existsSync(indexPath), "Missing apps/ops/dist/index.html; build Ops before testing").toBe(true);
    const html = fs.readFileSync(indexPath, "utf8");
    expect(html).toMatch(/<script type="module"[^>]+src="\/ops\/assets\/[^"]+"/);
    expect(html).not.toMatch(/<script(?![^>]*\bsrc=)[^>]*>/i);
    expect(html).not.toMatch(/<style\b/i);
    expect(html).not.toMatch(/\son[a-z]+=/i);
    expect(html).not.toMatch(/https?:\/\//i);
    const assetsDir = path.join(distDir, "assets");
    for (const file of fs.readdirSync(assetsDir)) {
      expect(file.endsWith(".map")).toBe(false);
      const content = fs.readFileSync(path.join(assetsDir, file), "utf8");
      expect(content).not.toMatch(/sourceMappingURL/);
      expect(content).not.toMatch(/atr_pat_[A-Za-z0-9_]{10,}/);
      expect(content).not.toMatch(/atr_agt_[A-Za-z0-9_]{10,}/);
      expect(content).not.toMatch(/postgres:\/\/[^\s"']+:[^\s"']+@/);
      expect(content).not.toMatch(/TEST_[A-Z_]*SECRET/);
      expect(content).not.toMatch(/eval\(/);
    }
  });
});
