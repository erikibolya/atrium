import { test } from "node:test";
import { strict as assert } from "node:assert";
import {
  ALL_TOKEN_KEYS,
  BUILT_IN_THEMES,
  TOKEN_DEFINITIONS,
  atriumBrandTheme,
  atriumDarkTheme,
  atriumLightTheme,
  colorSchemeForTheme,
  compileTheme,
  compileThemeJson,
  compileThemesCss,
  cssVarName,
  themeSelector,
  themeToCssVariables,
  validateTheme,
  type Theme,
} from "../index.js";

function countVariableDeclarations(css: string): number {
  return (css.match(/^\s*--atrium-[a-z0-9-]+:/gm) ?? []).length;
}

function getBlock(css: string, selector: string): string {
  const start = css.indexOf(`${selector} {`);
  assert.ok(start >= 0, `selector ${selector} not found in CSS`);
  const end = css.indexOf("\n}", start);
  assert.ok(end >= 0, `unterminated block for ${selector}`);
  return css.slice(start, end + 2);
}

function customThemeJson(): Record<string, unknown> {
  return {
    schemaVersion: 1,
    id: "custom-ocean",
    name: "Ocean Custom",
    extends: "atrium-dark",
    tokens: {
      brand: { brand: "#0ea5e9", "on-brand": "#001018" },
      surfaces: { "bg-window": "#081018" },
    },
  };
}

test("cssVarName and selectors follow the --atrium-* convention", () => {
  assert.equal(cssVarName("bg-window"), "--atrium-bg-window");
  assert.equal(cssVarName("motion-ease-emphasized"), "--atrium-motion-ease-emphasized");
  assert.equal(themeSelector("atrium-dark"), ':root[data-atrium-theme="atrium-dark"]');
  assert.throws(() => themeSelector("bad id"), /Invalid theme id/);
  assert.throws(() => themeSelector('x"] { }'), /Invalid theme id/);
  assert.equal(colorSchemeForTheme(atriumDarkTheme), "dark");
  assert.equal(colorSchemeForTheme(atriumLightTheme), "light");
  assert.equal(colorSchemeForTheme({ appearance: "high-contrast" }), "dark");
});

test("themeToCssVariables exposes every semantic token with typed values", () => {
  for (const theme of BUILT_IN_THEMES) {
    const variables = themeToCssVariables(theme);
    assert.equal(Object.keys(variables).length, TOKEN_DEFINITIONS.length);
    assert.equal(Object.keys(variables).length, ALL_TOKEN_KEYS.length);
    for (const definition of TOKEN_DEFINITIONS) {
      const name = `--atrium-${definition.key}`;
      assert.ok(name in variables, `missing CSS variable ${name} for ${theme.id}`);
      assert.equal(typeof variables[name], "string");
    }
  }
  const darkVars = themeToCssVariables(atriumDarkTheme);
  assert.equal(darkVars["--atrium-bg-window"], "#0f1115");
  assert.equal(darkVars["--atrium-bg-panel"], "#161a21");
  assert.equal(darkVars["--atrium-text-primary"], "#e6ebf2");
  assert.equal(darkVars["--atrium-radius-md"], "6px");
  assert.equal(darkVars["--atrium-font-mono"], atriumDarkTheme.tokens.typography["font-mono"]);
  assert.equal(darkVars["--atrium-z-modal"], "1300");
  assert.equal(darkVars["--atrium-motion-normal"], "200ms");
  assert.deepEqual(Object.keys(darkVars), ALL_TOKEN_KEYS.map((key) => `--atrium-${key}`));
});

test("compileTheme emits scoped CSS custom properties for a theme", () => {
  const css = compileTheme(atriumLightTheme);
  assert.match(css, /^\/\* Atrium theme: Atrium Light \(atrium-light\) - schema v1 \*\/\n/);
  assert.ok(css.includes(':root[data-atrium-theme="atrium-light"] {'));
  assert.ok(css.includes("  color-scheme: light;"));
  assert.ok(css.includes("  --atrium-bg-panel: #ffffff;"));
  assert.ok(css.includes("  --atrium-brand: #0f766e;"));
  assert.ok(css.includes("  --atrium-z-tooltip: 1500;"));
  assert.equal(countVariableDeclarations(css), ALL_TOKEN_KEYS.length);
  assert.equal((css.match(/\{/g) ?? []).length, 1);
  assert.equal((css.match(/\}/g) ?? []).length, 1);
  assert.ok(css.endsWith("}\n"));

  const darkCss = compileTheme(atriumDarkTheme);
  assert.ok(darkCss.includes(':root[data-atrium-theme="atrium-dark"] {'));
  assert.ok(darkCss.includes("  color-scheme: dark;"));
  assert.ok(darkCss.includes("  --atrium-bg-window: #0f1115;"));
  assert.ok(darkCss.includes("  --atrium-on-brand: #04211e;"));
});

