import { parseColor } from "./color.js";
import {
  ANNOTATION_PALETTE_KEYS,
  THEME_APPEARANCES,
  THEME_ID_PATTERN,
  THEME_SCHEMA_VERSION,
  TOKEN_GROUP_BY_KEY,
  TOKEN_SCHEMA,
  isThemeAppearance,
  isTokenGroupName,
  type PartialThemeTokens,
  type Theme,
  type ThemeAppearance,
  type ThemeTokens,
  type TokenGroupName,
  type TokenKind,
  type TokenValue,
} from "./schema.js";
import { BUILT_IN_THEME_MAP } from "./themes/index.js";

export type ThemeValidationErrorCode =
  | "INVALID_ROOT"
  | "UNKNOWN_FIELD"
  | "MISSING_FIELD"
  | "INVALID_FIELD"
  | "UNSUPPORTED_SCHEMA_VERSION"
  | "INVALID_THEME_ID"
  | "INVALID_APPEARANCE"
  | "INVALID_EXTENDS"
  | "UNKNOWN_BASE_THEME"
  | "UNKNOWN_TOKEN_GROUP"
  | "UNKNOWN_TOKEN"
  | "MISSING_TOKEN"
  | "INVALID_COLOR"
  | "INVALID_LENGTH"
  | "INVALID_FONT_FAMILY"
  | "INVALID_SHADOW"
  | "INVALID_DURATION"
  | "INVALID_EASING"
  | "INVALID_INTEGER";

export interface ThemeValidationError {
  code: ThemeValidationErrorCode;
  /** JSON-style path, e.g. `$.tokens.surfaces.bg-window`. */
  path: string;
  message: string;
}

export type ThemeValidationResult =
  | { ok: true; theme: Theme }
  | { ok: false; errors: ThemeValidationError[] };

export interface ValidateThemeOptions {
  /**
   * Extra themes usable as `extends` bases, keyed by theme id. Built-in
   * themes are always available; entries here may add new bases or override
   * the lookup.
   */
  baseThemes?: Readonly<Record<string, Theme>>;
}

const ROOT_FIELDS = new Set([
  "schemaVersion",
  "id",
  "name",
  "appearance",
  "description",
  "extends",
  "tokens",
]);

