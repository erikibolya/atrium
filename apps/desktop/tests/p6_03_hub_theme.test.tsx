import { readFileSync, readdirSync } from "node:fs";
import colors from "./fixtures/hub.theme.json";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  checkThemeContrast,
  contrastRatio,
  formatContrastRatio,
  getBuiltInTheme,
  lintNoRawColors,
  validateTheme,
} from "@atrium/tokens";
import { HubModule, createBrowserPreferencesCache } from "../src/modules/hub";
import {
  HubApiError,
  type AccountPreferencesView,
  type PreferencesCache,
  type ThemeDocument,
} from "../src/modules/hub/types";
import { createFakeHubApi, makePreferences } from "./p6_03_fakes";

function memoryCache(initial?: AccountPreferencesView): PreferencesCache {
  let stored: AccountPreferencesView | null = initial ? JSON.parse(JSON.stringify(initial)) : null;
  return {
    load: () => (stored ? JSON.parse(JSON.stringify(stored)) : null),
    save: (value) => {
      stored = JSON.parse(JSON.stringify(value)) as AccountPreferencesView;
    },
    clear: () => {
      stored = null;
    },
  };
}

const oceanDoc: ThemeDocument = {
  schemaVersion: 1,
  id: "custom-ocean",
  name: "Custom Ocean",
  description: "Cached custom theme",
  extends: "atrium-dark",
  tokens: {
    surfaces: colors.surfaces,
    brand: colors.brand,
  },
} as ThemeDocument;

