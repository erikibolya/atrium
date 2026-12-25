# @atrium/ui

Shared Atrium React primitives and desktop shell components. Built with **React 19**,
**TypeScript 7**, **Vite 8** (ES library build), **Tailwind CSS 4** semantic token mappings,
**Radix UI** primitives, **Lucide** icons and **cmdk**. Components consume only semantic
`--atrium-*` tokens from `@atrium/tokens` — no raw color literals.

## Package layout

```text
packages/ui/
  src/
    index.ts                 # public barrel
    theme.css                # Tailwind 4 @theme bridge for --atrium-* tokens
    lib/
      cn.ts                  # clsx + tailwind-merge helper
      theme.tsx              # ThemeProvider, useTheme, resolve/apply helpers, options
    components/
      button.tsx             # Button (CVA variants, asChild)
      icon-button.tsx        # IconButton (required accessible label)
      input.tsx              # Input, Textarea, Select (native accessible select)
      badge.tsx              # Badge status/brand variants
      dialog.tsx             # Dialog* + ConfirmDialog (typed consequences)
      dropdown-menu.tsx      # DropdownMenu*/Menu* wrappers (Radio, Checkbox, Sub)
      tabs.tsx               # Tabs, TabsList, TabsTrigger, TabsContent
      tooltip.tsx            # TooltipProvider, Tooltip, TooltipTrigger, TooltipContent
      toast.tsx              # ToastProvider, useToast, toast viewport
      command-palette.tsx    # CommandPalette + cmdk composable parts
      theme-picker.tsx       # ThemePicker (System-follow, built-ins, custom)
    shell/
      app-shell.tsx          # AppShell, TitleBar, ActivityRail, Inspector
      panel.tsx              # Panel, PanelHeader, PanelBody, PanelFooter
      toolbar.tsx            # Toolbar, ToolbarGroup, ToolbarSeparator, ToolbarSpacer
      status-bar.tsx         # StatusBar, StatusBarItem
      split-pane.tsx         # SplitPane (pointer drag + keyboard resizing)
  tests/                     # Vitest + RTL + jsdom tests (text/classes/geometry/themes)
```

## Commands (project-local Node 24.24.0)

```bash
export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH"
npm install --prefix packages/ui
npm run typecheck --prefix packages/ui
npm test --prefix packages/ui
npm run build --prefix packages/ui       # Vite ESM build + tsc declarations -> dist/
npm run lint:colors --prefix packages/ui # no-raw-color lint for src + tests
```

`packages/tokens` must be built (`npm run build --prefix packages/tokens`) before building or
testing `packages/ui`; it is consumed as the local file dependency `@atrium/tokens`.

## Consuming in a Tailwind 4 app

1. Ensure `@atrium/ui` is built (its `exports` point at `dist/index.js` and `dist/index.d.ts`).
2. In the app stylesheet:

```css
@import "tailwindcss";
@import "tw-animate-css";
@import "@atrium/tokens/themes.css";
@import "@atrium/ui/theme.css";
@source "../../path/to/packages/ui/src";
```

3. Wrap the app in `ThemeProvider` (built-in themes default to Atrium Dark and are validated /
resolved with `@atrium/tokens`; custom themes can extend built-ins):

```tsx
import { ThemeProvider, ThemePicker, ToastProvider, AppShell, TitleBar, ActivityRail } from "@atrium/ui";

<ThemeProvider defaultTheme="atrium-dark" customThemes={customThemeInputs}>
  <ToastProvider>
    <AppShell titleBar={<TitleBar title="Atrium" dragRegion />} activityRail={...} statusBar={...}>
      ...
    </AppShell>
  </ToastProvider>
</ThemeProvider>
```

`ThemeProvider` sets `data-atrium-theme="<theme id>"`, `color-scheme` and all `--atrium-*`
custom properties on `document.documentElement` (built-in and custom themes), follows
`prefers-color-scheme` while preference is `"system"`, and ignores invalid custom themes after
reporting them through `onInvalidCustomTheme`.

## Semantic Tailwind class mapping

`src/theme.css` maps tokens to utilities such as `bg-window`, `bg-panel`, `bg-panel-raised`,
`bg-input`, `bg-toolbar`, `bg-canvas`, `bg-overlay`, `bg-hover`, `bg-active`, `bg-selected`,
`bg-scrim`, `border-subtle`, `border-default`, `border-strong`, `ring-focus-ring`,
`text-primary`, `text-secondary`, `text-muted`, `text-disabled`, `text-inverse`, `text-link`,
`bg-brand`, `text-on-brand`, status (`success*`, `warning*`, `danger*`, `info*`), diff/log/syntax/
node/annotation tokens, radius, font and font-size tokens.

## Pinned dependencies

Runtime: `@atrium/tokens` (file:../tokens), `radix-ui` 1.8.4, `lucide-react` 1.92.0,
`class-variance-authority` 0.7.1, `clsx` 2.1.1, `tailwind-merge` 3.7.3, `cmdk` 1.1.1,
`tw-animate-css` 1.5.0. Peer: `react`/`react-dom` >=19 (dev/test pinned 19.3.1).
Dev: `typescript` 7.0.2, `vite` 8.4.4, `@vitejs/plugin-react` 6.3.1, `tailwindcss` 4.3.5,
`@tailwindcss/vite` 4.3.5, `vitest` 5.1.2, `jsdom` 31.3.0, `@testing-library/react` 16.3.3,
`@testing-library/user-event` 14.6.15, `@testing-library/jest-dom` 8.0.0, `@types/node` 24.19.5,
`@types/react` 19.3.4, `@types/react-dom` 19.3.0.

## Notes / follow-ups

- `ThemeEditor`, `DataTable`, visual-proof compare and error/empty state composites are owned by
  later P6/P5 UI tasks (P6-03/P6-04) and should be added as task-owned subdirectories with
  serialised barrel exports.
- `@atrium/ui` externalizes `react`, `react-dom` and `@atrium/tokens`; apps must resolve a single
  React copy (apps/desktop sets Vite `resolve.dedupe`/aliases because the package is linked via
  `file:` and has its own dev `react` for component tests).
- Vite library build currently bundles Radix/cmdk/Lucide into `dist/index.js` (~437 kB
  unminified); code-splitting subpath exports can be added when the barrel grows.
