import { test } from "node:test";
import { strict as assert } from "node:assert";
import {
  ALL_TOKEN_KEYS,
  ANNOTATION_PALETTE_KEYS,
  BUILT_IN_THEME_IDS,
  BUILT_IN_THEMES,
  THEME_SCHEMA_VERSION,
  TOKEN_DEFINITIONS,
  TOKEN_SCHEMA,
  assertValidTheme,
  atriumDarkTheme,
  atriumLightTheme,
  themeToJson,
  validateTheme,
  type ThemeValidationError,
  type ThemeValidationResult,
} from "../index.js";

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function expectInvalid(result: ThemeValidationResult): ThemeValidationError[] {
  assert.equal(result.ok, false);
  if (result.ok) throw new Error("Expected validation to fail");
  return result.errors;
}

function findError(
  errors: readonly ThemeValidationError[],
  code: string,
  path?: string,
): ThemeValidationError | undefined {
  return errors.find(
    (error) => error.code === code && (path === undefined || error.path === path),
  );
}

test("schema defines all documented semantic token groups and required keys", () => {
  assert.equal(THEME_SCHEMA_VERSION, 1);
  assert.deepEqual(Object.keys(TOKEN_SCHEMA), [
    "surfaces",
    "borders",
    "text",
    "brand",
    "status",
    "diff",
    "log",
    "syntax",
    "nodes",
    "annotations",
    "radius",
    "shadow",
    "typography",
    "spacing",
    "layers",
    "motion",
  ]);

  assert.deepEqual(Object.keys(TOKEN_SCHEMA.surfaces), [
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
    "bg-scrim",
  ]);
  assert.deepEqual(Object.keys(TOKEN_SCHEMA.borders), [
    "border-subtle",
    "border-default",
    "border-strong",
    "focus-ring",
  ]);
  assert.deepEqual(Object.keys(TOKEN_SCHEMA.text), [
    "text-primary",
    "text-secondary",
    "text-muted",
    "text-disabled",
    "text-inverse",
    "text-link",
  ]);
  assert.deepEqual(Object.keys(TOKEN_SCHEMA.brand), [
    "brand",
    "brand-hover",
    "brand-active",
    "on-brand",
  ]);
  for (const status of ["success", "warning", "danger", "info"]) {
    assert.equal(TOKEN_SCHEMA.status[status as keyof typeof TOKEN_SCHEMA.status], "color");
    assert.equal(
      TOKEN_SCHEMA.status[`${status}-bg` as keyof typeof TOKEN_SCHEMA.status],
      "color",
    );
    assert.equal(
      TOKEN_SCHEMA.status[`${status}-border` as keyof typeof TOKEN_SCHEMA.status],
      "color",
    );
  }
  for (const key of [
    "diff-add",
    "diff-remove",
    "log-debug",
    "log-info",
    "log-warn",
    "log-error",
    "node-bg",
    "node-text",
  ]) {
    assert.ok(ALL_TOKEN_KEYS.includes(key), `missing token ${key}`);
  }
  assert.ok(Object.keys(TOKEN_SCHEMA.syntax).every((key) => key.startsWith("syntax-")));
  assert.ok(Object.keys(TOKEN_SCHEMA.syntax).length >= 8);
  assert.deepEqual(Object.keys(TOKEN_SCHEMA.annotations), [...ANNOTATION_PALETTE_KEYS]);
  for (const key of ["radius-sm", "radius-md", "radius-lg"]) {
    assert.ok(ALL_TOKEN_KEYS.includes(key));
  }
  for (const key of ["shadow-panel", "shadow-modal"]) {
    assert.ok(ALL_TOKEN_KEYS.includes(key));
  }
  for (const key of ["font-sans", "font-mono", "text-xs", "text-sm", "text-base", "text-lg"]) {
    assert.ok(ALL_TOKEN_KEYS.includes(key));
  }
  assert.ok(ALL_TOKEN_KEYS.some((key) => key.startsWith("space-")));
  assert.ok(ALL_TOKEN_KEYS.some((key) => key.startsWith("z-")));
  assert.ok(ALL_TOKEN_KEYS.some((key) => key.startsWith("motion-")));

  // Token keys are globally unique and every definition carries a kind.
  assert.equal(new Set(ALL_TOKEN_KEYS).size, ALL_TOKEN_KEYS.length);
  assert.equal(TOKEN_DEFINITIONS.length, ALL_TOKEN_KEYS.length);
  assert.ok(TOKEN_DEFINITIONS.every((definition) => definition.kind.length > 0));
});

