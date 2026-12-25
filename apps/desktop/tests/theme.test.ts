import { describe, expect, it, vi } from "vitest";
import { BUILT_IN_THEMES, getBuiltInTheme, themeToCssVariables } from "@atrium/tokens";
import { resolveTheme } from "@atrium/ui";

import {
  applyThemeVariables,
  bootstrapThemeBeforePaint,
  nativeThemeForResolved,
  syncThemeToNative,
} from "../src/lib/theme/native";

describe("theme-to-native-window plumbing", () => {
  it("maps every built-in theme to a validated native appearance and token background", () => {
    for (const theme of BUILT_IN_THEMES) {
      const resolved = resolveTheme(theme.id);
      const request = nativeThemeForResolved(resolved);
      expect(request.background).toBe(theme.tokens.surfaces["bg-window"]);
      expect(request.background).toMatch(/^#[0-9a-f]{6}$/i);
      expect(request.theme_id).toBe(theme.id);
      if (theme.id === "atrium-light") expect(request.appearance).toBe("light");
      else if (theme.id === "atrium-high-contrast") expect(request.appearance).toBe("high-contrast");
      else expect(request.appearance).toBe("dark");
    }
    expect(nativeThemeForResolved(resolveTheme("atrium-brand")).background).toBe(
      getBuiltInTheme("atrium-brand")!.tokens.surfaces["bg-window"],
    );
  });

  it("resolves system-follow to light or dark native themes", () => {
    const light = nativeThemeForResolved(resolveTheme("system", [], true));
    expect(light.appearance).toBe("light");
    expect(light.background).toBe(getBuiltInTheme("atrium-light")!.tokens.surfaces["bg-window"]);
    const dark = nativeThemeForResolved(resolveTheme("system", [], false));
    expect(dark.appearance).toBe("dark");
    expect(dark.background).toBe(getBuiltInTheme("atrium-dark")!.tokens.surfaces["bg-window"]);
  });

  it("applies cached theme CSS variables before React paints", () => {
    const light = getBuiltInTheme("atrium-light")!;
    const applied = bootstrapThemeBeforePaint({ theme_preference: "atrium-light" });
    expect(applied.id).toBe("atrium-light");
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-light");
    expect(document.documentElement.style.getPropertyValue("--atrium-brand")).toBe(
      light.tokens.brand.brand,
    );
    expect(document.documentElement.style.colorScheme).toBe("light");

    bootstrapThemeBeforePaint({ theme_preference: "system" }, document, true);
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-light");

    bootstrapThemeBeforePaint({ theme_preference: "system" }, document, false);
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");

    bootstrapThemeBeforePaint({ theme_preference: "custom-not-loaded" });
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");

    bootstrapThemeBeforePaint(null);
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-dark");
  });

  it("applies all token variables to a document root", () => {
    const theme = getBuiltInTheme("atrium-brand")!;
    applyThemeVariables(theme);
    const vars = themeToCssVariables(theme);
    for (const name of ["--atrium-brand", "--atrium-bg-window", "--atrium-focus-ring"]) {
      expect(document.documentElement.style.getPropertyValue(name)).toBe(vars[name]);
    }
    expect(document.documentElement.dataset.atriumTheme).toBe("atrium-brand");
  });

  it("pushes theme changes to native windows and persists the preference", async () => {
    const bridge = {
      windowSetTheme: vi.fn().mockResolvedValue(undefined),
      settingsUpdate: vi.fn().mockResolvedValue({}),
    };
    const resolved = resolveTheme("atrium-light");
    const request = await syncThemeToNative(bridge, resolved);
    expect(request.appearance).toBe("light");
    expect(request.background).toBe(getBuiltInTheme("atrium-light")!.tokens.surfaces["bg-window"]);
    expect(bridge.windowSetTheme).toHaveBeenCalledWith(request);
    expect(bridge.settingsUpdate).toHaveBeenCalledWith({
      theme_preference: "atrium-light",
      theme_appearance: "light",
      theme_background: request.background,
    });

    bridge.windowSetTheme.mockClear();
    bridge.settingsUpdate.mockClear();
    await syncThemeToNative(bridge, resolveTheme("atrium-dark"), { persistPreference: false });
    expect(bridge.windowSetTheme).toHaveBeenCalledTimes(1);
    expect(bridge.settingsUpdate).not.toHaveBeenCalled();
  });

  it("swallows native sync failures without breaking CSS theme application", async () => {
    const bridge = {
      windowSetTheme: vi.fn().mockRejectedValue(new Error("native unavailable")),
      settingsUpdate: vi.fn().mockRejectedValue(new Error("store unavailable")),
    };
    await expect(syncThemeToNative(bridge, resolveTheme("atrium-brand"))).resolves.toMatchObject({
      appearance: "dark",
    });
  });
});
