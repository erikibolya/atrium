# @atrium/tokens

Canonical Atrium design-token package: one versioned theme schema, four built-in themes,
JSON theme data, a `--atrium-*` CSS custom-property compiler and WCAG contrast validation.
It has **zero runtime dependencies** and works in React apps (Atrium Desktop, Atrium Ops)
and the vanilla TypeScript extension alike.

The visual contract lives in `docs/DESIGN_SYSTEM.md`; architecture decisions are in
`docs/ADR.md` (ADR-011, ADR-012).

## Commands

```bash
npm install --prefix packages/tokens   # dev-only toolchain (typescript + @types/node)
npm run typecheck --prefix packages/tokens
npm run build --prefix packages/tokens
npm test --prefix packages/tokens
npm run lint:colors --prefix packages/tokens -- <file-or-dir> [...]
```

`npm test` builds the package, emits consumer assets into `dist/`, and runs the compiled tests
with Node's built-in test runner (Node 20+, no extra test framework). `node_modules/` and `dist/`
are ignored by git.

## Package layout

```
packages/tokens/
  src/
    schema.ts          canonical token groups, keys, value kinds, TS types
    color.ts           safe color parser + WCAG luminance/contrast math
    validate.ts        validateTheme / assertValidTheme (typed errors, extends)
    contrast.ts        core contrast check definitions + reports
    compile.ts         --atrium-* CSS compiler + custom JSON -> CSS helper
    lint.ts            no-raw-color lint helper
    themes/            Atrium Dark, Light, Brand, High Contrast (+ shared geometry)
    test/              node:test suites
  scripts/
    emit-assets.mjs    writes dist/atrium-themes.css and dist/themes/*.json
    run-tests.mjs      cross-platform runner for compiled tests
    lint-no-raw-colors.mjs   CLI wrapper around lint.ts
```

Build outputs (`dist/`):

- `dist/index.js` + `dist/index.d.ts` — ESM API and TypeScript declarations.
- `dist/atrium-themes.css` — combined CSS for all built-in themes.
- `dist/themes/<id>.json` — canonical JSON theme data per built-in theme.
- `dist/themes/manifest.json` — theme listing (`schemaVersion`, `defaultThemeId`, `themes[]`).

## Theme schema (schemaVersion 1)

A theme is plain JSON:

```json
{
  "schemaVersion": 1,
  "id": "atrium-dark",
  "name": "Atrium Dark",
  "appearance": "dark",
  "description": "Optional text, max 500 chars",
  "tokens": {
    "surfaces": { "bg-window": "#0f1115", "...": "..." },
    "borders": { "...": "..." }
  }
}
```

- `schemaVersion` must be `1`.
- `id` is a lowercase slug (`^[a-z0-9][a-z0-9-]{1,62}$`); it is also the CSS selector attribute value.
- `name` is a non-empty string (max 80 chars, no control characters).
- `appearance` is `dark`, `light` or `high-contrast`.
- `description` is optional (max 500 chars).
- `extends` is optional: a base theme id. Custom themes may override only the tokens (and
  optionally `appearance`) they want; everything else is inherited from the base.
- `tokens` contains all token groups. Complete themes must define every semantic token.
  Unknown fields, token groups, token keys or tokens placed in the wrong group are rejected.

Every semantic token key becomes a CSS custom property `--atrium-<key>` (108 tokens total).
The full list is exported as `TOKEN_SCHEMA`, `TOKEN_DEFINITIONS` and `ALL_TOKEN_KEYS`.

