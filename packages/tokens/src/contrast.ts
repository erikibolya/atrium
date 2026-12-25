import { contrastRatio, formatContrastRatio } from "./color.js";
import { getTokenValue, type Theme } from "./schema.js";

export type ContrastCategory = "text" | "ui";
export type ContrastProfile = "aa" | "aaa-text";

export interface ContrastCheckDefinition {
  id: string;
  /** Canonical foreground token key (without `--atrium-`). */
  foreground: string;
  /** Canonical background token key (without `--atrium-`). */
  background: string;
  category: ContrastCategory;
  /** Minimum ratio for the AA profile (4.5 text, 3 UI). */
  minRatio: number;
}

export interface ContrastCheckResult {
  id: string;
  foregroundToken: string;
  backgroundToken: string;
  foreground: string;
  background: string;
  category: ContrastCategory;
  ratio: number;
  required: number;
  passes: boolean;
}

export interface ThemeContrastReport {
  themeId: string;
  themeName: string;
  profile: ContrastProfile;
  ok: boolean;
  total: number;
  passed: number;
  failed: number;
  results: ContrastCheckResult[];
}

const TEXT_MIN_RATIO = 4.5;
const UI_MIN_RATIO = 3;

function textCheck(foreground: string, background: string): ContrastCheckDefinition {
  return {
    id: `${foreground} on ${background}`,
    foreground,
    background,
    category: "text",
    minRatio: TEXT_MIN_RATIO,
  };
}

function uiCheck(foreground: string, background: string): ContrastCheckDefinition {
  return {
    id: `${foreground} on ${background}`,
    foreground,
    background,
    category: "ui",
    minRatio: UI_MIN_RATIO,
  };
}

const PRIMARY_SURFACES = [
  "bg-window",
  "bg-panel",
  "bg-panel-raised",
  "bg-input",
  "bg-toolbar",
  "bg-canvas",
  "bg-overlay",
  "bg-hover",
  "bg-active",
  "bg-selected",
] as const;

const SECONDARY_SURFACES = [
  "bg-window",
  "bg-panel",
  "bg-panel-raised",
  "bg-input",
  "bg-toolbar",
  "bg-overlay",
  "bg-hover",
] as const;

const MUTED_SURFACES = ["bg-window", "bg-panel", "bg-panel-raised", "bg-toolbar"] as const;
const LINK_SURFACES = ["bg-window", "bg-panel", "bg-panel-raised", "bg-canvas"] as const;
const STATUS_TOKENS = ["success", "warning", "danger", "info"] as const;
const STATUS_SOFT_BACKGROUNDS = [
  "success-bg",
  "warning-bg",
  "danger-bg",
  "info-bg",
] as const;
const LOG_TOKENS = ["log-debug", "log-info", "log-warn", "log-error"] as const;
const SYNTAX_TOKENS = [
  "syntax-keyword",
  "syntax-string",
  "syntax-number",
  "syntax-comment",
  "syntax-function",
  "syntax-type",
  "syntax-variable",
  "syntax-operator",
  "syntax-punctuation",
  "syntax-property",
  "syntax-tag",
  "syntax-attribute",
  "syntax-constant",
] as const;

/**
 * Core contrast checks covering text-on-surface, on-brand, status, diff, log,
 * syntax, graph node text and non-text focus/border visibility.
 */
export const CORE_CONTRAST_CHECKS: readonly ContrastCheckDefinition[] = [
  ...PRIMARY_SURFACES.map((surface) => textCheck("text-primary", surface)),
  ...SECONDARY_SURFACES.map((surface) => textCheck("text-secondary", surface)),
  ...MUTED_SURFACES.map((surface) => textCheck("text-muted", surface)),
  ...LINK_SURFACES.map((surface) => textCheck("text-link", surface)),
  textCheck("brand", "bg-window"),
  textCheck("brand", "bg-panel"),
  textCheck("on-brand", "brand"),
  textCheck("on-brand", "brand-hover"),
  textCheck("on-brand", "brand-active"),
  ...STATUS_TOKENS.flatMap((status) => [
    textCheck(status, `${status}-bg`),
    textCheck(status, "bg-panel"),
  ]),
  ...STATUS_SOFT_BACKGROUNDS.map((background) => textCheck("text-primary", background)),
  textCheck("diff-add", "diff-add-bg"),
  textCheck("diff-remove", "diff-remove-bg"),
  textCheck("text-primary", "diff-add-bg"),
  textCheck("text-primary", "diff-remove-bg"),
  ...LOG_TOKENS.map((token) => textCheck(token, "bg-panel")),
  ...SYNTAX_TOKENS.map((token) => textCheck(token, "bg-canvas")),
  textCheck("node-text", "node-bg"),
  ...(["bg-window", "bg-panel", "bg-input", "bg-canvas"] as const).map((surface) =>
    uiCheck("focus-ring", surface),
  ),
  uiCheck("border-strong", "bg-panel"),
  uiCheck("border-strong", "bg-window"),
];

