import { DEFAULT_THEME_ID, type Theme } from "../schema.js";
import { atriumDarkTheme } from "./atrium-dark.js";
import { atriumLightTheme } from "./atrium-light.js";
import { atriumBrandTheme } from "./atrium-brand.js";
import { atriumHighContrastTheme } from "./atrium-high-contrast.js";

export { atriumDarkTheme } from "./atrium-dark.js";
export { atriumLightTheme } from "./atrium-light.js";
export { atriumBrandTheme } from "./atrium-brand.js";
export { atriumHighContrastTheme } from "./atrium-high-contrast.js";
export { sharedGeometryTokens, annotationPalette } from "./shared.js";

export type BuiltInThemeId =
  | "atrium-dark"
  | "atrium-light"
  | "atrium-brand"
  | "atrium-high-contrast";

export const BUILT_IN_THEME_IDS: readonly BuiltInThemeId[] = [
  "atrium-dark",
  "atrium-light",
  "atrium-brand",
  "atrium-high-contrast",
];

/** Built-in themes in display order (Atrium Dark is the default). */
export const BUILT_IN_THEMES: readonly Theme[] = [
  atriumDarkTheme,
  atriumLightTheme,
  atriumBrandTheme,
  atriumHighContrastTheme,
];

/** Built-in themes keyed by id. */
export const BUILT_IN_THEME_MAP: Readonly<Record<BuiltInThemeId, Theme>> = {
  "atrium-dark": atriumDarkTheme,
  "atrium-light": atriumLightTheme,
  "atrium-brand": atriumBrandTheme,
  "atrium-high-contrast": atriumHighContrastTheme,
};

export const THEMES: readonly Theme[] = BUILT_IN_THEMES;

export function isBuiltInThemeId(id: string): id is BuiltInThemeId {
  return Object.prototype.hasOwnProperty.call(BUILT_IN_THEME_MAP, id);
}

export function getBuiltInTheme(id: string): Theme | undefined {
  if (!isBuiltInThemeId(id)) return undefined;
  return BUILT_IN_THEME_MAP[id];
}

/** Resolves a theme id against the built-in themes, falling back to default. */
export function getThemeOrDefault(id: string | undefined | null): Theme {
  if (id) {
    const theme = getBuiltInTheme(id);
    if (theme) return theme;
  }
  return BUILT_IN_THEME_MAP[DEFAULT_THEME_ID];
}

/** Pretty-prints a theme as canonical JSON theme data. */
export function themeToJson(theme: Theme, pretty = true): string {
  return JSON.stringify(theme, null, pretty ? 2 : undefined);
}