| Group | Tokens |
| --- | --- |
| `surfaces` (11, color) | `bg-window`, `bg-panel`, `bg-panel-raised`, `bg-input`, `bg-toolbar`, `bg-canvas`, `bg-overlay`, `bg-hover`, `bg-active`, `bg-selected`, `bg-scrim` |
| `borders` (4, color) | `border-subtle`, `border-default`, `border-strong`, `focus-ring` |
| `text` (6, color) | `text-primary`, `text-secondary`, `text-muted`, `text-disabled`, `text-inverse`, `text-link` |
| `brand` (4, color) | `brand`, `brand-hover`, `brand-active`, `on-brand` |
| `status` (12, color) | `success`, `success-bg`, `success-border`, `warning`, `warning-bg`, `warning-border`, `danger`, `danger-bg`, `danger-border`, `info`, `info-bg`, `info-border` |
| `diff` (4, color) | `diff-add`, `diff-add-bg`, `diff-remove`, `diff-remove-bg` |
| `log` (4, color) | `log-debug`, `log-info`, `log-warn`, `log-error` |
| `syntax` (13, color) | `syntax-keyword`, `syntax-string`, `syntax-number`, `syntax-comment`, `syntax-function`, `syntax-type`, `syntax-variable`, `syntax-operator`, `syntax-punctuation`, `syntax-property`, `syntax-tag`, `syntax-attribute`, `syntax-constant` |
| `nodes` (8, color) | `node-bg`, `node-border`, `node-text`, `node-selected`, `node-running`, `node-success`, `node-warning`, `node-danger` |
| `annotations` (8, color) | `annotation-yellow`, `annotation-orange`, `annotation-red`, `annotation-pink`, `annotation-purple`, `annotation-blue`, `annotation-teal`, `annotation-green` (display order: `ANNOTATION_PALETTE_KEYS`) |
| `radius` (4, length) | `radius-sm`, `radius-md`, `radius-lg`, `radius-full` |
| `shadow` (2, shadow) | `shadow-panel`, `shadow-modal` |
| `typography` (6) | `font-sans`, `font-mono` (font stacks), `text-xs`, `text-sm`, `text-base`, `text-lg` (lengths: 11/12/13/15 px) |
| `spacing` (10, length) | `space-0`, `space-1`, `space-2`, `space-3`, `space-4`, `space-5`, `space-6`, `space-8`, `space-10`, `space-12` (4 px grid) |
| `layers` (7, integer) | `z-base`, `z-dropdown`, `z-sticky`, `z-overlay`, `z-modal`, `z-toast`, `z-tooltip` |
| `motion` (5) | `motion-fast`, `motion-normal`, `motion-slow` (durations), `motion-ease`, `motion-ease-emphasized` (easings) |

### Value formats

- **color**: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()/rgba()` (0–255 channels or
  percentages, comma-separated), `hsl()/hsla()` (comma-separated `h, s%, l%`). Arbitrary CSS
  (`var()`, `url()`, named colors, `color-mix()`, injection attempts) is rejected.
- **length**: `0` or a non-negative number with `px`, `rem`, `em` or `%`.
- **fontFamily / shadow / duration / easing**: validated safe CSS values (no `;`, braces,
  comments, `url()`, `expression()`, `@import`); easings are keywords or `cubic-bezier(...)` with
  x1/x2 in 0..1.
- **integer** (`z-*`): whole number between -100000 and 100000.

### Validation API

```ts
import { validateTheme, assertValidTheme, type ThemeValidationResult } from "@atrium/tokens";

const result: ThemeValidationResult = validateTheme(unknownJson);
if (result.ok) {
  result.theme; // complete, canonically ordered Theme (extends resolved)
} else {
  result.errors; // { code, path, message }[]
}
```

Error codes: `INVALID_ROOT`, `UNKNOWN_FIELD`, `MISSING_FIELD`, `INVALID_FIELD`,
`UNSUPPORTED_SCHEMA_VERSION`, `INVALID_THEME_ID`, `INVALID_APPEARANCE`, `INVALID_EXTENDS`,
`UNKNOWN_BASE_THEME`, `UNKNOWN_TOKEN_GROUP`, `UNKNOWN_TOKEN`, `MISSING_TOKEN`, `INVALID_COLOR`,
`INVALID_LENGTH`, `INVALID_FONT_FAMILY`, `INVALID_SHADOW`, `INVALID_DURATION`, `INVALID_EASING`,
`INVALID_INTEGER`. Paths look like `$.tokens.surfaces.bg-window`. Validation never mutates input
and does not fail on low contrast (use the contrast API for warnings/checks).

Custom theme extending a built-in theme (only overrides need to be listed):

```json
{
  "schemaVersion": 1,
  "id": "custom-ocean",
  "name": "Ocean",
  "extends": "atrium-dark",
  "tokens": {
    "brand": { "brand": "#0ea5e9", "on-brand": "#001018" },
    "surfaces": { "bg-window": "#081018" }
  }
}
```

`validateTheme(input, { baseThemes })` accepts extra bases keyed by id; built-in themes are
always available. `assertValidTheme` is the throwing variant. `themeToJson(theme, pretty?)`
pretty-prints canonical JSON for export.

## Built-in themes

| Id | Name | Appearance | Notes |
| --- | --- | --- | --- |
| `atrium-dark` | Atrium Dark | `dark` | Default; graphite/slate surfaces, Atrium Teal accent `#14B8A6`. |
| `atrium-light` | Atrium Light | `light` | Bright neutral surfaces, deep Atrium Teal accent `#0F766E`. |
| `atrium-brand` | Atrium Brand | `dark` | Dark teal-charcoal chrome; corporate Atrium Teal seed `#14B8A6` and deep `#0F766E` selection state. |
| `atrium-high-contrast` | High Contrast | `high-contrast` | Pure black surfaces, white text, `#FFE600` focus ring; meets AAA text contrast. |