test("compileTheme supports custom selectors and formatting options", () => {
  const css = compileTheme(atriumBrandTheme, {
    selector: ':root[data-atrium-theme="atrium-brand"], .atrium-scope[data-atrium-theme="atrium-brand"]',
    includeHeaderComment: false,
    includeColorScheme: false,
    includeThemeComment: true,
  });
  assert.ok(
    css.startsWith(
      ':root[data-atrium-theme="atrium-brand"], .atrium-scope[data-atrium-theme="atrium-brand"] {',
    ),
  );
  assert.ok(css.includes("/* Atrium Brand (atrium-brand) - schema v1 */"));
  assert.ok(!css.includes("color-scheme:"));
  assert.ok(!css.includes("/* Atrium theme:"));
  assert.equal(countVariableDeclarations(css), ALL_TOKEN_KEYS.length);
});

test("compileTheme refuses unsafe hand-built token values and selectors", () => {
  const unsafeValue = JSON.parse(JSON.stringify(atriumDarkTheme)) as Theme;
  unsafeValue.tokens.surfaces["bg-window"] = "#000; } body { display: none";
  assert.throws(
    () => compileTheme(unsafeValue),
    /unsafe CSS value/i,
    "injected token value must be rejected",
  );
  assert.throws(() => themeToCssVariables(unsafeValue), /unsafe CSS value/i);

  assert.throws(
    () => compileTheme(atriumDarkTheme, { selector: ":root { } body" }),
    /Invalid CSS selector/,
  );

  const badId = JSON.parse(JSON.stringify(atriumDarkTheme)) as Theme;
  badId.id = 'dark"] { }';
  assert.throws(() => compileTheme(badId), /Invalid theme id/);
});

test("compileThemesCss emits default :root plus scoped selectors for all built-ins", () => {
  const css = compileThemesCss();
  const rootBlock = getBlock(css, ":root");
  assert.ok(rootBlock.includes("  --atrium-bg-window: #0f1115;"));
  assert.ok(rootBlock.includes("  --atrium-brand: #14b8a6;"));
  assert.ok(rootBlock.includes("  /* Atrium Dark (atrium-dark) - schema v1 */"));
  assert.ok(rootBlock.includes("  color-scheme: dark;"));

  for (const theme of BUILT_IN_THEMES) {
    const selector = `:root[data-atrium-theme="${theme.id}"]`;
    const block = getBlock(css, selector);
    assert.equal(countVariableDeclarations(block), ALL_TOKEN_KEYS.length);
    assert.ok(block.includes(`  --atrium-bg-window: ${theme.tokens.surfaces["bg-window"]};`));
  }

  const lightBlock = getBlock(css, ':root[data-atrium-theme="atrium-light"]');
  assert.ok(lightBlock.includes("  --atrium-bg-panel: #ffffff;"));
  assert.ok(lightBlock.includes("  color-scheme: light;"));
  const brandBlock = getBlock(css, ':root[data-atrium-theme="atrium-brand"]');
  assert.ok(brandBlock.includes("  --atrium-brand: #14b8a6;"));
  assert.ok(brandBlock.includes("  --atrium-bg-selected: #0f766e;"));
  const hcBlock = getBlock(css, ':root[data-atrium-theme="atrium-high-contrast"]');
  assert.ok(hcBlock.includes("  --atrium-bg-window: #000000;"));
  assert.ok(hcBlock.includes("  --atrium-focus-ring: #ffe600;"));
});

test("compileThemesCss options control default root, theme order and selector factory", () => {
  const noRoot = compileThemesCss([atriumLightTheme, atriumDarkTheme], {
    defaultThemeId: "atrium-light",
    includeDefaultRoot: false,
    includeHeaderComment: false,
  });
  assert.ok(!noRoot.includes("\n:root {") && !noRoot.startsWith(":root {"));
  assert.ok(noRoot.includes(':root[data-atrium-theme="atrium-light"] {'));
  assert.ok(noRoot.includes(':root[data-atrium-theme="atrium-dark"] {'));
  assert.ok(noRoot.indexOf("atrium-light") < noRoot.indexOf("atrium-dark"));

  const withLightRoot = compileThemesCss([atriumLightTheme, atriumDarkTheme], {
    defaultThemeId: "atrium-light",
  });
  const lightRoot = getBlock(withLightRoot, ":root");
  assert.ok(lightRoot.includes("  --atrium-bg-panel: #ffffff;"));
  assert.ok(lightRoot.includes("  color-scheme: light;"));

  const scoped = compileThemesCss([atriumDarkTheme], {
    selectorForTheme: (id) => `[data-atrium-theme="${id}"]`,
  });
  assert.ok(scoped.includes('[data-atrium-theme="atrium-dark"] {'));

  assert.throws(() => compileThemesCss([atriumLightTheme], { defaultThemeId: "atrium-dark" }), /not in the provided themes/);
  assert.throws(() => compileThemesCss([]), /at least one theme/);
});

