// Emits consumer-facing assets from the compiled package:
//   dist/atrium-themes.css        combined CSS variables for all built-ins
//   dist/themes/<id>.json         canonical JSON theme data per built-in
//   dist/themes/manifest.json     theme listing for overlays/extension builds
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const packageRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const distDir = path.join(packageRoot, "dist");
const themesDir = path.join(distDir, "themes");

const tokens = await import(pathToFileURL(path.join(distDir, "index.js")).href);
const { BUILT_IN_THEMES, DEFAULT_THEME_ID, compileThemesCss, themeToJson } = tokens;

mkdirSync(themesDir, { recursive: true });

for (const theme of BUILT_IN_THEMES) {
  writeFileSync(path.join(themesDir, `${theme.id}.json`), `${themeToJson(theme)}\n`, "utf8");
}

const manifest = {
  schemaVersion: 1,
  defaultThemeId: DEFAULT_THEME_ID,
  themes: BUILT_IN_THEMES.map((theme) => ({
    id: theme.id,
    name: theme.name,
    appearance: theme.appearance,
    description: theme.description ?? "",
    file: `${theme.id}.json`,
  })),
};
writeFileSync(path.join(themesDir, "manifest.json"), `${JSON.stringify(manifest, null, 2)}\n`, "utf8");

const css = compileThemesCss(BUILT_IN_THEMES, { defaultThemeId: DEFAULT_THEME_ID });
writeFileSync(path.join(distDir, "atrium-themes.css"), css, "utf8");

console.log(
  `emitted dist/atrium-themes.css (${BUILT_IN_THEMES.length} themes) and dist/themes/*.json`,
);