function requireToken(theme: Theme, key: string): string {
  const value = getTokenValue(theme, key);
  if (typeof value !== "string") {
    throw new Error(
      `Theme "${theme.id}" is missing string token "${key}" required for contrast validation.`,
    );
  }
  return value;
}

/** Resolves a contrast ratio between two semantic tokens of a theme. */
export function contrastRatioForTokens(
  theme: Theme,
  foregroundToken: string,
  backgroundToken: string,
): number {
  return contrastRatio(
    requireToken(theme, foregroundToken),
    requireToken(theme, backgroundToken),
  );
}

export interface CheckThemeContrastOptions {
  /** Override the check list (defaults to CORE_CONTRAST_CHECKS). */
  checks?: readonly ContrastCheckDefinition[];
  /**
   * `aa` applies WCAG AA thresholds (4.5 text / 3 UI). `aaa-text` raises all
   * text checks to at least 7:1 while keeping UI checks at 3:1.
   */
  profile?: ContrastProfile;
}

/** Runs WCAG contrast checks against a complete theme. */
export function checkThemeContrast(
  theme: Theme,
  options?: CheckThemeContrastOptions,
): ThemeContrastReport {
  const checks = options?.checks ?? CORE_CONTRAST_CHECKS;
  const profile = options?.profile ?? "aa";
  const results: ContrastCheckResult[] = checks.map((check) => {
    const foreground = requireToken(theme, check.foreground);
    const background = requireToken(theme, check.background);
    const ratio = contrastRatio(foreground, background);
    const required =
      profile === "aaa-text" && check.category === "text"
        ? Math.max(check.minRatio, 7)
        : check.minRatio;
    return {
      id: check.id,
      foregroundToken: check.foreground,
      backgroundToken: check.background,
      foreground,
      background,
      category: check.category,
      ratio,
      required,
      passes: ratio + 1e-9 >= required,
    };
  });
  const failed = results.filter((result) => !result.passes).length;
  const passed = results.length - failed;
  return {
    themeId: theme.id,
    themeName: theme.name,
    profile,
    ok: failed === 0,
    total: results.length,
    passed,
    failed,
    results,
  };
}

export interface FormatContrastReportOptions {
  /** Include passing checks in the output. Defaults to false. */
  verbose?: boolean;
}

/** Human-readable contrast report; failures include exact ratios. */
export function formatContrastReport(
  report: ThemeContrastReport,
  options?: FormatContrastReportOptions,
): string {
  const lines: string[] = [];
  lines.push(
    `Contrast report: ${report.themeName} (${report.themeId}) [${report.profile}] - ${report.passed}/${report.total} passed, ${report.failed} failed`,
  );
  for (const result of report.results) {
    if (result.passes && !options?.verbose) continue;
    const status = result.passes ? "PASS" : "FAIL";
    const line = `  ${status} [${result.category}] ${result.foregroundToken} on ${result.backgroundToken}: ${formatContrastRatio(result.ratio)} (required ${result.required.toFixed(2)}:1; ${result.foreground} on ${result.background})`;
    lines.push(line);
  }
  if (report.ok) {
    lines.push("  All checks passed.");
  }
  return lines.join("\n");
}

/** Formats all failing checks as a concise error message, or an empty string. */
export function describeContrastFailures(report: ThemeContrastReport): string {
  if (report.ok) return "";
  const failures = report.results
    .filter((result) => !result.passes)
    .map(
      (result) =>
        `${result.foregroundToken} on ${result.backgroundToken}: ${formatContrastRatio(result.ratio)} < ${result.required.toFixed(2)}:1`,
    );
  return `${report.themeName}: ${failures.join("; ")}`;
}
