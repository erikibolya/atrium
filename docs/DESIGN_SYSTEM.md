# Atrium Design System

One visual language across every Atrium surface: the desktop shell (Hub), **Atrium Design**,
**Atrium Capture** (desktop window and extension side panel/overlay), **Atrium Brief** and
**Atrium Ops**. Inspiration for layout/density: Adobe desktop applications (compact, panel-based,
professional, keyboard-friendly), not a copy of their branding or assets.

## 1. Principles

- **Compact and precise.** Dense but readable pro-tool layout: 4/8 px spacing grid, 12–13 px base
  UI text, 28–32 px toolbar/row height, clear panel boundaries, minimal decorative chrome.
- **One shell, many modules.** Every app/window uses the same top bar/activity rail/panel/status
  bar/inspector primitives, focus rings, iconography (Lucide) and keyboard conventions.
- **Consistent hierarchy.** Window → panel → section → row → control; one primary action per
  surface; destructive actions always require explicit confirmation and show typed consequences.
- **Themeable by tokens, never hardcoded colors.** Components consume semantic tokens only;
  raw colors are allowed only in token/theme definition files (enforced by lint/test).
- **Accessible by default.** WCAG AA contrast for text/controls in every built-in theme, visible
  keyboard focus, reduced-motion support, full keyboard navigation, focus-visible rings.
- **Localization-ready.** All strings from catalogs (EN/CS from day one); layouts tolerate longer
  Czech labels; dates/numbers via locale formatting.

## 2. Theming model (VS Code-like, with Atrium brand)

Canonical themes are JSON documents validated by one schema and compiled to CSS custom properties
(`--atrium-*`) plus typed TS/Rust helpers. The same theme id/JSON drives desktop windows, Ops, and
the extension UI; Tauri native window background/titlebar theme is set from the same tokens to
avoid flashes.

### Built-in themes
1. **Atrium Dark** — default; graphite/slate surfaces, compact companion to Adobe-style dark tools.
2. **Atrium Light** — bright neutral surfaces with the same hierarchy and contrast.
3. **Atrium Brand** — dark chrome with the corporate Atrium accent and branded selection/focus/
   active states; used in marketing/first-run and available as a normal theme.
4. **High Contrast** (accessibility) — verified AA/AAA-plus theme for low-vision users.

Corporate accent: **Atrium Teal** (initial brand seed, e.g. `#14B8A6` / deep `#0F766E`; final
brand hex/logo approved in the branding task) with a warm supplementary highlight for warnings/
drafts where needed. Status colors are separate semantic tokens (success/warning/danger/info) and
must not be confused with brand accent.

### Theme selection and custom themes
- User preferences: theme (Dark / Light / Brand / High Contrast / System-follow / Custom),
  optional accent override, density (Compact default / Comfortable).
- **Custom theme editor**: create/copy a theme, edit semantic token groups (surfaces, text,
  borders, brand/accent, statuses, selection, syntax/evidence colors, annotation palette), live
  preview, contrast warnings, JSON import/export, reset.
- Custom themes stored per account on the server (sync across desktop/Ops/extension) and cached
  locally for immediate startup/offline; extension stores its selected theme/draft tokens in
  `chrome.storage` and syncs when connected.
- Validation: unknown token keys rejected (forward-compatible `extends` base), contrast checks
  warn with exact ratio, safe parsing of color formats, theme schema versioned.

### Token layers
1. **Primitive palette** (only in theme files): neutral scale, brand scale, status scales,
   annotation colors, syntax colors.
2. **Semantic tokens** (components use only these):
   - Surfaces: `bg-window`, `bg-panel`, `bg-panel-raised`, `bg-input`, `bg-toolbar`, `bg-canvas`,
     `bg-overlay`, `bg-hover`, `bg-active`, `bg-selected`, `bg-scrim`
   - Borders/dividers: `border-subtle`, `border-default`, `border-strong`, `focus-ring`
   - Text: `text-primary`, `text-secondary`, `text-muted`, `text-disabled`, `text-inverse`,
     `text-link`
   - Brand/actions: `brand`, `brand-hover`, `brand-active`, `on-brand`
   - Status: `success`, `warning`, `danger`, `info` + soft backgrounds/borders
   - Evidence/editor: `diff-add/remove`, `log-debug/info/warn/error`, `syntax-*`, `node-*`
     (Brief graphs), `annotation-*` (Capture user colors, also usable on images)
   - Geometry/type: `radius-sm/md/lg`, `shadow-panel/modal`, `font-sans`, `font-mono`,
     `text-xs/sm/base/lg`, `space-*`, `z-*`, `motion-*`
3. **Component tokens** only if a component needs a semantic alias; prefer semantic tokens.

## 3. Shared packages

- `packages/tokens` (TS) — canonical theme schema/types, built-in theme JSON, CSS-variable
  compiler, contrast validator, theme provider hooks. Generated CSS is consumed by React apps and
  by the extension vanilla CSS.
- `packages/ui` (React + Tailwind 4 + shadcn/ui/Radix) — shared primitives and Atrium composites:
  `AppShell`, `TitleBar`/activity rail, `Panel`, `PanelHeader`, `Toolbar`, `SplitPane/Resizable`,
  `Tabs`, `Inspector`, `StatusBar`, `DataTable`, `CommandPalette` (cmdk), `Dialog/Confirm`,
  `Menu/ContextMenu`, `Toast`, `Tooltip`, `Form` controls, `ThemeProvider`, `ThemeEditor`.
- `packages/annotations` (framework-free TS) — capture/annotation geometry, shapes, normalized
  coordinates, video/timecode helpers and schema shared by extension and desktop Capture window.
- Extension UI is **vanilla TS/HTML/CSS** but consumes the same token CSS variables and
  `packages/annotations`; no React runtime injected into pages.
- `apps/desktop` consumes `packages/ui/tokens` in all Tauri windows; `Atrium Ops` web uses the same
  packages so admin and product UI look like one family.

## 4. Layout conventions (Adobe-like productivity shell)

- Top title/menu bar: project/app switcher, global command palette (Ctrl/Cmd+K), notifications,
  account/theme menu, window controls consistent with OS/WebView.
- Left activity rail (modules: Hub, Design, Capture, Brief, Ops) with icons + tooltips.
- Central document/canvas/board region with tabs/round tabs and split panes.
- Right inspector/panels region (collapsible, resizable; remembers per-window layout).
- Bottom status bar: live connection/worker state, active run/selection info, zoom/scale,
  environment/version, subtle alert counts.
- Dialogs/modals use one shared component with title, description, destructive styling and
  keyboard handling; command palette is the fast path for all actions.
- Atrium Design: dark canvas with compact variant strip, viewport switcher, resizer, preview
  iframe, brief/comments/decision panels.
- Atrium Capture desktop/extension: same tokens/toolbars; annotation tools in a narrow compact
  rail; frozen overlay preserves page under a scrim; video timeline inline; offline warning uses
  status tokens.
- Atrium Ops: same shell primitives with denser tables/charts; service/worker/queue/log views.

## 5. Implementation and enforcement

- Tailwind CSS 4 `@theme` mapping semantic CSS variables; shadcn/ui components themed through
  variables, no per-component palette forks.
- Tests: theme schema round-trip, built-in theme contrast checks, CSS variable resolution,
  snapshot tests for shell/panels in dark/light/brand/custom themes, extension token parity,
  keyboard/focus tests. Lint forbids raw color literals outside token/theme files.
- Brand asset kit (logo/mark, app icons, final corporate palette, typography) delivered as a
  P0/P6 branding task; initial implementation uses Atrium Teal tokens so UI work is not blocked.
