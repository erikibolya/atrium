import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  BUILT_IN_THEMES,
  DEFAULT_THEME_ID,
  getBuiltInTheme,
  themeToCssVariables,
  validateTheme,
  type Theme,
  type ThemeAppearance,
  type ThemeInput,
} from "@atrium/tokens";

/** Preference value for following the OS light/dark appearance. */
export const SYSTEM_THEME_PREFERENCE = "system" as const;
export type SystemThemePreference = typeof SYSTEM_THEME_PREFERENCE;
/** Built-in theme id, a custom theme id, or `"system"`. */
export type ThemePreference = string;

export type CustomThemeInput = Theme | ThemeInput;

export interface ResolvedTheme {
  /** Stored preference: a theme id or `"system"`. */
  preference: ThemePreference;
  /** Concrete theme id currently applied to the document. */
  themeId: string;
  /** Fully resolved theme (custom themes are validated/resolved with extends). */
  theme: Theme;
  /** True when the preference follows `prefers-color-scheme`. */
  isSystem: boolean;
}

export interface ThemeContextValue {
  preference: ThemePreference;
  resolvedThemeId: string;
  theme: Theme;
  isSystem: boolean;
  builtInThemes: readonly Theme[];
  customThemes: readonly Theme[];
  themes: readonly Theme[];
  setPreference: (preference: ThemePreference) => void;
  /** Alias for setPreference. */
  setTheme: (preference: ThemePreference) => void;
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

/** Returns true when the OS/browser currently prefers a light color scheme. */
export function systemPrefersLight(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  try {
    return window.matchMedia("(prefers-color-scheme: light)").matches;
  } catch {
    return false;
  }
}

/** Resolves the concrete built-in theme used for system-follow. */
export function resolveSystemThemeId(prefersLight: boolean): "atrium-light" | "atrium-dark" {
  return prefersLight ? "atrium-light" : "atrium-dark";
}

/**
 * Validates and resolves optional custom themes. Invalid entries are ignored
 * (never allowed to break startup) after being reported through `onInvalid`.
 */
export function normalizeCustomThemes(
  inputs: readonly CustomThemeInput[] | undefined,
  onInvalid?: (input: CustomThemeInput, errors: string[]) => void,
): Theme[] {
  if (!inputs || inputs.length === 0) return [];
  const resolved: Theme[] = [];
  const seen = new Set<string>(BUILT_IN_THEMES.map((theme) => theme.id));
  for (const input of inputs) {
    const result = validateTheme(input);
    if (!result.ok) {
      onInvalid?.(
        input,
        result.errors.map((error) => `${error.path}: ${error.message}`),
      );
      continue;
    }
    if (seen.has(result.theme.id)) continue;
    seen.add(result.theme.id);
    resolved.push(result.theme);
  }
  return resolved;
}

/** Resolves a preference to a concrete theme. Falls back to Atrium Dark. */
export function resolveTheme(
  preference: ThemePreference,
  customThemes: readonly Theme[] = [],
  prefersLight = false,
): ResolvedTheme {
  const isSystem = preference === SYSTEM_THEME_PREFERENCE;
  const effectiveId = isSystem ? resolveSystemThemeId(prefersLight) : preference;
  const custom = customThemes.find((theme) => theme.id === effectiveId);
  const theme = custom ?? getBuiltInTheme(effectiveId) ?? getBuiltInTheme(DEFAULT_THEME_ID)!;
  return {
    preference,
    themeId: theme.id,
    theme,
    isSystem,
  };
}

/**
 * Applies a resolved theme to a document root: sets `data-atrium-theme`, the
 * color scheme and all `--atrium-*` custom properties (built-in and custom).
 */
export function applyThemeToDocument(theme: Theme, doc: Document = document): void {
  const root = doc.documentElement;
  root.dataset.atriumTheme = theme.id;
  root.style.colorScheme = theme.appearance === "light" ? "light" : "dark";
  const variables = themeToCssVariables(theme);
  for (const [name, value] of Object.entries(variables)) {
    root.style.setProperty(name, value);
  }
}

export interface ThemeProviderProps {
  children: ReactNode;
  /** Initial/controlled preference. Defaults to `atrium-dark`. */
  defaultTheme?: ThemePreference;
  /** Controlled preference (optional). */
  preference?: ThemePreference;
  onPreferenceChange?: (preference: ThemePreference) => void;
  /** Custom theme definitions (validated with @atrium/tokens). */
  customThemes?: readonly CustomThemeInput[];
  /** Called whenever the applied theme changes. */
  onThemeChange?: (resolved: ResolvedTheme) => void;
  /** Called when a custom theme fails validation. */
  onInvalidCustomTheme?: (input: CustomThemeInput, errors: string[]) => void;
  /** Target document (defaults to global document; useful in tests). */
  document?: Document;
}

export function ThemeProvider({
  children,
  defaultTheme = DEFAULT_THEME_ID,
  preference: controlledPreference,
  onPreferenceChange,
  customThemes,
  onThemeChange,
  onInvalidCustomTheme,
  document: targetDocument,
}: ThemeProviderProps) {
  const [uncontrolledPreference, setUncontrolledPreference] = useState<ThemePreference>(
    defaultTheme,
  );
  const preference = controlledPreference ?? uncontrolledPreference;
  const [prefersLight, setPrefersLight] = useState<boolean>(() => systemPrefersLight());

  const normalizedCustom = useMemo(
    () => normalizeCustomThemes(customThemes, onInvalidCustomTheme),
    [customThemes, onInvalidCustomTheme],
  );

  const resolved = useMemo(
    () => resolveTheme(preference, normalizedCustom, prefersLight),
    [preference, normalizedCustom, prefersLight],
  );

  const setPreference = useCallback(
    (next: ThemePreference) => {
      if (controlledPreference === undefined) {
        setUncontrolledPreference(next);
      }
      onPreferenceChange?.(next);
    },
    [controlledPreference, onPreferenceChange],
  );

  // Follow OS appearance changes while the "system" preference is active.
  useEffect(() => {
    if (preference !== SYSTEM_THEME_PREFERENCE) return;
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const query = window.matchMedia("(prefers-color-scheme: light)");
    setPrefersLight(query.matches);
    const handleChange = (event: MediaQueryListEvent) => setPrefersLight(event.matches);
    if (typeof query.addEventListener === "function") {
      query.addEventListener("change", handleChange);
      return () => query.removeEventListener("change", handleChange);
    }
    if (typeof query.addListener === "function") {
      query.addListener(handleChange);
      return () => query.removeListener(handleChange);
    }
    return undefined;
  }, [preference]);

  const doc = targetDocument ?? (typeof document !== "undefined" ? document : undefined);
  useLayoutEffect(() => {
    if (!doc) return;
    applyThemeToDocument(resolved.theme, doc);
  }, [doc, resolved.theme]);

  const onThemeChangeRef = useRef(onThemeChange);
  onThemeChangeRef.current = onThemeChange;
  useEffect(() => {
    onThemeChangeRef.current?.(resolved);
  }, [resolved]);

  const value = useMemo<ThemeContextValue>(() => {
    const themes = [...BUILT_IN_THEMES, ...normalizedCustom];
    return {
      preference,
      resolvedThemeId: resolved.themeId,
      theme: resolved.theme,
      isSystem: resolved.isSystem,
      builtInThemes: BUILT_IN_THEMES,
      customThemes: normalizedCustom,
      themes,
      setPreference,
      setTheme: setPreference,
    };
  }, [preference, resolved, normalizedCustom, setPreference]);

  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}

export function useTheme(): ThemeContextValue {
  const context = useContext(ThemeContext);
  if (!context) {
    throw new Error("useTheme must be used within a ThemeProvider from @atrium/ui.");
  }
  return context;
}

export interface ThemeOption {
  /** Preference value stored when selected (`"system"` or a theme id). */
  id: ThemePreference;
  name: string;
  description?: string;
  appearance?: ThemeAppearance;
  /** Concrete theme for preview swatches; undefined for system-follow. */
  theme?: Theme;
  isSystem?: boolean;
}

/** Builds the display list for theme pickers: System, built-ins, custom. */
export function getThemeOptions(
  builtInThemes: readonly Theme[] = BUILT_IN_THEMES,
  customThemes: readonly Theme[] = [],
  includeSystem = true,
): ThemeOption[] {
  const options: ThemeOption[] = [];
  if (includeSystem) {
    options.push({
      id: SYSTEM_THEME_PREFERENCE,
      name: "System",
      description: "Follow the operating system light/dark appearance",
      isSystem: true,
    });
  }
  for (const theme of builtInThemes) {
    options.push({
      id: theme.id,
      name: theme.name,
      description: theme.description,
      appearance: theme.appearance,
      theme,
    });
  }
  for (const theme of customThemes) {
    options.push({
      id: theme.id,
      name: theme.name,
      description: theme.description,
      appearance: theme.appearance,
      theme,
    });
  }
  return options;
}