test("all built-in themes validate as complete themes and survive JSON round-trip", () => {
  assert.equal(BUILT_IN_THEMES.length, BUILT_IN_THEME_IDS.length);
  for (const theme of BUILT_IN_THEMES) {
    const input = cloneJson(theme);
    const result = validateTheme(input);
    assert.equal(result.ok, true, `built-in theme ${theme.id} should validate`);
    if (!result.ok) continue;
    assert.deepEqual(result.theme, input);
    assert.deepEqual(result.theme, theme);

    const roundTripped = validateTheme(JSON.parse(themeToJson(theme)));
    assert.equal(roundTripped.ok, true);
    if (roundTripped.ok) assert.deepEqual(roundTripped.theme, theme);
  }
});

test("validateTheme accepts unknown-shaped JSON input without mutating it", () => {
  const input = cloneJson(atriumDarkTheme);
  const before = cloneJson(input);
  const result = validateTheme(input);
  assert.equal(result.ok, true);
  assert.deepEqual(input, before);
});

test("validateTheme rejects non-object roots", () => {
  for (const input of [null, undefined, 42, "theme", [], true]) {
    const errors = expectInvalid(validateTheme(input));
    assert.ok(findError(errors, "INVALID_ROOT", "$"));
  }
});

test("validateTheme rejects unknown root fields", () => {
  const input = cloneJson(atriumDarkTheme) as unknown as Record<string, unknown>;
  input.accent = "#ff00ff";
  const errors = expectInvalid(validateTheme(input));
  const error = findError(errors, "UNKNOWN_FIELD", "$.accent");
  assert.ok(error);
  assert.match(error.message, /Unknown theme field/);
});

test("validateTheme rejects unknown token groups and unknown token keys", () => {
  const withGroup = cloneJson(atriumDarkTheme) as Record<string, any>;
  withGroup.tokens.extra = { foo: "#ffffff" };
  const groupErrors = expectInvalid(validateTheme(withGroup));
  assert.ok(findError(groupErrors, "UNKNOWN_TOKEN_GROUP", "$.tokens.extra"));

  const withKey = cloneJson(atriumDarkTheme) as Record<string, any>;
  withKey.tokens.surfaces["bg-window-typo"] = "#000000";
  const keyErrors = expectInvalid(validateTheme(withKey));
  assert.ok(findError(keyErrors, "UNKNOWN_TOKEN", "$.tokens.surfaces.bg-window-typo"));

  // A known token in the wrong group is rejected, not silently moved.
  const wrongGroup = cloneJson(atriumDarkTheme) as Record<string, any>;
  wrongGroup.tokens.borders["bg-window"] = "#000000";
  const wrongGroupErrors = expectInvalid(validateTheme(wrongGroup));
  assert.ok(
    findError(wrongGroupErrors, "UNKNOWN_TOKEN", "$.tokens.borders.bg-window"),
  );
});

