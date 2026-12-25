/**
 * Canonical Atrium theme schema.
 *
 * Every semantic token key becomes a CSS custom property `--atrium-<key>`
 * (see `compile.ts`). Components must consume semantic tokens only; raw color
 * literals belong exclusively in theme definition files.
 */

export const THEME_SCHEMA_VERSION = 1 as const;

export const THEME_APPEARANCES = ["dark", "light", "high-contrast"] as const;
export type ThemeAppearance = (typeof THEME_APPEARANCES)[number];

export type TokenKind =
  | "color"
  | "length"
  | "fontFamily"
  | "shadow"
  | "duration"
  | "easing"
  | "integer";

/**
 * Canonical token groups, keys and value kinds.
 * Group keys are stable JSON groups; token keys are globally unique and map
 * 1:1 to `--atrium-<key>` CSS custom properties.
 */
export const TOKEN_SCHEMA = {
  surfaces: {
    "bg-window": "color",
    "bg-panel": "color",
    "bg-panel-raised": "color",
    "bg-input": "color",
    "bg-toolbar": "color",
    "bg-canvas": "color",
    "bg-overlay": "color",
    "bg-hover": "color",
    "bg-active": "color",
    "bg-selected": "color",
    "bg-scrim": "color",
  },
  borders: {
    "border-subtle": "color",
    "border-default": "color",
    "border-strong": "color",
    "focus-ring": "color",
  },
  text: {
    "text-primary": "color",
    "text-secondary": "color",
    "text-muted": "color",
    "text-disabled": "color",
    "text-inverse": "color",
    "text-link": "color",
  },
  brand: {
    brand: "color",
    "brand-hover": "color",
    "brand-active": "color",
    "on-brand": "color",
  },
  status: {
    success: "color",
    "success-bg": "color",
    "success-border": "color",
    warning: "color",
    "warning-bg": "color",
    "warning-border": "color",
    danger: "color",
    "danger-bg": "color",
    "danger-border": "color",
    info: "color",
    "info-bg": "color",
    "info-border": "color",
  },
  diff: {
    "diff-add": "color",
    "diff-add-bg": "color",
    "diff-remove": "color",
    "diff-remove-bg": "color",
  },
  log: {
    "log-debug": "color",
    "log-info": "color",
    "log-warn": "color",
    "log-error": "color",
  },
  syntax: {
    "syntax-keyword": "color",
    "syntax-string": "color",
    "syntax-number": "color",
    "syntax-comment": "color",
    "syntax-function": "color",
    "syntax-type": "color",
    "syntax-variable": "color",
    "syntax-operator": "color",
    "syntax-punctuation": "color",
    "syntax-property": "color",
    "syntax-tag": "color",
    "syntax-attribute": "color",
    "syntax-constant": "color",
  },
  nodes: {
    "node-bg": "color",
    "node-border": "color",
    "node-text": "color",
    "node-selected": "color",
    "node-running": "color",
    "node-success": "color",
    "node-warning": "color",
    "node-danger": "color",
  },
  annotations: {
    "annotation-yellow": "color",
    "annotation-orange": "color",
    "annotation-red": "color",
    "annotation-pink": "color",
    "annotation-purple": "color",
    "annotation-blue": "color",
    "annotation-teal": "color",
    "annotation-green": "color",
  },
  radius: {
    "radius-sm": "length",
    "radius-md": "length",
    "radius-lg": "length",
    "radius-full": "length",
  },
  shadow: {
    "shadow-panel": "shadow",
    "shadow-modal": "shadow",
  },
  typography: {
    "font-sans": "fontFamily",
    "font-mono": "fontFamily",
    "text-xs": "length",
    "text-sm": "length",
    "text-base": "length",
    "text-lg": "length",
  },
  spacing: {
    "space-0": "length",
    "space-1": "length",
    "space-2": "length",
    "space-3": "length",
    "space-4": "length",
    "space-5": "length",
    "space-6": "length",
    "space-8": "length",
    "space-10": "length",
    "space-12": "length",
  },
  layers: {
    "z-base": "integer",
    "z-dropdown": "integer",
    "z-sticky": "integer",
    "z-overlay": "integer",
    "z-modal": "integer",
    "z-toast": "integer",
    "z-tooltip": "integer",
  },
  motion: {
    "motion-fast": "duration",
    "motion-normal": "duration",
    "motion-slow": "duration",
    "motion-ease": "easing",
    "motion-ease-emphasized": "easing",
  },
} as const satisfies Record<string, Record<string, TokenKind>>;

