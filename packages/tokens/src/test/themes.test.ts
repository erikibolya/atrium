import { test } from "node:test";
import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  BUILT_IN_THEME_IDS,
  BUILT_IN_THEME_MAP,
  BUILT_IN_THEMES,
  DEFAULT_THEME_ID,
  THEMES,
  THEME_SCHEMA_VERSION,
  TOKEN_SCHEMA,
  atriumBrandTheme,
  atriumDarkTheme,
  atriumHighContrastTheme,
  atriumLightTheme,
  getBuiltInTheme,
  getThemeOrDefault,
  isBuiltInThemeId,
  themeToJson,
  validateTheme,
  type TokenGroupName,
} from "../index.js";

const packageRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

test("built-in themes have stable ids, names, order and default", () => {
  assert.equal(DEFAULT_THEME_ID, "atrium-dark");
  assert.deepEqual(BUILT_IN_THEME_IDS, [
    "atrium-dark",
    "atrium-light",
    "atrium-brand",
    "atrium-high-contrast",
  ]);
  assert.deepEqual(
    BUILT_IN_THEMES.map((theme) => theme.id),
    [...BUILT_IN_THEME_IDS],
  );
  assert.deepEqual(
    BUILT_IN_THEMES.map((theme) => theme.name),
    ["Atrium Dark", "Atrium Light", "Atrium Brand", "High Contrast"],
  );
  assert.deepEqual(
    BUILT_IN_THEMES.map((theme) => theme.appearance),
    ["dark", "light", "dark", "high-contrast"],
  );
  assert.equal(THEMES, BUILT_IN_THEMES);
  assert.equal(atriumDarkTheme.id, "atrium-dark");
  assert.equal(atriumLightTheme.id, "atrium-light");
  assert.equal(atriumBrandTheme.id, "atrium-brand");
  assert.equal(atriumHighContrastTheme.id, "atrium-high-contrast");
  for (const theme of BUILT_IN_THEMES) {
    assert.equal(theme.schemaVersion, THEME_SCHEMA_VERSION);
    assert.ok(theme.description && theme.description.length > 0);
    assert.equal(theme.extends, undefined);
    assert.equal(getBuiltInTheme(theme.id), theme);
    assert.equal(BUILT_IN_THEME_MAP[theme.id as keyof typeof BUILT_IN_THEME_MAP], theme);
    assert.equal(isBuiltInThemeId(theme.id), true);
  }
  assert.equal(getBuiltInTheme("missing"), undefined);
  assert.equal(isBuiltInThemeId("missing"), false);
  assert.equal(getThemeOrDefault(undefined), atriumDarkTheme);
  assert.equal(getThemeOrDefault(null), atriumDarkTheme);
  assert.equal(getThemeOrDefault("not-a-theme"), atriumDarkTheme);
  assert.equal(getThemeOrDefault("atrium-brand"), atriumBrandTheme);
});

test("every built-in theme defines exactly every semantic token required by the schema", () => {
  for (const theme of BUILT_IN_THEMES) {
    const validation = validateTheme(JSON.parse(JSON.stringify(theme)));
    assert.equal(validation.ok, true, `theme ${theme.id} failed validation`);

    assert.deepEqual(
      Object.keys(theme.tokens).sort(),
      Object.keys(TOKEN_SCHEMA).sort(),
      `${theme.id} token groups`,
    );
    for (const group of Object.keys(TOKEN_SCHEMA) as TokenGroupName[]) {
      const groupSchema = TOKEN_SCHEMA[group] as Record<string, string>;
      const groupTokens = theme.tokens[group] as unknown as Record<string, unknown>;
      assert.deepEqual(
        Object.keys(groupTokens).sort(),
        Object.keys(groupSchema).sort(),
        `${theme.id} tokens in group ${group}`,
      );
      for (const [key, kind] of Object.entries(groupSchema)) {
        const value = groupTokens[key];
        if (kind === "integer") {
          assert.equal(typeof value, "number", `${theme.id} ${key} should be a number`);
          assert.ok(Number.isInteger(value), `${theme.id} ${key} should be an integer`);
        } else {
          assert.equal(typeof value, "string", `${theme.id} ${key} should be a string`);
          assert.ok((value as string).trim().length > 0, `${theme.id} ${key} should be non-empty`);
        }
      }
    }
  }
});

test("Atrium Brand uses the corporate Atrium Teal seed #14B8A6 and deep #0F766E", () => {
  const values = Object.values(atriumBrandTheme.tokens)
    .flatMap((group) => Object.values(group as Record<string, string | number>))
    .filter((value): value is string => typeof value === "string")
    .map((value) => value.toLowerCase());
  assert.ok(values.includes("#14b8a6"), "expected seed #14B8A6 in Atrium Brand tokens");
  assert.ok(values.includes("#0f766e"), "expected deep #0F766E in Atrium Brand tokens");
  assert.equal(atriumBrandTheme.tokens.brand.brand.toLowerCase(), "#14b8a6");
  assert.equal(atriumBrandTheme.tokens.surfaces["bg-selected"].toLowerCase(), "#0f766e");
});

test("High Contrast uses pure black/white surfaces and accessible focus ring", () => {
  const tokens = atriumHighContrastTheme.tokens;
  assert.equal(tokens.surfaces["bg-window"], "#000000");
  assert.equal(tokens.surfaces["bg-panel"], "#000000");
  assert.equal(tokens.text["text-primary"], "#ffffff");
  assert.equal(tokens.borders["border-strong"], "#ffffff");
  assert.equal(tokens.borders["focus-ring"], "#ffe600");
  assert.equal(tokens.shadow["shadow-panel"], "none");
});

test("theme JSON data is exported and matches emitted dist JSON files", () => {
  const manifestPath = path.join(packageRoot, "dist", "themes", "manifest.json");
  const manifest = JSON.parse(readFileSync(manifestPath, "utf8")) as {
    schemaVersion: number;
    defaultThemeId: string;
    themes: Array<{ id: string; name: string; appearance: string; file: string }>;
  };
  assert.equal(manifest.schemaVersion, 1);
  assert.equal(manifest.defaultThemeId, DEFAULT_THEME_ID);
  assert.deepEqual(
    manifest.themes.map((entry) => entry.id),
    [...BUILT_IN_THEME_IDS],
  );

  for (const entry of manifest.themes) {
    assert.equal(entry.file, `${entry.id}.json`);
    const theme = getBuiltInTheme(entry.id);
    assert.ok(theme);
    const jsonPath = path.join(packageRoot, "dist", "themes", entry.file);
    const raw = readFileSync(jsonPath, "utf8");
    const parsed = JSON.parse(raw) as unknown;
    const validation = validateTheme(parsed);
    assert.equal(validation.ok, true, `emitted JSON for ${entry.id} should validate`);
    if (validation.ok && theme) {
      assert.deepEqual(validation.theme, theme);
      assert.deepEqual(parsed, theme);
    }
    assert.equal(raw.trimEnd(), themeToJson(theme!), `JSON file ${entry.file} should match themeToJson`);
    assert.equal(entry.name, theme!.name);
    assert.equal(entry.appearance, theme!.appearance);
  }

  const css = readFileSync(path.join(packageRoot, "dist", "atrium-themes.css"), "utf8");
  for (const id of BUILT_IN_THEME_IDS) {
    assert.ok(
      css.includes(`:root[data-atrium-theme="${id}"] {`),
      `combined CSS should include selector for ${id}`,
    );
  }
  assert.ok(css.includes(":root {"), "combined CSS should include default :root block");
});
