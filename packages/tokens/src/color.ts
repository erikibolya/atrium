/**
 * Safe CSS color parsing and WCAG 2.x relative luminance / contrast math.
 *
 * Accepted color formats (strict, no arbitrary CSS):
 *   #rgb, #rgba, #rrggbb, #rrggbbaa
 *   rgb(r, g, b), rgba(r, g, b, a) with 0-255 channels (or percentages)
 *   hsl(h, s%, l%), hsla(h, s%, l%, a)
 */

export interface RgbaColor {
  /** Red channel in 0..255 */
  r: number;
  /** Green channel in 0..255 */
  g: number;
  /** Blue channel in 0..255 */
  b: number;
  /** Alpha in 0..1 */
  a: number;
}

export type ColorFormat = "hex" | "rgb" | "hsl";

export type ParseColorResult =
  | { ok: true; color: RgbaColor; format: ColorFormat }
  | { ok: false; error: string };

const HEX_PATTERN = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const FUNCTION_PATTERN = /^(rgba?|hsla?)\(\s*([^()]*)\s*\)$/i;

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function parseAlpha(part: string): number | null {
  const text = part.trim();
  if (text.endsWith("%")) {
    const value = Number(text.slice(0, -1));
    if (!Number.isFinite(value) || value < 0 || value > 100) return null;
    return value / 100;
  }
  if (text.length === 0) return null;
  const value = Number(text);
  if (!Number.isFinite(value) || value < 0 || value > 1) return null;
  return value;
}

function parseRgbChannel(part: string): number | null {
  const text = part.trim();
  if (text.endsWith("%")) {
    const value = Number(text.slice(0, -1));
    if (!Number.isFinite(value) || value < 0 || value > 100) return null;
    return (value / 100) * 255;
  }
  if (text.length === 0) return null;
  const value = Number(text);
  if (!Number.isFinite(value) || value < 0 || value > 255) return null;
  return value;
}

function parsePercentage(part: string): number | null {
  const text = part.trim();
  if (!text.endsWith("%")) return null;
  const value = Number(text.slice(0, -1));
  if (!Number.isFinite(value) || value < 0 || value > 100) return null;
  return value;
}

function parseHue(part: string): number | null {
  const text = part.trim();
  const match = /^(-?(?:\d+|\d*\.\d+))(deg)?$/i.exec(text);
  if (!match?.[1]) return null;
  const value = Number(match[1]);
  if (!Number.isFinite(value)) return null;
  return ((value % 360) + 360) % 360;
}

function hslToRgb(h: number, s: number, l: number): { r: number; g: number; b: number } {
  const saturation = s / 100;
  const lightness = l / 100;
  const chroma = (1 - Math.abs(2 * lightness - 1)) * saturation;
  const hPrime = h / 60;
  const x = chroma * (1 - Math.abs((hPrime % 2) - 1));
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hPrime >= 0 && hPrime < 1) {
    [r1, g1, b1] = [chroma, x, 0];
  } else if (hPrime < 2) {
    [r1, g1, b1] = [x, chroma, 0];
  } else if (hPrime < 3) {
    [r1, g1, b1] = [0, chroma, x];
  } else if (hPrime < 4) {
    [r1, g1, b1] = [0, x, chroma];
  } else if (hPrime < 5) {
    [r1, g1, b1] = [x, 0, chroma];
  } else {
    [r1, g1, b1] = [chroma, 0, x];
  }
  const m = lightness - chroma / 2;
  return {
    r: (r1 + m) * 255,
    g: (g1 + m) * 255,
    b: (b1 + m) * 255,
  };
}