type TokenValueFor<K> = K extends "integer" ? number : string;

export type ThemeTokens = {
  -readonly [G in keyof typeof TOKEN_SCHEMA]: {
    -readonly [K in keyof (typeof TOKEN_SCHEMA)[G]]: TokenValueFor<
      (typeof TOKEN_SCHEMA)[G][K]
    >;
  };
};

export type TokenGroupName = keyof typeof TOKEN_SCHEMA;
export type TokenValue = string | number;
export type PartialThemeTokens = {
  [G in TokenGroupName]?: Partial<ThemeTokens[G]>;
};

export type ThemeId = string;

export interface Theme {
  schemaVersion: typeof THEME_SCHEMA_VERSION;
  id: ThemeId;
  name: string;
  appearance: ThemeAppearance;
  description?: string;
  /** Optional base theme id; custom themes inherit unspecified tokens. */
  extends?: ThemeId;
  tokens: ThemeTokens;
}

/**
 * Input shape accepted from theme editor JSON / server sync. `appearance` is
 * optional when `extends` names a base theme; missing tokens are inherited.
 */
export interface ThemeInput {
  schemaVersion: number;
  id: string;
  name: string;
  appearance?: ThemeAppearance;
  description?: string;
  extends?: string;
  tokens?: PartialThemeTokens;
}

export const THEME_ID_PATTERN = /^[a-z0-9][a-z0-9-]{1,62}$/;

export const DEFAULT_THEME_ID = "atrium-dark";

export const ANNOTATION_PALETTE_KEYS = [
  "annotation-yellow",
  "annotation-orange",
  "annotation-red",
  "annotation-pink",
  "annotation-purple",
  "annotation-blue",
  "annotation-teal",
  "annotation-green",
] as const;

export const SYNTAX_TOKEN_KEYS = Object.keys(TOKEN_SCHEMA.syntax) as Array<
  keyof typeof TOKEN_SCHEMA.syntax
>;

export interface TokenDefinition {
  group: TokenGroupName;
  key: string;
  kind: TokenKind;
}

/** Flat, deterministic list of every semantic token defined by the schema. */
export const TOKEN_DEFINITIONS: readonly TokenDefinition[] = (() => {
  const definitions: TokenDefinition[] = [];
  const seen = new Set<string>();
  for (const group of Object.keys(TOKEN_SCHEMA) as TokenGroupName[]) {
    const groupSchema = TOKEN_SCHEMA[group] as Record<string, TokenKind>;
    for (const key of Object.keys(groupSchema)) {
      if (seen.has(key)) {
        throw new Error(`Duplicate semantic token key in schema: ${key}`);
      }
      seen.add(key);
      const kind = groupSchema[key];
      if (!kind) {
        throw new Error(`Missing token kind for ${group}.${key}`);
      }
      definitions.push({ group, key, kind });
    }
  }
  return definitions;
})();

export const ALL_TOKEN_KEYS: readonly string[] = TOKEN_DEFINITIONS.map((d) => d.key);

export const TOKEN_KIND_BY_KEY: ReadonlyMap<string, TokenKind> = new Map(
  TOKEN_DEFINITIONS.map((d) => [d.key, d.kind]),
);

export const TOKEN_GROUP_BY_KEY: ReadonlyMap<string, TokenGroupName> = new Map(
  TOKEN_DEFINITIONS.map((d) => [d.key, d.group]),
);

export function isThemeAppearance(value: unknown): value is ThemeAppearance {
  return (
    typeof value === "string" &&
    (THEME_APPEARANCES as readonly string[]).includes(value)
  );
}

export function isTokenGroupName(value: string): value is TokenGroupName {
  return Object.prototype.hasOwnProperty.call(TOKEN_SCHEMA, value);
}

/** Returns the raw token value by its canonical key (e.g. `text-primary`). */
export function getTokenValue(
  theme: Pick<Theme, "tokens">,
  key: string,
): TokenValue | undefined {
  const group = TOKEN_GROUP_BY_KEY.get(key);
  if (!group) return undefined;
  const tokens = theme.tokens[group] as Record<string, TokenValue>;
  return tokens[key];
}