Exports: `BUILT_IN_THEMES` (display order), `BUILT_IN_THEME_IDS`, `BUILT_IN_THEME_MAP`,
`THEMES`, `DEFAULT_THEME_ID` (`atrium-dark`), `getBuiltInTheme(id)`,
`getThemeOrDefault(id)` (falls back to Dark), `isBuiltInThemeId(id)`, individual theme objects
(`atriumDarkTheme`, `atriumLightTheme`, `atriumBrandTheme`, `atriumHighContrastTheme`), and
`themeToJson(theme)`. Every built-in theme defines all 108 tokens; JSON theme data is also emitted
to `dist/themes/<id>.json` with a manifest at `dist/themes/manifest.json`.

## CSS compiler

```ts
import {
  compileTheme,
  compileThemesCss,
  compileThemeJson,
  themeToCssVariables,
  cssVarName,
  themeSelector,
} from "@atrium/tokens";

compileTheme(theme);
// :root[data-atrium-theme="atrium-dark"] {
//   color-scheme: dark;
//   --atrium-bg-window: #0f1115;
//   --atrium-bg-panel: #161a21;
//   ...
// }

compileThemesCss(); // default :root block + all four :root[data-atrium-theme="..."] blocks
compileThemesCss(themes, { defaultThemeId: "atrium-dark", includeDefaultRoot: true });

// Custom theme JSON (validates + resolves extends) -> CSS, typed result:
const compiled = compileThemeJson(unknownCustomJson);
if (compiled.ok) {
  compiled.css;   // :root[data-atrium-theme="custom-ocean"] { ... }
  compiled.theme; // resolved Theme
} else {
  compiled.errors;
}
```

`compileTheme` options: `selector` (default `:root[data-atrium-theme="<id>"]`),
`includeHeaderComment`, `includeColorScheme`, `includeThemeComment`, `indent`.
`compileThemesCss` options: `defaultThemeId`, `includeDefaultRoot`, `includeHeaderComment`,
`selectorForTheme`. The compiler rejects unsafe token values, selectors and theme ids rather than
emitting injected CSS.

### Using themes in React apps (Desktop, Ops)

```ts
import "@atrium/tokens/themes.css"; // built-ins; or emit custom CSS with compileThemeJson

document.documentElement.dataset.atriumTheme = "atrium-brand";
// System-follow: resolve prefers-color-scheme -> "atrium-light" | "atrium-dark" in app code.
```

`color-scheme` is emitted per theme so native controls/scrollbars follow. Theme changes should
also update the Tauri window background/titlebar from the same tokens (`themeToCssVariables`).

### Using themes in the vanilla extension

The extension needs no framework or runtime dependency:

```ts
import { compileTheme, compileThemeJson, themeToCssVariables } from "@atrium/tokens";

// Option A: scoped CSS text injected into the overlay/extension root:
const css = compileTheme(theme, { selector: ".atrium-overlay-root" });

// Option B: set variables directly on an element:
for (const [name, value] of Object.entries(themeToCssVariables(theme))) {
  root.style.setProperty(name, value);
}
```

Custom themes can be validated with `compileThemeJson(json, { selector: ".atrium-overlay-root" })`
or `validateTheme(json)` before caching the draft/selected theme in `chrome.storage`. The generated
`dist/atrium-themes.css` is plain CSS and can also be shipped directly.

## Contrast validation

The WCAG 2.x helpers are exported for editors, tests and server-side checks:

```ts
import {
  parseColor,
  relativeLuminance,
  contrastRatio,
  wcagMinimum,
  checkThemeContrast,
  contrastRatioForTokens,
  formatContrastReport,
  describeContrastFailures,
  formatContrastRatio,
  CORE_CONTRAST_CHECKS,
} from "@atrium/tokens";

parseColor("#0f766e");                    // { ok: true, color: { r: 15, g: 118, b: 110, a: 1 }, format: "hex" }
relativeLuminance("#ffffff");             // 1
contrastRatio("#ffffff", "#000000");      // 21
contrastRatioForTokens(theme, "on-brand", "brand");

const report = checkThemeContrast(theme, { profile: "aa" }); // or "aaa-text"
if (!report.ok) {
  console.warn(formatContrastReport(report)); // exact ratios for each failing pair
  console.warn(describeContrastFailures(report));
}
```