/** Parses a supported CSS color string without evaluating arbitrary CSS. */
export function parseColor(input: unknown): ParseColorResult {
  if (typeof input !== "string") {
    return { ok: false, error: "Color must be a string." };
  }
  const text = input.trim();
  if (text.length === 0) {
    return { ok: false, error: "Color must not be empty." };
  }

  const hexMatch = HEX_PATTERN.exec(text);
  if (hexMatch?.[1]) {
    const hex = hexMatch[1];
    let r: number;
    let g: number;
    let b: number;
    let a = 1;
    if (hex.length === 3 || hex.length === 4) {
      r = parseInt(hex[0]! + hex[0]!, 16);
      g = parseInt(hex[1]! + hex[1]!, 16);
      b = parseInt(hex[2]! + hex[2]!, 16);
      if (hex.length === 4) {
        a = parseInt(hex[3]! + hex[3]!, 16) / 255;
      }
    } else {
      r = parseInt(hex.slice(0, 2), 16);
      g = parseInt(hex.slice(2, 4), 16);
      b = parseInt(hex.slice(4, 6), 16);
      if (hex.length === 8) {
        a = parseInt(hex.slice(6, 8), 16) / 255;
      }
    }
    return { ok: true, color: { r, g, b, a }, format: "hex" };
  }

  const fnMatch = FUNCTION_PATTERN.exec(text);
  if (fnMatch?.[1] && fnMatch[2] !== undefined) {
    const fn = fnMatch[1].toLowerCase();
    const body = fnMatch[2];
    const parts = body.split(",").map((part) => part.trim());
    if (fn === "rgb" || fn === "rgba") {
      if (parts.length !== 3 && parts.length !== 4) {
        return {
          ok: false,
          error: `${fn}() expects 3 or 4 comma-separated components.`,
        };
      }
      const r = parseRgbChannel(parts[0]!);
      const g = parseRgbChannel(parts[1]!);
      const b = parseRgbChannel(parts[2]!);
      let a = 1;
      if (parts.length === 4) {
        const parsedAlpha = parseAlpha(parts[3]!);
        if (parsedAlpha === null) {
          return { ok: false, error: "Invalid alpha value in rgba()." };
        }
        a = parsedAlpha;
      }
      if (r === null || g === null || b === null) {
        return { ok: false, error: `Invalid channel value in ${fn}().` };
      }
      return { ok: true, color: { r, g, b, a }, format: "rgb" };
    }
    if (fn === "hsl" || fn === "hsla") {
      if (parts.length !== 3 && parts.length !== 4) {
        return {
          ok: false,
          error: `${fn}() expects 3 or 4 comma-separated components.`,
        };
      }
      const h = parseHue(parts[0]!);
      const s = parsePercentage(parts[1]!);
      const l = parsePercentage(parts[2]!);
      let a = 1;
      if (parts.length === 4) {
        const parsedAlpha = parseAlpha(parts[3]!);
        if (parsedAlpha === null) {
          return { ok: false, error: "Invalid alpha value in hsla()." };
        }
        a = parsedAlpha;
      }
      if (h === null || s === null || l === null) {
        return {
          ok: false,
          error: `Invalid component value in ${fn}() (expected h, s%, l%).`,
        };
      }
      const rgb = hslToRgb(h, s, l);
      return { ok: true, color: { ...rgb, a }, format: "hsl" };
    }
  }

  return {
    ok: false,
    error:
      "Unsupported color format; expected #rgb, #rgba, #rrggbb, #rrggbbaa, rgb()/rgba() or hsl()/hsla().",
  };
}

/** Returns true when the value is a valid supported color literal. */
export function isValidColor(value: unknown): value is string {
  return parseColor(value).ok;
}

type ColorInput = string | RgbaColor;

function toRgba(input: ColorInput): RgbaColor {
  if (typeof input === "string") {
    const parsed = parseColor(input);
    if (!parsed.ok) {
      throw new Error(`Invalid color "${input}": ${parsed.error}`);
    }
    return parsed.color;
  }
  return input;
}

/** Composites a possibly translucent color over an opaque backdrop. */
function compositeOver(fg: RgbaColor, backdrop: { r: number; g: number; b: number }): {
  r: number;
  g: number;
  b: number;
} {
  const a = clamp(fg.a, 0, 1);
  return {
    r: fg.r * a + backdrop.r * (1 - a),
    g: fg.g * a + backdrop.g * (1 - a),
    b: fg.b * a + backdrop.b * (1 - a),
  };
}

function channelToLinear(channel: number): number {
  const c = clamp(channel, 0, 255) / 255;
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
}

/**
 * WCAG 2.x relative luminance (0 = black, 1 = white). Translucent colors are
 * composited over an opaque white backdrop before evaluation.
 */
export function relativeLuminance(input: ColorInput): number {
  const color = toRgba(input);
  const opaque =
    color.a >= 1 ? color : compositeOver(color, { r: 255, g: 255, b: 255 });
  const r = channelToLinear(opaque.r);
  const g = channelToLinear(opaque.g);
  const b = channelToLinear(opaque.b);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/**
 * WCAG 2.x contrast ratio between 1 and 21. Translucent foregrounds are
 * composited over the background; translucent backgrounds are composited
 * over white first. Both colors must be valid supported color strings or
 * parsed RGBA objects.
 */
export function contrastRatio(foreground: ColorInput, background: ColorInput): number {
  const fg = toRgba(foreground);
  const bg = toRgba(background);
  const opaqueBg =
    bg.a >= 1 ? { r: bg.r, g: bg.g, b: bg.b } : compositeOver(bg, { r: 255, g: 255, b: 255 });
  const opaqueFg = fg.a >= 1 ? { r: fg.r, g: fg.g, b: fg.b } : compositeOver(fg, opaqueBg);
  const l1 = relativeLuminance({ ...opaqueFg, a: 1 });
  const l2 = relativeLuminance({ ...opaqueBg, a: 1 });
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

export type WcagLevel = "AA" | "AAA";
export type ContrastUsage = "normal-text" | "large-text" | "ui";

/** Minimum WCAG 2.x ratio for a usage/level combination. */
export function wcagMinimum(usage: ContrastUsage, level: WcagLevel): number {
  if (usage === "ui") return 3;
  if (usage === "large-text") return level === "AAA" ? 4.5 : 3;
  return level === "AAA" ? 7 : 4.5;
}

export function formatContrastRatio(ratio: number): string {
  return `${ratio.toFixed(2)}:1`;
}
