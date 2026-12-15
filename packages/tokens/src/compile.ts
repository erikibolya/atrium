import {
  DEFAULT_THEME_ID,
  THEME_ID_PATTERN,
  THEME_SCHEMA_VERSION,
  TOKEN_DEFINITIONS,
  getTokenValue,
  type Theme,
} from "./schema.js";
import { BUILT_IN_THEMES } from "./themes/index.js";
import {
  validateTheme,
  type ThemeValidationError,
  type ValidateThemeOptions,
} from "./validate.js";

const SAFE_CSS_VALUE_FORBIDDEN = /[;{}\r\n]|\/\*|\*\//;

function assertSafeCssValue(tokenKey: string, value: string): void {
  if (SAFE_CSS_VALUE_FORBIDDEN.test(value)) {
    throw new Error(
      `Refusing to compile unsafe CSS value for token "${tokenKey}": ${JSON.stringify(value)}`,
    );
  }
}

function sanitizeComment(text: string): string {
  return text.replace(/\*\//g, "* /").replace(/[\u0000-\u001f\u007f]/g, " ").trim();
}

/** Returns the CSS custom property name for a semantic token key. */
export function cssVarName(tokenKey: string): string {
  return `--atrium-${tokenKey}`;
}

/** Default scoped selector for a theme: `:root[data-atrium-theme="<id>"]`. */
export function themeSelector(themeId: string): string {
  if (!THEME_ID_PATTERN.test(themeId)) {
    throw new Error(`Invalid theme id for CSS selector: ${JSON.stringify(themeId)}`);
  }
  return `:root[data-atrium-theme="${themeId}"]`;
}

/** `color-scheme` value implied by the theme appearance. */
export function colorSchemeForTheme(theme: Pick<Theme, "appearance">): "dark" | "light" {
  return theme.appearance === "light" ? "light" : "dark";
}

/**
 * Flattens a theme into `--atrium-*` custom property name/value pairs in
 * canonical schema order. Useful for vanilla JS/extension consumers that set
 * variables directly via `style.setProperty`.
 */
export function themeToCssVariables(theme: Theme): Record<string, string> {
  const variables: Record<string, string> = {};
  for (const definition of TOKEN_DEFINITIONS) {
    const value = getTokenValue(theme, definition.key);
    if (value === undefined) {
      throw new Error(
        `Theme "${theme.id}" is missing token "${definition.group}.${definition.key}". Validate themes with validateTheme() before compiling.`,
      );
    }
    const text = String(value);
    assertSafeCssValue(definition.key, text);
    variables[cssVarName(definition.key)] = text;
  }
  return variables;
}

export interface CompileThemeOptions {
  /**
   * Selector for the emitted rule. Defaults to
   * `:root[data-atrium-theme="<theme id>"]`. Pass `":root"` to apply a theme
   * as the document default, or a scope selector (e.g. `.atrium-scope`) in
   * extensions.
   */
  selector?: string;
  /** Include the generated header comment. Defaults to true. */
  includeHeaderComment?: boolean;
  /** Include `color-scheme: dark|light`. Defaults to true. */
  includeColorScheme?: boolean;
  /** Include the theme name/id comment inside the rule block. Defaults to false. */
  includeThemeComment?: boolean;
  /** Indentation unit. Defaults to two spaces. */
  indent?: string;
}

function renderRuleBlock(
  theme: Theme,
  selector: string,
  options: Required<Pick<CompileThemeOptions, "includeColorScheme" | "includeThemeComment" | "indent">>,
): string {
  if (selector.trim().length === 0 || /[{};]/.test(selector)) {
    throw new Error(`Invalid CSS selector: ${JSON.stringify(selector)}`);
  }
  const variables = themeToCssVariables(theme);
  const lines: string[] = [`${selector} {`];
  if (options.includeThemeComment) {
    lines.push(
      `${options.indent}/* ${sanitizeComment(theme.name)} (${theme.id}) - schema v${THEME_SCHEMA_VERSION} */`,
    );
  }
  if (options.includeColorScheme) {
    lines.push(`${options.indent}color-scheme: ${colorSchemeForTheme(theme)};`);
  }
  for (const [name, value] of Object.entries(variables)) {
    lines.push(`${options.indent}${name}: ${value};`);
  }
  lines.push("}");
  return lines.join("\n");
}

/**
 * Compiles one validated theme into a CSS custom property block.
 *
 * ```css
 * :root[data-atrium-theme="atrium-dark"] {
 *   color-scheme: dark;
 *   --atrium-bg-window: #0f1115;
 *   ...
 * }
 * ```
 */
export function compileTheme(theme: Theme, options?: CompileThemeOptions): string {
  const selector = options?.selector ?? themeSelector(theme.id);
  const block = renderRuleBlock(theme, selector, {
    includeColorScheme: options?.includeColorScheme ?? true,
    includeThemeComment: options?.includeThemeComment ?? false,
    indent: options?.indent ?? "  ",
  });
  const header =
    options?.includeHeaderComment === false
      ? ""
      : `/* Atrium theme: ${sanitizeComment(theme.name)} (${theme.id}) - schema v${THEME_SCHEMA_VERSION} */\n`;
  return `${header}${block}\n`;
}

export interface CompileThemesCssOptions {
  /** Theme applied to `:root` without an attribute. Defaults to Atrium Dark. */
  defaultThemeId?: string;
  /** Emit the unscoped `:root { ... }` default block. Defaults to true. */
  includeDefaultRoot?: boolean;
  /** Include the generated header comment. Defaults to true. */
  includeHeaderComment?: boolean;
  /** Scoped selector factory for each theme; defaults to `themeSelector(id)`. */
  selectorForTheme?: (themeId: string) => string;
}

/**
 * Compiles all given themes into one stylesheet: an unscoped `:root` block
 * for the default theme plus `:root[data-atrium-theme="<id>"]` blocks for
 * every theme. Consumed by React apps and the vanilla extension alike.
 */
export function compileThemesCss(
  themes: readonly Theme[] = BUILT_IN_THEMES,
  options?: CompileThemesCssOptions,
): string {
  if (themes.length === 0) {
    throw new Error("compileThemesCss requires at least one theme.");
  }
  const defaultThemeId = options?.defaultThemeId ?? DEFAULT_THEME_ID;
  const defaultTheme = themes.find((theme) => theme.id === defaultThemeId);
  if (!defaultTheme) {
    throw new Error(
      `Default theme "${defaultThemeId}" is not in the provided themes (${themes.map((t) => t.id).join(", ")}).`,
    );
  }
  const selectorForTheme = options?.selectorForTheme ?? themeSelector;
  const parts: string[] = [];
  if (options?.includeHeaderComment !== false) {
    parts.push(
      `/* Generated by @atrium/tokens - schema v${THEME_SCHEMA_VERSION}. Do not edit by hand; edit theme sources and recompile. */`,
    );
  }
  if (options?.includeDefaultRoot !== false) {
    const defaultBlock = renderRuleBlock(defaultTheme, ":root", {
      includeColorScheme: true,
      includeThemeComment: true,
      indent: "  ",
    });
    parts.push(defaultBlock);
  }
  for (const theme of themes) {
    const selector = selectorForTheme(theme.id);
    parts.push(
      renderRuleBlock(theme, selector, {
        includeColorScheme: true,
        includeThemeComment: true,
        indent: "  ",
      }),
    );
  }
  return `${parts.join("\n\n")}\n`;
}

export interface CompileThemeJsonOptions extends CompileThemeOptions, ValidateThemeOptions {}

export type CompileThemeJsonResult =
  | { ok: true; css: string; theme: Theme }
  | { ok: false; errors: ThemeValidationError[] };

/**
 * Validates unknown theme JSON (including `extends` custom themes) and
 * compiles it to CSS. Returns typed validation errors instead of throwing.
 */
export function compileThemeJson(
  input: unknown,
  options?: CompileThemeJsonOptions,
): CompileThemeJsonResult {
  const validation = validateTheme(input, {
    ...(options?.baseThemes !== undefined ? { baseThemes: options.baseThemes } : {}),
  });
  if (!validation.ok) {
    return { ok: false, errors: validation.errors };
  }
  const compileOptions: CompileThemeOptions = {};
  if (options?.selector !== undefined) compileOptions.selector = options.selector;
  if (options?.includeHeaderComment !== undefined) {
    compileOptions.includeHeaderComment = options.includeHeaderComment;
  }
  if (options?.includeColorScheme !== undefined) {
    compileOptions.includeColorScheme = options.includeColorScheme;
  }
  if (options?.includeThemeComment !== undefined) {
    compileOptions.includeThemeComment = options.includeThemeComment;
  }
  if (options?.indent !== undefined) compileOptions.indent = options.indent;
  return {
    ok: true,
    theme: validation.theme,
    css: compileTheme(validation.theme, compileOptions),
  };
}