test("validateTheme reports missing semantic tokens with their path", () => {
  const input = cloneJson(atriumDarkTheme) as Record<string, any>;
  delete input.tokens.surfaces["bg-window"];
  delete input.tokens.text["text-primary"];
  delete input.tokens.motion["motion-ease"];
  const errors = expectInvalid(validateTheme(input));
  assert.ok(findError(errors, "MISSING_TOKEN", "$.tokens.surfaces.bg-window"));
  assert.ok(findError(errors, "MISSING_TOKEN", "$.tokens.text.text-primary"));
  assert.ok(findError(errors, "MISSING_TOKEN", "$.tokens.motion.motion-ease"));
  assert.match(
    errors.find((e) => e.path === "$.tokens.motion.motion-ease")?.message ?? "",
    /missing required token/i,
  );

  const noTokens = cloneJson(atriumDarkTheme) as Record<string, any>;
  delete noTokens.tokens;
  const noTokenErrors = expectInvalid(validateTheme(noTokens));
  assert.ok(findError(noTokenErrors, "MISSING_FIELD", "$.tokens"));
});

test("validateTheme validates schema version and required metadata fields", () => {
  const wrongVersion = cloneJson(atriumDarkTheme) as Record<string, any>;
  wrongVersion.schemaVersion = 2;
  const versionErrors = expectInvalid(validateTheme(wrongVersion));
  const versionError = findError(versionErrors, "UNSUPPORTED_SCHEMA_VERSION", "$.schemaVersion");
  assert.ok(versionError);
  assert.match(versionError.message, /supports schemaVersion 1/);

  const stringVersion = cloneJson(atriumDarkTheme) as Record<string, any>;
  stringVersion.schemaVersion = "1";
  assert.ok(
    findError(
      expectInvalid(validateTheme(stringVersion)),
      "UNSUPPORTED_SCHEMA_VERSION",
      "$.schemaVersion",
    ),
  );

  const missingVersion = cloneJson(atriumDarkTheme) as Record<string, any>;
  delete missingVersion.schemaVersion;
  assert.ok(
    findError(expectInvalid(validateTheme(missingVersion)), "MISSING_FIELD", "$.schemaVersion"),
  );

  const badId = cloneJson(atriumDarkTheme) as Record<string, any>;
  badId.id = "Bad ID; drop table";
  assert.ok(findError(expectInvalid(validateTheme(badId)), "INVALID_THEME_ID", "$.id"));

  const missingAppearance = cloneJson(atriumDarkTheme) as Record<string, any>;
  delete missingAppearance.appearance;
  assert.ok(
    findError(
      expectInvalid(validateTheme(missingAppearance)),
      "MISSING_FIELD",
      "$.appearance",
    ),
  );

  const badAppearance = cloneJson(atriumDarkTheme) as Record<string, any>;
  badAppearance.appearance = "neon";
  assert.ok(
    findError(expectInvalid(validateTheme(badAppearance)), "INVALID_APPEARANCE", "$.appearance"),
  );

  const emptyName = cloneJson(atriumDarkTheme) as Record<string, any>;
  emptyName.name = "   ";
  assert.ok(findError(expectInvalid(validateTheme(emptyName)), "INVALID_FIELD", "$.name"));
});

test("validateTheme rejects invalid color formats across every color group", () => {
  const cases: Array<[string, string, (theme: Record<string, any>) => void]> = [
    ["hex too short", "$.tokens.surfaces.bg-window", (t) => (t.tokens.surfaces["bg-window"] = "#12")],
    ["named color", "$.tokens.text.text-primary", (t) => (t.tokens.text["text-primary"] = "red")],
    ["rgb out of range", "$.tokens.brand.brand", (t) => (t.tokens.brand.brand = "rgb(300, 0, 0)")],
    ["rgba bad alpha", "$.tokens.status.danger", (t) => (t.tokens.status.danger = "rgba(255, 0, 0, 2)")],
    ["css var injection", "$.tokens.borders.focus-ring", (t) => (t.tokens.borders["focus-ring"] = "var(--x)")],
    ["url injection", "$.tokens.diff.diff-add", (t) => (t.tokens.diff["diff-add"] = "url(#fff)")],
    ["hsl bad saturation", "$.tokens.log.log-info", (t) => (t.tokens.log["log-info"] = "hsl(200, 120%, 50%)")],
    ["number instead of string", "$.tokens.nodes.node-bg", (t) => (t.tokens.nodes["node-bg"] = 123)],
  ];
  for (const [label, path, mutate] of cases) {
    const input = cloneJson(atriumDarkTheme) as Record<string, any>;
    mutate(input);
    const errors = expectInvalid(validateTheme(input));
    const error = errors.find((e) => e.path === path);
    assert.ok(error, `${label}: expected error at ${path}; got ${JSON.stringify(errors)}`);
    assert.equal(error.code, "INVALID_COLOR", `${label}: expected INVALID_COLOR`);
  }
});

