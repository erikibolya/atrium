/**
 * Theme-to-native-window plumbing and pre-paint bootstrap.
 *
 * Theme variables come from `@atrium/tokens`; no raw colour literals live here. The resolved
 * theme is mapped to a validated `{ appearance, background }` payload for Tauri native windows
 * (`window_set_theme`) and applied to the document before React paints.
 */

import {
  DEFAULT_THEME_ID,
  getBuiltInTheme,
  themeToCssVariables,
  type Theme,
} from "@atrium/tokens";
import type { ResolvedTheme } from "@atrium/ui";
import type { DesktopSettings, NativeThemeRequest, ThemeAppearance } from "../runtime/types";

const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;

export function toThemeAppearance(theme: Theme): ThemeAppearance {
  if (theme.appearance === "light") return "light";
  if (theme.appearance === "high-contrast") return "high-contrast";
  return "dark";
}

function normaliseHex(value: string): string | null {
  return HEX_COLOR.test(value) ? value : null;
}

/** Maps a resolved UI theme to the validated native window theme request. */
export function nativeThemeForResolved(resolved: ResolvedTheme): NativeThemeRequest {
  const background =
    normaliseHex(resolved.theme.tokens.surfaces["bg-window"]) ??
    resolved.theme.tokens.surfaces["bg-panel"];
  if (!normaliseHex(background)) {
    // Tokens are validated themes, so this should be unreachable; fall back to dark window.
    const fallback = getBuiltInTheme(DEFAULT_THEME_ID)!;
    return {
      appearance: "dark",
      background: fallback.tokens.surfaces["bg-window"],
      theme_id: resolved.themeId,
    };
  }
  return {
    appearance: toThemeAppearance(resolved.theme),
    background,
    theme_id: resolved.themeId,
  };
}

/** Applies a resolved theme to a document root without touching localStorage/secrets. */
export function applyThemeVariables(theme: Theme, doc: Document = document): void {
  const root = doc.documentElement;
  root.dataset.atriumTheme = theme.id;
  root.style.colorScheme = theme.appearance === "light" ? "light" : "dark";
  for (const [name, value] of Object.entries(themeToCssVariables(theme))) {
    root.style.setProperty(name, value);
  }
}

/**
 * Cached theme bootstrap called before React renders to avoid a flash of the wrong theme.
 * Only built-in themes are available before custom theme sync (P6-03); unknown preferences
 * resolve to Atrium Dark.
 */
export function bootstrapThemeBeforePaint(
  settings: Pick<DesktopSettings, "theme_preference"> | null | undefined,
  doc: Document = document,
  prefersLight = false,
): Theme {
  const preference = settings?.theme_preference ?? DEFAULT_THEME_ID;
  const resolvedId =
    preference === "system"
      ? prefersLight
        ? "atrium-light"
        : "atrium-dark"
      : preference;
  const theme = getBuiltInTheme(resolvedId) ?? getBuiltInTheme(DEFAULT_THEME_ID)!;
  applyThemeVariables(theme, doc);
  return theme;
}

export interface NativeThemeBridge {
  windowSetTheme(request: NativeThemeRequest): Promise<void>;
  settingsUpdate(patch: {
    theme_preference?: string;
    theme_appearance?: ThemeAppearance;
    theme_background?: string;
  }): Promise<unknown>;
}

/**
 * Pushes a theme change to native windows and persists the non-secret preference. Errors are
 * swallowed so a theme update can never break the UI; the caller may surface a toast.
 */
export async function syncThemeToNative(
  bridge: Pick<NativeThemeBridge, "windowSetTheme" | "settingsUpdate">,
  resolved: ResolvedTheme,
  options: { persistPreference?: boolean } = {},
): Promise<NativeThemeRequest> {
  const request = nativeThemeForResolved(resolved);
  try {
    await bridge.windowSetTheme(request);
  } catch {
    // Native theme sync is best effort; CSS variables are already applied.
  }
  if (options.persistPreference !== false) {
    try {
      await bridge.settingsUpdate({
        theme_preference: resolved.preference,
        theme_appearance: request.appearance,
        theme_background: request.background,
      });
    } catch {
      // Persisting the preference is best effort; keep the running theme.
    }
  }
  return request;
}