test("compileThemeJson validates and compiles custom theme JSON extending a built-in theme", () => {
  const result = compileThemeJson(customThemeJson());
  assert.equal(result.ok, true, JSON.stringify(result.ok ? "" : result.errors));
  if (!result.ok) return;
  assert.equal(result.theme.id, "custom-ocean");
  assert.equal(result.theme.name, "Ocean Custom");
  assert.equal(result.theme.extends, "atrium-dark");
  assert.equal(result.theme.tokens.brand.brand, "#0ea5e9");
  assert.equal(result.theme.tokens.surfaces["bg-panel"], "#161a21");
  assert.ok(result.css.includes(':root[data-atrium-theme="custom-ocean"] {'));
  assert.ok(result.css.includes("  --atrium-brand: #0ea5e9;"));
  assert.ok(result.css.includes("  --atrium-bg-window: #081018;"));
  assert.ok(result.css.includes("  --atrium-bg-panel: #161a21;"));
  assert.ok(result.css.includes("  color-scheme: dark;"));
  assert.equal(countVariableDeclarations(result.css), ALL_TOKEN_KEYS.length);
});

test("compileThemeJson returns typed validation errors for invalid custom themes", () => {
  const bad = customThemeJson() as {
    tokens: { surfaces: Record<string, string> };
    [key: string]: unknown;
  };
  bad.tokens.surfaces["bg-window"] = "not-a-color";
  bad.tokens.surfaces["bg-typo"] = "#000000";
  bad.extra = true;
  const result = compileThemeJson(bad);
  assert.equal(result.ok, false);
  if (result.ok) return;
  const codes = result.errors.map((error) => error.code);
  assert.ok(codes.includes("INVALID_COLOR"));
  assert.ok(codes.includes("UNKNOWN_TOKEN"));
  assert.ok(codes.includes("UNKNOWN_FIELD"));
  assert.ok(!("css" in result));

  const unknownBase = compileThemeJson({
    schemaVersion: 1,
    id: "custom-bad-base",
    name: "Bad Base",
    extends: "nope",
    tokens: {},
  });
  assert.equal(unknownBase.ok, false);
  if (!unknownBase.ok) {
    assert.ok(unknownBase.errors.some((error) => error.code === "UNKNOWN_BASE_THEME"));
  }
});

test("compileThemeJson supports custom selectors and custom base theme maps", () => {
  const baseResult = validateTheme({
    schemaVersion: 1,
    id: "custom-base",
    name: "Base",
    extends: "atrium-dark",
    tokens: { surfaces: { "bg-panel": "#101010" } },
  });
  assert.equal(baseResult.ok, true);
  if (!baseResult.ok) return;
  const child = {
    schemaVersion: 1,
    id: "custom-child",
    name: "Child",
    extends: "custom-base",
    tokens: { text: { "text-link": "#38bdf8" } },
  };
  const result = compileThemeJson(child, {
    baseThemes: { "custom-base": baseResult.theme },
    selector: '.extension-root[data-atrium-theme="custom-child"]',
    includeHeaderComment: false,
  });
  assert.equal(result.ok, true, JSON.stringify(result.ok ? "" : result.errors));
  if (!result.ok) return;
  assert.ok(result.css.startsWith('.extension-root[data-atrium-theme="custom-child"] {'));
  assert.ok(result.css.includes("  --atrium-bg-panel: #101010;"));
  assert.ok(result.css.includes("  --atrium-text-link: #38bdf8;"));
  assert.ok(result.css.includes("  --atrium-radius-md: 6px;"));
});

test("custom theme JSON can be exported from the editor and re-imported unchanged", () => {
  const result = validateTheme(customThemeJson());
  assert.equal(result.ok, true);
  if (!result.ok) return;
  const exported = JSON.stringify(result.theme);
  const imported = validateTheme(JSON.parse(exported));
  assert.equal(imported.ok, true);
  if (!imported.ok) return;
  assert.deepEqual(imported.theme, result.theme);
  const css = compileTheme(imported.theme);
  assert.ok(css.includes("  --atrium-brand: #0ea5e9;"));
});