test("validateTheme accepts supported color formats in theme overrides", () => {
  const input = cloneJson(atriumDarkTheme) as Record<string, any>;
  input.tokens.surfaces["bg-hover"] = "rgb(36, 43, 54)";
  input.tokens.surfaces["bg-active"] = "rgba(44, 53, 66, 0.95)";
  input.tokens.surfaces["bg-selected"] = "hsl(182, 44%, 18%)";
  input.tokens.surfaces["bg-toolbar"] = "#234";
  input.tokens.surfaces["bg-input"] = "#112233cc";
  const result = validateTheme(input);
  assert.equal(result.ok, true, JSON.stringify(result.ok ? "" : result.errors));
  if (!result.ok) return;
  assert.equal(result.theme.tokens.surfaces["bg-hover"], "rgb(36, 43, 54)");
  assert.equal(result.theme.tokens.surfaces["bg-selected"], "hsl(182, 44%, 18%)");
});

test("validateTheme rejects invalid non-color token formats", () => {
  const cases: Array<{
    label: string;
    path: string;
    code: string;
    mutate: (theme: Record<string, any>) => void;
  }> = [
    {
      label: "unitless radius",
      path: "$.tokens.radius.radius-sm",
      code: "INVALID_LENGTH",
      mutate: (t) => (t.tokens.radius["radius-sm"] = "4"),
    },
    {
      label: "negative spacing",
      path: "$.tokens.spacing.space-2",
      code: "INVALID_LENGTH",
      mutate: (t) => (t.tokens.spacing["space-2"] = "-8px"),
    },
    {
      label: "calc in font size",
      path: "$.tokens.typography.text-base",
      code: "INVALID_LENGTH",
      mutate: (t) => (t.tokens.typography["text-base"] = "calc(12px + 1px)"),
    },
    {
      label: "font family injection",
      path: "$.tokens.typography.font-sans",
      code: "INVALID_FONT_FAMILY",
      mutate: (t) => (t.tokens.typography["font-sans"] = "Arial; color: red"),
    },
    {
      label: "shadow url",
      path: "$.tokens.shadow.shadow-panel",
      code: "INVALID_SHADOW",
      mutate: (t) => (t.tokens.shadow["shadow-panel"] = "0 0 4px url(x)"),
    },
    {
      label: "bad duration",
      path: "$.tokens.motion.motion-fast",
      code: "INVALID_DURATION",
      mutate: (t) => (t.tokens.motion["motion-fast"] = "fast"),
    },
    {
      label: "bad easing keyword",
      path: "$.tokens.motion.motion-ease",
      code: "INVALID_EASING",
      mutate: (t) => (t.tokens.motion["motion-ease"] = "bounce"),
    },
    {
      label: "cubic-bezier x out of range",
      path: "$.tokens.motion.motion-ease",
      code: "INVALID_EASING",
      mutate: (t) => (t.tokens.motion["motion-ease"] = "cubic-bezier(1.5, 0, 0, 1)"),
    },
    {
      label: "z-index string",
      path: "$.tokens.layers.z-modal",
      code: "INVALID_INTEGER",
      mutate: (t) => (t.tokens.layers["z-modal"] = "1300"),
    },
    {
      label: "z-index fraction",
      path: "$.tokens.layers.z-modal",
      code: "INVALID_INTEGER",
      mutate: (t) => (t.tokens.layers["z-modal"] = 13.5),
    },
  ];
  for (const testCase of cases) {
    const input = cloneJson(atriumDarkTheme) as Record<string, any>;
    testCase.mutate(input);
    const errors = expectInvalid(validateTheme(input));
    const error = errors.find((e) => e.path === testCase.path);
    assert.ok(
      error,
      `${testCase.label}: expected error at ${testCase.path}; got ${JSON.stringify(errors)}`,
    );
    assert.equal(error.code, testCase.code, testCase.label);
  }
});