describe("Hub theme settings and preferences sync", () => {
  it("applies cached custom theme and Czech locale immediately on offline startup", async () => {
    const user = userEvent.setup();
    const cached = makePreferences({
      revision: 5,
      theme_id: "custom-ocean",
      locale: "cs",
      custom_themes: [oceanDoc],
    });
    const api = createFakeHubApi();
    api.preferencesGetError = new HubApiError(0, { code: "network_error", message: "offline" });
    render(<HubModule api={api} preferencesCache={memoryCache(cached)} />);

    await waitFor(() =>
      expect(document.documentElement.dataset.atriumTheme).toBe("custom-ocean"),
    );
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(colors.brand.brand);
    expect(await screen.findByRole("tab", { name: /Motiv/ })).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: /Motiv/ }));
    expect(
      await screen.findByText("Offline — zobrazeny uložené předvolby."),
    ).toBeInTheDocument();
    expect(screen.getByText("Offline")).toBeInTheDocument();
    // Cached custom theme option remains selectable with swatch derived from token values.
    const option = document.querySelector('[data-theme-option="custom-ocean"]') as HTMLElement;
    expect(option).not.toBeNull();
    expect(within(option).getByRole("radio")).toBeChecked();
    expect(option).toHaveClass("border-brand", "bg-selected");
    expect(screen.queryByText(/Could not sync preferences/)).not.toBeInTheDocument();
    cleanup();

    // Offline without cache falls back to built-in default appearance.
    const noCacheApi = createFakeHubApi();
    noCacheApi.preferencesGetError = new HubApiError(0, {
      code: "network_error",
      message: "offline",
    });
    render(<HubModule api={noCacheApi} preferencesCache={memoryCache()} />);
    await screen.findByRole("tab", { name: /Theme/ });
    const dark = getBuiltInTheme("atrium-dark")!;
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
      dark.tokens.brand.brand,
    );
    await user.click(screen.getByRole("tab", { name: /Theme/ }));
    expect(
      await screen.findByText("Offline — using built-in default appearance."),
    ).toBeInTheDocument();
  });

  it("syncs server preferences to tokens/cache and saves theme, locale, density, accent and layout", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: {
        preferences: makePreferences({ revision: 4, theme_id: "atrium-light", locale: "en" }),
      },
    });
    const cache = memoryCache(makePreferences({ revision: 1, theme_id: "atrium-dark" }));
    const densities: string[] = [];
    render(<HubModule api={api} preferencesCache={cache} onPreferencesSynced={prefs => densities.push(prefs.density)} />);

    // Server preference replaces cached preference and is written back to cache.
    await waitFor(() =>
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-light"),
    );
    const light = getBuiltInTheme("atrium-light")!;
    expect(document.documentElement.style.getPropertyValue("--atrium-bg-window")).toBe(
      light.tokens.surfaces["bg-window"],
    );
    await waitFor(() => expect(cache.load()?.revision).toBe(4));
    expect(cache.load()?.theme_id).toBe("atrium-light");

    await user.click(screen.getByRole("tab", { name: /Theme/ }));
    await screen.findByRole("radiogroup", { name: "Select theme" });
    await user.click(screen.getByRole("radio", { name: /Atrium Brand/ }));
    await waitFor(() =>
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-brand"),
    );
    const brand = getBuiltInTheme("atrium-brand")!;
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
      brand.tokens.brand.brand,
    );
    await waitFor(() => expect(api.lastPutPreferencesInput?.theme_id).toBe("atrium-brand"));
    expect(api.lastPutPreferencesIfMatch).toBe(4);
    expect(cache.load()?.theme_id).toBe("atrium-brand");

    // Change locale, density, accent override and layout hints, then save.
    await user.selectOptions(screen.getByLabelText("Language"), "cs");
    await user.selectOptions(screen.getByLabelText("Density"), "comfortable");
    const accent = screen.getByLabelText("Accent override");
    await user.clear(accent);
    await user.type(accent, colors.accent);
    const inspectorWidth = screen.getByLabelText("Inspector width");
    await user.clear(inspectorWidth);
    await user.type(inspectorWidth, "360");
    const inspectorPercent = screen.getByLabelText("Inspector split %");
    await user.clear(inspectorPercent);
    await user.type(inspectorPercent, "65");
    expect(document.querySelector('[data-hub-view="theme"]')).toHaveAttribute("data-update-pending", "true");
    await user.click(screen.getByRole("button", { name: "Save preferences" }));

    await waitFor(() => {
      expect(api.state.preferences.locale).toBe("cs");
      expect(api.state.preferences.density).toBe("comfortable");
      expect(api.state.preferences.accent_override).toBe(colors.accent);
      expect(api.state.preferences.layout.inspector_width).toBe(360);
      expect(api.state.preferences.layout.inspector_percent).toBe(65);
    });
    const lastInput = api.lastPutPreferencesInput;
    expect(lastInput).toMatchObject({
      theme_id: "atrium-brand",
      locale: "cs",
      density: "comfortable",
      accent_override: colors.accent,
      layout: { inspector_width: 360, inspector_percent: 65 },
    });
    // Accent override applies to the root brand token and UI switches to Czech.
    await waitFor(() =>
      expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(colors.accent),
    );
    expect(await screen.findByRole("heading", { name: "Motiv a předvolby" })).toBeInTheDocument();
    expect(document.documentElement.lang).toBe("cs");
    await waitFor(() => expect(cache.load()?.locale).toBe("cs"));
    expect(densities.at(-1)).toBe("comfortable");
    expect(cache.load()?.layout.inspector_width).toBe(360);
    expect(document.querySelector('[data-hub-view="theme"]')).not.toHaveAttribute("data-update-pending", "true");
  });

  it("shows a revision conflict with the current revision and reloads server preferences", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi({
      state: { preferences: makePreferences({ revision: 2, theme_id: "atrium-dark" }) },
    });
    api.putPreferences = async (input, ifMatch) => {
      api.calls.push({ method: "putPreferences", args: [input, ifMatch] });
      throw new HubApiError(409, {
        code: "revision_conflict",
        message: "Resource revision does not match.",
        details: { revision: 5 },
      });
    };
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("tab", { name: /Theme/ }));
    await screen.findByRole("radiogroup", { name: "Select theme" });
    await user.click(screen.getByRole("radio", { name: /Atrium Light/ }));
    const conflict = await waitFor(() => {
      const node = document.querySelector('[data-theme-conflict="5"]') as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(conflict).toHaveAttribute("role", "alert");
    expect(conflict).toHaveTextContent(
      "These preferences were changed elsewhere (revision 5). Reload to get the latest version.",
    );
    // Server has a newer brand-theme revision; reload applies it and clears the conflict.
    api.state.preferences = makePreferences({ revision: 5, theme_id: "atrium-brand" });
    await user.click(screen.getByRole("button", { name: "Reload preferences" }));
    await waitFor(() =>
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-brand"),
    );
    await waitFor(() =>
      expect(document.querySelector('[data-theme-conflict="5"]')).toBeNull(),
    );
  });

  it("validates theme JSON, shows exact contrast ratios, imports/exports and saves synced custom themes", async () => {
    const user = userEvent.setup();
    const dark = getBuiltInTheme("atrium-dark")!;
    const api = createFakeHubApi({
      state: { preferences: makePreferences({ revision: 8, theme_id: "atrium-dark" }) },
    });
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await user.click(await screen.findByRole("tab", { name: /Theme/ }));
    await screen.findByRole("radiogroup", { name: "Select theme" });

    await user.click(screen.getByRole("button", { name: "New custom theme" }));
    const idInput = await screen.findByLabelText("Theme id");
    expect(idInput).toHaveValue("custom-theme-1");
    expect(screen.getByLabelText("Theme name")).toHaveValue("Custom theme 1");
    const editor = document.querySelector('[data-hub-view="theme"]');
    expect(editor).toHaveAttribute("data-update-pending", "true");
    // Live preview uses draft token values as scoped CSS custom properties.
    const preview = document.querySelector("[data-theme-preview]") as HTMLElement;
    expect(preview.style.getPropertyValue("--atrium-bg-window")).toBe(
      dark.tokens.surfaces["bg-window"],
    );
    expect(screen.getByText("All contrast checks pass.")).toBeInTheDocument();
    expect(document.querySelector('[data-theme-contrast="pass"]')).not.toBeNull();
    expect(screen.getByLabelText("surfaces.bg-window")).toHaveValue(dark.tokens.surfaces["bg-window"]);

    const jsonArea = screen.getByLabelText("Theme JSON");
    // Invalid JSON syntax.
    fireEvent.change(jsonArea, { target: { value: "{ not json" } });
    await user.click(screen.getByRole("button", { name: "Load JSON" }));
    expect(await screen.findByText("Theme JSON is not valid JSON.")).toBeInTheDocument();

    // Unknown token key rejected with validation errors.
    const unknown = JSON.parse(JSON.stringify(dark)) as {
      tokens: { surfaces: Record<string, string> };
    };
    unknown.tokens.surfaces["bg-window-typo"] = colors.unknown;
    fireEvent.change(jsonArea, { target: { value: JSON.stringify(unknown) } });
    await user.click(screen.getByRole("button", { name: "Load JSON" }));
    const errorBox = await waitFor(() => {
      const node = document.querySelector("[data-theme-validation-errors]") as HTMLElement | null;
      expect(node).not.toBeNull();
      return node as HTMLElement;
    });
    expect(errorBox).toHaveTextContent("Unknown token");
    expect(errorBox).toHaveTextContent("$.tokens.surfaces.bg-window-typo");

    // Valid JSON with a low-contrast token shows exact ratio warnings.
    const lowContrast = JSON.parse(JSON.stringify(dark)) as {
      id: string;
      name: string;
      tokens: { text: Record<string, string> };
    };
    lowContrast.id = "custom-low-contrast";
    lowContrast.name = "Low Contrast Custom";
    lowContrast.tokens.text["text-primary"] = colors.lowContrast;
    fireEvent.change(jsonArea, { target: { value: JSON.stringify(lowContrast) } });
    await user.click(screen.getByRole("button", { name: "Load JSON" }));
    await waitFor(() =>
      expect(document.querySelector('[data-theme-contrast="warnings"]')).not.toBeNull(),
    );
    expect(document.querySelector("[data-theme-validation-errors]")).toBeNull();
    expect(screen.getByLabelText("Theme id")).toHaveValue("custom-low-contrast");
    expect(screen.getByLabelText("surfaces.bg-window")).toHaveValue(
      dark.tokens.surfaces["bg-window"],
    );
    expect(screen.getByLabelText("text.text-primary")).toHaveValue(colors.lowContrast);
    const expectedFailure = screen.getByText(/text-primary on bg-window/);
    const parsed = validateTheme(lowContrast);
    expect(parsed.ok).toBe(true);
    if (parsed.ok) {
      const report = checkThemeContrast(parsed.theme);
      const firstFailure = report.results.find(
        (result) => !result.passes && result.foregroundToken === "text-primary" && result.backgroundToken === "bg-window",
      )!;
      const exact = formatContrastRatio(contrastRatio(colors.lowContrast, dark.tokens.surfaces["bg-window"]));
      expect(firstFailure).toBeDefined();
      expect(exact).toBe("1.50:1");
      expect(expectedFailure).toHaveTextContent(exact);
      expect(expectedFailure).toHaveTextContent("(required 4.50:1)");
    }
    expect((document.querySelector("[data-theme-preview]") as HTMLElement).style.getPropertyValue("--atrium-text-primary")).toBe(
      colors.lowContrast,
    );

    // Export JSON writes the canonical draft back to the textarea.
    await user.click(screen.getByRole("button", { name: "Export JSON" }));
    const exported = JSON.parse((screen.getByLabelText("Theme JSON") as HTMLTextAreaElement).value) as {
      schemaVersion: number;
      id: string;
      tokens: { surfaces: Record<string, string> };
    };
    expect(exported.schemaVersion).toBe(1);
    expect(exported.id).toBe("custom-low-contrast");
    expect(exported.tokens.surfaces["bg-window"]).toBe(dark.tokens.surfaces["bg-window"]);

    // Save custom theme syncs via preferences PUT and persists to server state/cache.
    await user.click(screen.getByRole("button", { name: "Save custom theme" }));
    expect(await screen.findByText("Custom theme saved")).toBeInTheDocument();
    await waitFor(() =>
      expect(api.state.preferences.custom_themes.some((theme) => theme.id === "custom-low-contrast")).toBe(true),
    );
    expect(api.lastPutPreferencesInput?.custom_themes[0]).toMatchObject({
      schemaVersion: 1,
      id: "custom-low-contrast",
      name: "Low Contrast Custom",
      appearance: "dark",
    });
    expect(
      api.lastPutPreferencesInput?.custom_themes[0]?.tokens?.text?.["text-primary"],
    ).toBe(colors.lowContrast);
    const customRow = document.querySelector('[data-custom-theme="custom-low-contrast"]') as HTMLElement;
    expect(customRow).not.toBeNull();
    expect(within(customRow).getByText("Low Contrast Custom")).toBeInTheDocument();
    expect(editor).not.toHaveAttribute("data-update-pending", "true");
    fireEvent.change(jsonArea, { target: { value: "{ partial import" } });
    expect(editor).toHaveAttribute("data-update-pending", "true");
    await user.click(screen.getByRole("button", { name: "Export JSON" }));
    expect(editor).not.toHaveAttribute("data-update-pending", "true");

    // Selecting the synced custom theme applies its tokens to the document root.
    await user.click(screen.getByRole("radio", { name: /Low Contrast Custom/ }));
    await waitFor(() =>
      expect(document.documentElement.dataset.atriumTheme).toBe("custom-low-contrast"),
    );
    expect(document.documentElement.style.getPropertyValue("--atrium-text-primary")).toBe(colors.lowContrast);
    expect(document.documentElement.style.getPropertyValue("--atrium-bg-window")).toBe(
      dark.tokens.surfaces["bg-window"],
    );
    await waitFor(() => expect(api.state.preferences.theme_id).toBe("custom-low-contrast"));

    // Reset restores built-in token values while keeping id/name; deleting the theme falls back.
    await user.click(screen.getByRole("button", { name: "Reset" }));
    expect(await screen.findByText("Draft reset to built-in")).toBeInTheDocument();
    expect(editor).toHaveAttribute("data-update-pending", "true");
    expect(screen.getByLabelText("surfaces.bg-window")).toHaveValue(
      dark.tokens.surfaces["bg-window"],
    );
    expect(screen.getByLabelText("Theme name")).toHaveValue("Low Contrast Custom");

    await user.click(within(document.querySelector('[data-custom-theme="custom-low-contrast"]') as HTMLElement).getByRole("button", { name: "Delete" }));
    expect(await screen.findByText("Custom theme removed")).toBeInTheDocument();
    await waitFor(() =>
      expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark"),
    );
    expect(api.state.preferences.custom_themes).toHaveLength(0);
  });

  it("keeps keyboard focus styles and reduced-motion conventions on Hub controls", async () => {
    const user = userEvent.setup();
    const api = createFakeHubApi();
    render(<HubModule api={api} preferencesCache={memoryCache()} />);
    await screen.findByText("Add receipt PDF export");
    const boardTab = screen.getByRole("tab", { name: /^Board/ });
    expect(boardTab).toHaveClass("focus-visible:ring-focus-ring", "motion-reduce:transition-none");
    const search = screen.getByLabelText("Search tasks");
    expect(search).toHaveClass("focus-visible:ring-focus-ring");
    await user.click(screen.getByRole("tab", { name: /Theme/ }));
    const themeTab = screen.getByRole("tab", { name: /Theme/ });
    expect(themeTab).toHaveClass("focus-visible:ring-focus-ring", "motion-reduce:transition-none");
    const radio = await screen.findByRole("radio", { name: /Atrium Dark/ });
    radio.focus();
    expect(radio).toHaveFocus();
    expect(radio.closest("label")).toHaveClass("focus-within:ring-focus-ring", "motion-reduce:transition-none");
    expect(screen.getByRole("button", { name: "Save preferences" })).toHaveClass(
      "focus-visible:ring-focus-ring",
      "motion-reduce:transition-none",
    );
  });

  it("caches non-secret preferences safely and contains no raw color literals in module sources", () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => {
        store.set(key, value);
      },
      removeItem: (key: string) => {
        store.delete(key);
      },
    };
    const cache = createBrowserPreferencesCache("atrium.hub.preferences.test", storage);
    expect(cache.load()).toBeNull();
    const prefs = makePreferences({ revision: 3, theme_id: "atrium-brand" });
    cache.save(prefs);
    expect(cache.load()).toEqual(prefs);
    storage.setItem("atrium.hub.preferences.test", "{broken");
    expect(cache.load()).toBeNull();
    cache.clear();
    expect(store.has("atrium.hub.preferences.test")).toBe(false);

    const here = path.dirname(fileURLToPath(import.meta.url));
    const moduleDir = path.resolve(here, "..", "src", "modules", "hub");
    const files = readdirSync(moduleDir).filter((file) => /\.(ts|tsx)$/.test(file));
    expect(files.length).toBeGreaterThan(5);
    const findings = files.flatMap((file) => {
      const source = readFileSync(path.join(moduleDir, file), "utf8");
      return lintNoRawColors(source).map(
        (finding) => `${file}:${finding.line}:${finding.column} ${finding.message}`,
      );
    });
    expect(findings).toEqual([]);
    const allSources = files
      .filter((file) => file.endsWith(".tsx"))
      .map((file) => readFileSync(path.join(moduleDir, file), "utf8"))
      .join("\n");
    expect(allSources).toContain("motion-reduce:transition-none");
    expect(allSources).toContain("focus-visible:ring-focus-ring");
  });
});