`CORE_CONTRAST_CHECKS` covers 70 pairs: primary/secondary/muted/link text on surfaces, brand
text, `on-brand` on `brand`/`brand-hover`/`brand-active` (4.5:1), status colors on their soft
backgrounds and panel, primary text on soft/diff backgrounds, diff/log/syntax/node-text pairs, and
non-text UI checks (`focus-ring` and `border-strong` at 3:1). The `aa` profile applies WCAG AA
(4.5:1 text, 3:1 UI); `aaa-text` raises all text checks to 7:1 while keeping UI checks at 3:1.
Translucent foregrounds are composited over the background (translucent backgrounds over white).

All four built-in themes pass 70/70 AA checks; High Contrast also passes 70/70 `aaa-text` checks
(verified by tests). Contrast validation is advisory for custom themes: `validateTheme` accepts
any valid color, and `checkThemeContrast` reports exact ratios so the theme editor can warn.

## No-raw-color lint

Components must consume semantic variables (`var(--atrium-*)` or Tailwind mappings of them). Raw
colors belong only in theme/token definition files.

```ts
import { lintNoRawColors, formatRawColorFindings } from "@atrium/tokens";

const findings = lintNoRawColors(sourceText);
// [{ kind: "hex" | "css-function" | "tailwind-palette", value, line, column, index, message }]
```

The CLI scans files/directories (`.ts/.tsx/.js/.jsx/.css/.html/...`), skips `node_modules`,
`dist`, `target`, `.git` and `packages/tokens` (theme definitions), and exits non-zero on
findings (run after `npm run build`, or use the package script which builds first):

```bash
npm run lint:colors --prefix packages/tokens -- apps packages/ui
# or after build:
node packages/tokens/scripts/lint-no-raw-colors.mjs apps packages/ui
```

Flagged: hex literals, `rgb()/rgba()/hsl()/hsla()/hwb()/lab()/lch()/oklab()/oklch()/color()`,
and Tailwind palette utilities such as `bg-red-500`, `text-white`, `border-slate-200`. Semantic
classes (`bg-panel`, `text-primary`, `border-default`) and `var(--atrium-*)` are allowed. A line
may opt out explicitly with the comment directive `atrium-allow-raw-color` (for example a
generated fixture); unused directives should be avoided.

## Tailwind CSS 4 mapping

Apps map semantic variables into Tailwind's `@theme` (for example `@theme inline { --color-bg-panel: var(--atrium-bg-panel); ... }`)
and use shadcn/ui variables backed by `--atrium-*`. Raw palette classes/hex values are forbidden
outside this package; the no-raw-color lint enforces it in CI.

## Design decisions and limits

- **Zero runtime dependencies.** Only `typescript` and `@types/node` are devDependencies, pinned
  in `package-lock.json`; all runtime code is plain ESM JavaScript emitted to `dist/`.
- **Canonical theme data in TS + JSON.** Themes are authored as typed TS objects (compile-time
  checked against `Theme`) and emitted to `dist/themes/*.json` during `npm run build`; tests
  assert parity between TS exports, JSON files and the manifest.
- **`extends` resolves to a complete theme.** `validateTheme` returns a full 108-token theme so
  compilers/renders never deal with holes; `extends` is preserved for editor UX and export.
- **Safe CSS only.** Color/length/shadow/easing validators and the compiler's final safe-value
  check prevent CSS injection through imported custom theme JSON.
- **High Contrast is a dark high-contrast theme** (`color-scheme: dark` with pure black surfaces
  and white/yellow accents) and is verified against the stricter `aaa-text` profile.
- **Annotation palette** is intentionally vivid in Dark/Light/Brand for legibility over
  screenshots; High Contrast uses brighter variants. Annotation colors are fills, not text, and
  are not part of the contrast checks.
- **System-follow** is resolved by the app (selecting the Dark/Light built-in id based on
  `prefers-color-scheme`); it is not a separate stored theme.
- **Deterministic output.** Token order follows the schema; compiled CSS and JSON emission are
  stable, so `npm run build` is reproducible and safe to diff.