test("custom themes can extend a built-in base theme", () => {
  const custom = {
    schemaVersion: 1,
    id: "custom-ocean",
    name: "Ocean",
    extends: "atrium-dark",
    tokens: {
      brand: { brand: "#0ea5e9", "on-brand": "#001018" },
      surfaces: { "bg-window": "#081018" },
    },
  };
  const result = validateTheme(custom);
  assert.equal(result.ok, true, JSON.stringify(result.ok ? "" : result.errors));
  if (!result.ok) return;
  const theme = result.theme;
  assert.equal(theme.id, "custom-ocean");
  assert.equal(theme.name, "Ocean");
  assert.equal(theme.extends, "atrium-dark");
  assert.equal(theme.appearance, "dark");
  assert.equal(theme.tokens.brand.brand, "#0ea5e9");
  assert.equal(theme.tokens.surfaces["bg-window"], "#081018");
  // Inherited tokens and geometry come from the base theme.
  assert.equal(theme.tokens.surfaces["bg-panel"], atriumDarkTheme.tokens.surfaces["bg-panel"]);
  assert.equal(theme.tokens.text["text-primary"], atriumDarkTheme.tokens.text["text-primary"]);
  assert.equal(theme.tokens.radius["radius-md"], atriumDarkTheme.tokens.radius["radius-md"]);
  assert.equal(theme.tokens.layers["z-modal"], atriumDarkTheme.tokens.layers["z-modal"]);
  // Base theme is not mutated.
  assert.equal(atriumDarkTheme.tokens.brand.brand, "#14b8a6");
  assert.equal(atriumDarkTheme.tokens.surfaces["bg-window"], "#0f1115");

  // The resolved theme can itself be re-validated and round-tripped.
  const again = validateTheme(JSON.parse(themeToJson(theme)));
  assert.equal(again.ok, true);
  if (again.ok) assert.deepEqual(again.theme, theme);
});

test("custom theme extends can inherit appearance and omit tokens entirely", () => {
  const alias = { schemaVersion: 1, id: "custom-alias", name: "Alias", extends: "atrium-light" };
  const result = validateTheme(alias);
  assert.equal(result.ok, true, JSON.stringify(result.ok ? "" : result.errors));
  if (!result.ok) return;
  assert.equal(result.theme.appearance, "light");
  assert.deepEqual(result.theme.tokens, atriumLightTheme.tokens);

  const overrideAppearance = {
    schemaVersion: 1,
    id: "custom-light-from-dark",
    name: "Light from Dark",
    extends: "atrium-dark",
    appearance: "light",
    tokens: {},
  };
  const overrideResult = validateTheme(overrideAppearance);
  assert.equal(overrideResult.ok, true);
  if (overrideResult.ok) {
    assert.equal(overrideResult.theme.appearance, "light");
    assert.deepEqual(overrideResult.theme.tokens, atriumDarkTheme.tokens);
  }
});