const SAFE_SHADOW_PATTERN = /^[#(),.%\w\s+-]+$/;
const SAFE_FONT_FAMILY_PATTERN = /^[\w\s"',.-]+$/;
const LENGTH_PATTERN = /^(?:0|(?:\d+|\d*\.\d+)(?:px|rem|em|%))$/;
const DURATION_PATTERN = /^(?:0|(?:\d+|\d*\.\d+)(?:ms|s))$/;
const EASING_KEYWORDS = new Set(["linear", "ease", "ease-in", "ease-out", "ease-in-out"]);
const CUBIC_BEZIER_PATTERN =
  /^cubic-bezier\(\s*(-?(?:\d+|\d*\.\d+))\s*,\s*(-?(?:\d+|\d*\.\d+))\s*,\s*(-?(?:\d+|\d*\.\d+))\s*,\s*(-?(?:\d+|\d*\.\d+))\s*\)$/;
const FORBIDDEN_CSS_FRAGMENTS = ["url(", "expression(", "@import", "/*", "*/", "\\"];

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

function hasOwn(object: object, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(object, key);
}

function quote(value: unknown): string {
  if (typeof value === "string") return JSON.stringify(value);
  try {
    return JSON.stringify(value) ?? String(value);
  } catch {
    return String(value);
  }
}

function containsForbiddenFragment(value: string): boolean {
  const lower = value.toLowerCase();
  return FORBIDDEN_CSS_FRAGMENTS.some((fragment) => lower.includes(fragment));
}

interface ValueValidation {
  ok: boolean;
  code?: ThemeValidationErrorCode;
  message?: string;
}

/** Validates one token value against its schema kind. */
export function validateTokenValue(kind: TokenKind, value: unknown): ValueValidation {
  switch (kind) {
    case "color": {
      const parsed = parseColor(value);
      if (!parsed.ok) {
        return {
          ok: false,
          code: "INVALID_COLOR",
          message: `Invalid color value ${quote(value)}: ${parsed.error}`,
        };
      }
      return { ok: true };
    }
    case "length": {
      if (typeof value !== "string" || !LENGTH_PATTERN.test(value)) {
        return {
          ok: false,
          code: "INVALID_LENGTH",
          message: `Invalid length value ${quote(value)}; expected 0 or a non-negative number with px, rem, em or % units.`,
        };
      }
      return { ok: true };
    }
    case "fontFamily": {
      if (
        typeof value !== "string" ||
        value.trim().length === 0 ||
        value.length > 300 ||
        !SAFE_FONT_FAMILY_PATTERN.test(value) ||
        containsForbiddenFragment(value)
      ) {
        return {
          ok: false,
          code: "INVALID_FONT_FAMILY",
          message: `Invalid font family value ${quote(value)}; expected a CSS font stack without CSS control syntax.`,
        };
      }
      return { ok: true };
    }
    case "shadow": {
      const trimmed = typeof value === "string" ? value.trim() : "";
      if (
        trimmed.length === 0 ||
        trimmed.length > 300 ||
        (trimmed !== "none" &&
          (!SAFE_SHADOW_PATTERN.test(trimmed) || containsForbiddenFragment(trimmed)))
      ) {
        return {
          ok: false,
          code: "INVALID_SHADOW",
          message: `Invalid shadow value ${quote(value)}; expected "none" or a safe CSS box-shadow value.`,
        };
      }
      return { ok: true };
    }
    case "duration": {
      if (typeof value !== "string" || !DURATION_PATTERN.test(value)) {
        return {
          ok: false,
          code: "INVALID_DURATION",
          message: `Invalid duration value ${quote(value)}; expected 0 or a number with ms or s units.`,
        };
      }
      return { ok: true };
    }
    case "easing": {
      if (typeof value !== "string") {
        return {
          ok: false,
          code: "INVALID_EASING",
          message: `Invalid easing value ${quote(value)}; expected a CSS easing keyword or cubic-bezier(...).`,
        };
      }
      const trimmed = value.trim();
      if (EASING_KEYWORDS.has(trimmed)) return { ok: true };
      const match = CUBIC_BEZIER_PATTERN.exec(trimmed);
      if (match) {
        const x1 = Number(match[1]);
        const x2 = Number(match[3]);
        if (x1 >= 0 && x1 <= 1 && x2 >= 0 && x2 <= 1) return { ok: true };
      }
      return {
        ok: false,
        code: "INVALID_EASING",
        message: `Invalid easing value ${quote(value)}; expected a CSS easing keyword or cubic-bezier(x1, y1, x2, y2) with x1/x2 in 0..1.`,
      };
    }
    case "integer": {
      if (
        typeof value !== "number" ||
        !Number.isInteger(value) ||
        value < -100000 ||
        value > 100000
      ) {
        return {
          ok: false,
          code: "INVALID_INTEGER",
          message: `Invalid integer value ${quote(value)}; expected a whole number between -100000 and 100000.`,
        };
      }
      return { ok: true };
    }
  }
}

function baseLookup(
  options: ValidateThemeOptions | undefined,
): Readonly<Record<string, Theme>> {
  if (!options?.baseThemes) return BUILT_IN_THEME_MAP;
  return { ...BUILT_IN_THEME_MAP, ...options.baseThemes };
}

function cloneTokensFrom(theme: Theme): PartialThemeTokens {
  const result: Record<string, Record<string, TokenValue>> = {};
  for (const group of Object.keys(TOKEN_SCHEMA) as TokenGroupName[]) {
    result[group] = { ...(theme.tokens[group] as Record<string, TokenValue>) };
  }
  return result as PartialThemeTokens;
}

function resolveBaseTokens(
  base: Theme,
  baseThemes: Readonly<Record<string, Theme>>,
  stack: Set<string>,
): ThemeTokens | undefined {
  if (stack.has(base.id)) return undefined;
  stack.add(base.id);
  let tokens = cloneTokensFrom(base);
  if (base.extends) {
    if (!hasOwn(baseThemes, base.extends)) {
      stack.delete(base.id);
      return undefined;
    }
    const parent = baseThemes[base.extends];
    if (!parent) {
      stack.delete(base.id);
      return undefined;
    }
    const parentTokens = resolveBaseTokens(parent, baseThemes, stack);
    if (!parentTokens) {
      stack.delete(base.id);
      return undefined;
    }
    const merged: Record<string, Record<string, TokenValue>> = {};
    for (const group of Object.keys(TOKEN_SCHEMA) as TokenGroupName[]) {
      merged[group] = {
        ...(parentTokens[group] as Record<string, TokenValue>),
        ...(tokens[group] as Record<string, TokenValue>),
      };
    }
    tokens = merged as PartialThemeTokens;
  }
  stack.delete(base.id);
  return completeFromPartial(tokens);
}

function completeFromPartial(partial: PartialThemeTokens): ThemeTokens | undefined {
  const result: Record<string, Record<string, TokenValue>> = {};
  for (const group of Object.keys(TOKEN_SCHEMA) as TokenGroupName[]) {
    const groupSchema = TOKEN_SCHEMA[group] as Record<string, TokenKind>;
    const source = partial[group] as Record<string, TokenValue> | undefined;
    const target: Record<string, TokenValue> = {};
    for (const key of Object.keys(groupSchema)) {
      const value = source?.[key];
      if (value === undefined) return undefined;
      target[key] = value;
    }
    result[group] = target;
  }
  return result as ThemeTokens;
}

/**
 * Validates unknown theme JSON against the canonical Atrium schema.
 *
 * - Unknown fields, groups and token keys are rejected.
 * - Complete themes must define every semantic token.
 * - Themes with `extends` inherit unspecified tokens (and appearance) from a
 *   built-in or supplied base theme.
 * - Returns a fully resolved, canonically ordered `Theme` on success.
 */
export function validateTheme(
  input: unknown,
  options?: ValidateThemeOptions,
): ThemeValidationResult {
  const errors: ThemeValidationError[] = [];
  const addError = (code: ThemeValidationErrorCode, path: string, message: string): void => {
    errors.push({ code, path, message });
  };

  if (!isPlainObject(input)) {
    addError("INVALID_ROOT", "$", "Theme must be a JSON object.");
    return { ok: false, errors };
  }

  for (const key of Object.keys(input)) {
    if (!ROOT_FIELDS.has(key)) {
      addError(
        "UNKNOWN_FIELD",
        `$.${key}`,
        `Unknown theme field "${key}". Allowed fields: ${Array.from(ROOT_FIELDS).join(", ")}.`,
      );
    }
  }

  // schemaVersion
  if (!hasOwn(input, "schemaVersion") || input.schemaVersion === undefined) {
    addError(
      "MISSING_FIELD",
      "$.schemaVersion",
      `Missing required field "schemaVersion" (expected ${THEME_SCHEMA_VERSION}).`,
    );
  } else if (input.schemaVersion !== THEME_SCHEMA_VERSION) {
    addError(
      "UNSUPPORTED_SCHEMA_VERSION",
      "$.schemaVersion",
      `Unsupported schemaVersion ${quote(input.schemaVersion)}; this package supports schemaVersion ${THEME_SCHEMA_VERSION}.`,
    );
  }

  // id
  let id: string | undefined;
  if (!hasOwn(input, "id") || input.id === undefined) {
    addError("MISSING_FIELD", "$.id", 'Missing required field "id".');
  } else if (typeof input.id !== "string" || !THEME_ID_PATTERN.test(input.id)) {
    addError(
      "INVALID_THEME_ID",
      "$.id",
      `Invalid theme id ${quote(input.id)}; expected a lowercase slug matching ${THEME_ID_PATTERN.source}.`,
    );
  } else {
    id = input.id;
  }

  // name
  let name: string | undefined;
  if (!hasOwn(input, "name") || input.name === undefined) {
    addError("MISSING_FIELD", "$.name", 'Missing required field "name".');
  } else if (
    typeof input.name !== "string" ||
    input.name.trim().length === 0 ||
    input.name.length > 80 ||
    /[\u0000-\u001f\u007f]/.test(input.name)
  ) {
    addError(
      "INVALID_FIELD",
      "$.name",
      "Theme name must be a non-empty string of at most 80 characters without control characters.",
    );
  } else {
    name = input.name.trim();
  }

  // description
  let description: string | undefined;
  if (hasOwn(input, "description") && input.description !== undefined) {
    if (
      typeof input.description !== "string" ||
      input.description.length > 500 ||
      /[\u0000-\u001f\u007f]/.test(input.description)
    ) {
      addError(
        "INVALID_FIELD",
        "$.description",
        "Theme description must be a string of at most 500 characters without control characters.",
      );
    } else {
      description = input.description;
    }
  }

  // extends
  const baseThemes = baseLookup(options);
  let baseTokens: ThemeTokens | undefined;
  let baseAppearance: ThemeAppearance | undefined;
  let extendedBaseId: string | undefined;
  if (hasOwn(input, "extends") && input.extends !== undefined) {
    if (typeof input.extends !== "string" || !THEME_ID_PATTERN.test(input.extends)) {
      addError(
        "INVALID_EXTENDS",
        "$.extends",
        `Invalid extends base ${quote(input.extends)}; expected a theme id slug.`,
      );
    } else if (id !== undefined && input.extends === id) {
      addError("INVALID_EXTENDS", "$.extends", "A theme cannot extend itself.");
    } else if (!hasOwn(baseThemes, input.extends)) {
      addError(
        "UNKNOWN_BASE_THEME",
        "$.extends",
        `Unknown base theme "${input.extends}". Available bases: ${Object.keys(baseThemes).join(", ")}.`,
      );
    } else {
      const base = baseThemes[input.extends];
      const resolved = base
        ? resolveBaseTokens(base, baseThemes, new Set<string>())
        : undefined;
      if (!base || !resolved) {
        addError(
          "INVALID_EXTENDS",
          "$.extends",
          `Base theme "${input.extends}" is incomplete or has a cyclic extends chain.`,
        );
      } else {
        baseTokens = resolved;
        baseAppearance = base.appearance;
        extendedBaseId = input.extends;
      }
    }
  }

  // appearance
  let appearance: ThemeAppearance | undefined;
  if (hasOwn(input, "appearance") && input.appearance !== undefined) {
    if (!isThemeAppearance(input.appearance)) {
      addError(
        "INVALID_APPEARANCE",
        "$.appearance",
        `Invalid appearance ${quote(input.appearance)}; expected one of: ${THEME_APPEARANCES.join(", ")}.`,
      );
    } else {
      appearance = input.appearance;
    }
  } else if (baseAppearance) {
    appearance = baseAppearance;
  } else {
    addError(
      "MISSING_FIELD",
      "$.appearance",
      `Missing required field "appearance" (expected one of: ${THEME_APPEARANCES.join(", ")}).`,
    );
  }

  // tokens
  const overrides: PartialThemeTokens = {};
  const providedKeys = new Map<string, Set<string>>();
  let tokensPresent = false;
  if (hasOwn(input, "tokens") && input.tokens !== undefined) {
    tokensPresent = true;
    if (!isPlainObject(input.tokens)) {
      addError("INVALID_FIELD", "$.tokens", "Field \"tokens\" must be an object of token groups.");
    } else {
      const rawTokens = input.tokens;
      for (const groupKey of Object.keys(rawTokens)) {
        if (!isTokenGroupName(groupKey)) {
          addError(
            "UNKNOWN_TOKEN_GROUP",
            `$.tokens.${groupKey}`,
            `Unknown token group "${groupKey}".`,
          );
          continue;
        }
        const rawGroup = rawTokens[groupKey];
        if (!isPlainObject(rawGroup)) {
          addError(
            "INVALID_FIELD",
            `$.tokens.${groupKey}`,
            `Token group "${groupKey}" must be an object.`,
          );
          continue;
        }
        const groupSchema = TOKEN_SCHEMA[groupKey] as Record<string, TokenKind>;
        const accepted: Record<string, TokenValue> = {};
        const provided = new Set<string>();
        for (const key of Object.keys(rawGroup)) {
          const value = rawGroup[key];
          if (!hasOwn(groupSchema, key)) {
            addError(
              "UNKNOWN_TOKEN",
              `$.tokens.${groupKey}.${key}`,
              `Unknown token "${key}" in group "${groupKey}".`,
            );
            continue;
          }
          const expectedGroup = TOKEN_GROUP_BY_KEY.get(key);
          if (expectedGroup && expectedGroup !== groupKey) {
            addError(
              "UNKNOWN_TOKEN",
              `$.tokens.${groupKey}.${key}`,
              `Token "${key}" belongs to group "${expectedGroup}", not "${groupKey}".`,
            );
            continue;
          }
          if (value === undefined) continue;
          provided.add(key);
          const kind = groupSchema[key]!;
          const validation = validateTokenValue(kind, value);
          if (!validation.ok) {
            addError(
              validation.code ?? "INVALID_FIELD",
              `$.tokens.${groupKey}.${key}`,
              validation.message ?? `Invalid value for token "${groupKey}.${key}".`,
            );
          } else {
            accepted[key] = value as TokenValue;
          }
        }
        providedKeys.set(groupKey, provided);
        (overrides as Record<string, Record<string, TokenValue>>)[groupKey] = accepted;
      }
    }
  } else if (!baseTokens) {
    addError(
      "MISSING_FIELD",
      "$.tokens",
      'Missing required field "tokens" (or use "extends" to inherit from a base theme).',
    );
  }

  // Resolve every schema token, collecting missing ones.
  const resolvedTokens: Record<string, Record<string, TokenValue>> = {};
  for (const group of Object.keys(TOKEN_SCHEMA) as TokenGroupName[]) {
    const groupSchema = TOKEN_SCHEMA[group] as Record<string, TokenKind>;
    const groupOut: Record<string, TokenValue> = {};
    const baseGroup = baseTokens?.[group] as Record<string, TokenValue> | undefined;
    const overrideGroup = overrides[group] as Record<string, TokenValue> | undefined;
    const provided = providedKeys.get(group);
    for (const key of Object.keys(groupSchema)) {
      const value = overrideGroup?.[key] ?? baseGroup?.[key];
      if (value === undefined) {
        const wasProvided = provided?.has(key) ?? false;
        const inherited = baseGroup !== undefined && hasOwn(baseGroup, key);
        // Avoid noise when the entire tokens object is absent/invalid, and
        // when a provided token was already reported as invalid.
        if (
          !wasProvided &&
          !inherited &&
          hasOwn(input, "tokens") &&
          isPlainObject(input.tokens)
        ) {
          addError(
            "MISSING_TOKEN",
            `$.tokens.${group}.${key}`,
            `Missing required token "${group}.${key}" (${groupSchema[key]!}).`,
          );
        }
      } else {
        groupOut[key] = value;
      }
    }
    resolvedTokens[group] = groupOut;
  }

  if (errors.length > 0) {
    return { ok: false, errors };
  }
  if (
    id === undefined ||
    name === undefined ||
    appearance === undefined ||
    !tokensPresent && !baseTokens
  ) {
    // Defensive: should already be covered by errors above.
    addError("INVALID_ROOT", "$", "Theme is incomplete.");
    return { ok: false, errors };
  }

  const theme: Theme = {
    schemaVersion: THEME_SCHEMA_VERSION,
    id,
    name,
    appearance,
    ...(description !== undefined ? { description } : {}),
    ...(extendedBaseId !== undefined ? { extends: extendedBaseId } : {}),
    tokens: resolvedTokens as unknown as ThemeTokens,
  };
  return { ok: true, theme };
}

/** Throwing variant of `validateTheme`, useful for build scripts and fixtures. */
export function assertValidTheme(input: unknown, options?: ValidateThemeOptions): Theme {
  const result = validateTheme(input, options);
  if (!result.ok) {
    const details = result.errors.map((e) => `${e.path}: ${e.message}`).join("\n");
    throw new Error(`Invalid Atrium theme:\n${details}`);
  }
  return result.theme;
}

/** Lists the canonical annotation palette keys in display order. */
export const annotationPaletteKeys = ANNOTATION_PALETTE_KEYS;
