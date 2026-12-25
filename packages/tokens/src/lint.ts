/**
 * No-raw-color lint helper.
 *
 * Components must consume Atrium semantic tokens (`var(--atrium-*)` or
 * Tailwind mappings of those variables). Raw color literals are allowed only
 * in theme/token definition files. Lines may opt out explicitly with
 * `atrium-allow-raw-color` when a literal is genuinely required (for example
 * a generated asset fixture).
 */

export type RawColorKind = "hex" | "css-function" | "tailwind-palette";

export interface RawColorFinding {
  kind: RawColorKind;
  value: string;
  /** 1-based line number. */
  line: number;
  /** 1-based column number. */
  column: number;
  /** 0-based character offset in the source. */
  index: number;
  message: string;
}

export interface LintNoRawColorsOptions {
  /** Opt-out directive substring; defaults to `atrium-allow-raw-color`. */
  allowDirective?: string;
  /** Also flag Tailwind palette utility classes (e.g. `bg-red-500`). Defaults to true. */
  includeTailwindPaletteClasses?: boolean;
}

const HEX_COLOR_PATTERN =
  /(?<![0-9a-zA-Z_])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![0-9a-fA-F])/g;

const CSS_COLOR_FUNCTION_PATTERN =
  /\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(\s*[^()]*\)/gi;

const TAILWIND_PALETTE_PATTERN =
  /\b(?:bg|text|border|ring|fill|stroke|from|via|to|shadow|outline|decoration|accent|caret)-(?:white|black|(?:slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)-(?:50|100|200|300|400|500|600|700|800|900|950))\b/g;

function collectMatches(
  lineText: string,
  lineNumber: number,
  lineOffset: number,
  pattern: RegExp,
  kind: RawColorKind,
): RawColorFinding[] {
  const findings: RawColorFinding[] = [];
  pattern.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(lineText)) !== null) {
    const value = match[0];
    const index = lineOffset + match.index;
    const hint =
      kind === "tailwind-palette"
        ? "Use a semantic token utility (e.g. bg-panel, text-primary, border-default) instead of a Tailwind palette class."
        : "Use an Atrium semantic token (var(--atrium-*) or its Tailwind mapping) instead of a raw color.";
    findings.push({
      kind,
      value,
      line: lineNumber,
      column: match.index + 1,
      index,
      message: `Raw color literal ${JSON.stringify(value)} found (${kind}). ${hint}`,
    });
    if (match[0].length === 0) pattern.lastIndex += 1;
  }
  return findings;
}

/** Scans source text for raw color literals and palette classes. */
export function lintNoRawColors(
  source: string,
  options?: LintNoRawColorsOptions,
): RawColorFinding[] {
  const allowDirective = options?.allowDirective ?? "atrium-allow-raw-color";
  const includeTailwind = options?.includeTailwindPaletteClasses ?? true;
  const findings: RawColorFinding[] = [];
  const lines = source.split(/\r?\n/);
  let lineOffset = 0;
  for (let lineIndex = 0; lineIndex < lines.length; lineIndex += 1) {
    const lineText = lines[lineIndex] ?? "";
    if (allowDirective.length > 0 && lineText.includes(allowDirective)) {
      lineOffset += lineText.length + 1;
      continue;
    }
    const lineFindings = [
      ...collectMatches(lineText, lineIndex + 1, lineOffset, HEX_COLOR_PATTERN, "hex"),
      ...collectMatches(
        lineText,
        lineIndex + 1,
        lineOffset,
        CSS_COLOR_FUNCTION_PATTERN,
        "css-function",
      ),
      ...(includeTailwind
        ? collectMatches(
            lineText,
            lineIndex + 1,
            lineOffset,
            TAILWIND_PALETTE_PATTERN,
            "tailwind-palette",
          )
        : []),
    ].sort((a, b) => a.index - b.index || b.value.length - a.value.length);

    let lastEnd = -1;
    let lastIndex = -1;
    for (const finding of lineFindings) {
      if (finding.index === lastIndex) continue;
      if (finding.index < lastEnd) continue;
      findings.push(finding);
      lastIndex = finding.index;
      lastEnd = finding.index + finding.value.length;
    }
    lineOffset += lineText.length + 1;
  }
  return findings;
}

/** Formats findings as `file:line:column: message` lines. */
export function formatRawColorFindings(
  findings: readonly RawColorFinding[],
  filename?: string,
): string {
  const prefix = filename ? `${filename}:` : "";
  return findings
    .map((finding) => `${prefix}${finding.line}:${finding.column}: ${finding.message}`)
    .join("\n");
}