test("validateTheme reports clear errors for extends failures", () => {
  const unknownBase = {
    schemaVersion: 1,
    id: "custom-x",
    name: "X",
    extends: "no-such-theme",
    tokens: {},
  };
  assert.ok(
    findError(expectInvalid(validateTheme(unknownBase)), "UNKNOWN_BASE_THEME", "$.extends"),
  );

  const selfExtend = {
    schemaVersion: 1,
    id: "custom-y",
    name: "Y",
    extends: "custom-y",
    tokens: {},
  };
  assert.ok(findError(expectInvalid(validateTheme(selfExtend)), "INVALID_EXTENDS", "$.extends"));

  const badExtends = {
    schemaVersion: 1,
    id: "custom-z",
    name: "Z",
    extends: "../evil",
    tokens: {},
  };
  assert.ok(findError(expectInvalid(validateTheme(badExtends)), "INVALID_EXTENDS", "$.extends"));
});

test("extends still rejects unknown keys and invalid values", () => {
  const unknownKey = {
    schemaVersion: 1,
    id: "custom-bad",
    name: "Bad",
    extends: "atrium-dark",
    tokens: { surfaces: { "bg-windowx": "#000000" } },
  };
  assert.ok(
    findError(
      expectInvalid(validateTheme(unknownKey)),
      "UNKNOWN_TOKEN",
      "$.tokens.surfaces.bg-windowx",
    ),
  );

  const invalidColor = {
    schemaVersion: 1,
    id: "custom-bad-color",
    name: "Bad color",
    extends: "atrium-dark",
    tokens: { text: { "text-primary": "not-a-color" } },
  };
  assert.ok(
    findError(
      expectInvalid(validateTheme(invalidColor)),
      "INVALID_COLOR",
      "$.tokens.text.text-primary",
    ),
  );
});

test("custom themes can extend a supplied custom base", () => {
  const baseResult = validateTheme({
    schemaVersion: 1,
    id: "custom-base",
    name: "Base",
    extends: "atrium-dark",
    tokens: { surfaces: { "bg-panel": "#101010" } },
  });
  assert.equal(baseResult.ok, true);
  if (!baseResult.ok) return;

  const childResult = validateTheme(
    {
      schemaVersion: 1,
      id: "custom-child",
      name: "Child",
      extends: "custom-base",
      tokens: { text: { "text-link": "#38bdf8" } },
    },
    { baseThemes: { "custom-base": baseResult.theme } },
  );
  assert.equal(childResult.ok, true, JSON.stringify(childResult.ok ? "" : childResult.errors));
  if (!childResult.ok) return;
  assert.equal(childResult.theme.tokens.surfaces["bg-panel"], "#101010");
  assert.equal(childResult.theme.tokens.text["text-link"], "#38bdf8");
  assert.equal(childResult.theme.tokens.radius["radius-md"], atriumDarkTheme.tokens.radius["radius-md"]);
});

test("partial themes without extends fail with missing-token errors", () => {
  const partial = {
    schemaVersion: 1,
    id: "custom-partial",
    name: "Partial",
    appearance: "dark",
    tokens: { surfaces: { "bg-window": "#000000" } },
  };
  const errors = expectInvalid(validateTheme(partial));
  assert.ok(errors.length > 100, "expected missing-token errors for every unspecified token");
  assert.ok(errors.every((error) => error.code === "MISSING_TOKEN"));
  assert.ok(findError(errors, "MISSING_TOKEN", "$.tokens.surfaces.bg-panel"));
  assert.ok(!errors.some((error) => error.path === "$.tokens.surfaces.bg-window"));
});

test("assertValidTheme returns theme or throws readable validation errors", () => {
  const valid = assertValidTheme(cloneJson(atriumDarkTheme));
  assert.equal(valid.id, "atrium-dark");
  assert.throws(
    () =>
      assertValidTheme({
        schemaVersion: 1,
        id: "custom-bad",
        name: "Bad",
        appearance: "dark",
        tokens: {},
      }),
    (error: unknown) => {
      assert.ok(error instanceof Error);
      assert.match(error.message, /Missing required token/);
      return true;
    },
  );
});
