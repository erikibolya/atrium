# Atrium Desktop

Tauri v2 desktop shell for Atrium (Hub, Atrium Design, Atrium Capture, Atrium Brief) built with
Vite 8 + React 19 + TypeScript 7 + Tailwind CSS 4 and the shared `@atrium/ui` / `@atrium/tokens`
packages (`docs/ADR.md` ADR-008/011/012, `docs/spikes/P0-07-feasibility.md`).

The P6-01/P0-07 foundation currently provides:

- A polished compact Adobe-like shell mock screen: custom title bar with brand mark, project
  switcher, Ctrl/Cmd+K command trigger, notifications, theme menu and window controls; left
  activity rail (Hub, Design, Capture, Brief, Ops); central Hub board preview with Board / Runs /
  Evidence tabs, task filtering, selectable task cards and counts that equal rendered cards;
  collapsible right inspector (active run, acceptance criteria, details, visual evidence);
  bottom status bar; command palette (`Ctrl/Cmd+K`); destructive confirm dialog for stopping a
  run; toasts.
- Theme switching across **Atrium Dark**, **Atrium Light**, **Atrium Brand** (Atrium Teal accent)
  and **High Contrast**, plus System-follow; theme tokens are applied to
  `document.documentElement` via `@atrium/ui` `ThemeProvider` and the visible **Atrium Teal**
  accent chip / brand mark use `bg-brand`.
- Window-label routing via `?window=studio|capture|brief` (or `#label`) in `src/app/window.ts`;
  unknown labels fall back to `hub`. `design` is accepted as an alias for the `studio` window
  label (`Atrium Design` user-facing name).
- Tauri v2 foundation in `src-tauri/` (separate Cargo workspace): `tauri.conf.json` with the frozen
  app identifier `dev.erikibolya.atrium` (D-08; note the task brief typed `dev.erikbolya.atrium` —
  the spike decision with the `i` is authoritative), non-null CSP, `withGlobalTauri: false`, hub
  window config, NSIS currentUser bundle skeleton, placeholder icons, least-privilege capability
  files for `hub` / `studio` / `capture` / `brief`, and a tray placeholder (`Open Hub`, `Capture`,
  `Check for updates`, `Quit Atrium`; left-click toggles Hub; Hub close hides to tray).

## Commands (project-local Node 24.24.0)

There is no root npm workspace yet (P0/P6 integration follow-up), so install/build locally in this
order:

```bash
export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH"

# 1. Shared UI library must be built first (exports point at packages/ui/dist)
npm install --prefix packages/ui
npm run build --prefix packages/ui

# 2. Desktop app
npm install --prefix apps/desktop
npm run typecheck --prefix apps/desktop
npm test --prefix apps/desktop
npm run build --prefix apps/desktop        # tsc --noEmit && vite build -> apps/desktop/dist
npm run lint:colors --prefix apps/desktop  # no-raw-color lint for src + tests
npm run dev --prefix apps/desktop          # Vite dev server at http://127.0.0.1:1420 (strict)
npm run preview --prefix apps/desktop      # serve the production build locally
```

Tauri CLI scripts (pinned `@tauri-apps/cli` 2.13.1 devDependency):

```bash
npm run tauri --prefix apps/desktop -- info
npm run tauri:dev --prefix apps/desktop
npm run tauri:build:debug --prefix apps/desktop
```

## Source layout

```text
apps/desktop/
  index.html
  vite.config.ts               # port 1420 strict, host 127.0.0.1, envPrefix, React dedupe
  vitest.config.ts             # jsdom + RTL setup
  src/
    main.tsx                   # error boundary + createRoot
    styles.css                 # Tailwind 4, tw-animate-css, @atrium/tokens themes, @atrium/ui theme
    app/
      App.tsx                  # ThemeProvider/ToastProvider/TooltipProvider + shell state, palette
      window.ts                # window label parsing + WINDOW_META (hub|studio|capture|brief)
      modules.ts               # rail modules + placeholder metadata (Design = window studio)
      hub-board.tsx            # tabs, filter, columns/cards, runs table, evidence grid
      inspector-panel.tsx      # selected task inspector (run, criteria, details, evidence)
      module-placeholder.tsx   # scaffold placeholders for Design/Capture/Brief/Ops
      mock-data.ts             # deterministic mock board/run/evidence data
  tests/
    setup.ts                   # jsdom polyfills (ResizeObserver, pointer capture, matchMedia)
    shell.test.tsx             # rendered text/classes, counts, theme switching, keyboard, dialogs
    window.test.ts             # window-label routing helpers
    tauri-config.test.ts       # tauri.conf.json / capabilities / Cargo.toml invariants
  src-tauri/
    Cargo.toml                 # separate [workspace] package atrium-desktop, pinned Tauri 2.13.1
    build.rs
    tauri.conf.json            # identifier dev.erikibolya.atrium, CSP, hub window, NSIS skeleton
    capabilities/{hub,studio,capture,brief}.json
    icons/                     # generated placeholder PNG/ICO marks (replace with brand kit P8-05)
    src/{main.rs,lib.rs,tray.rs}
```

## Tauri status and follow-ups

- **Not yet executed:** `cargo check` / `cargo tauri build --debug` were **not** run in this pass
  because the project-local Rust toolchain is absent from `.tools/win-x64/` (only portable Node
  24.24.0 is installed there; per `docs/TOOLCHAIN.md` host Rust under `%USERPROFILE%\.cargo` is
  not used). CI's Windows Tauri job / the P6-01 integration step must run the first debug build
  and commit `src-tauri/Cargo.lock` (not generated yet because Cargo was not run).
- Root `Cargo.toml` is owned by the orchestrator and was not edited. `src-tauri/Cargo.toml` starts
  with its own `[workspace]`, so it is a separate Cargo workspace; verify the root workspace stays
  free of `apps/desktop/src-tauri` (optionally add `exclude = ["apps/desktop/src-tauri"]` to root
  `Cargo.toml` to make the split explicit) and add a path dependency on `atrium-contracts` when
  the shell consumes shared DTOs/events.
- P6-01 integration still to build on this base: lazy multi-window lifecycle (`studio`, `capture`,
  `brief` reuse/focus, per-window capabilities), single-instance forwarding, theme-to-native-window
  background/titlebar from `packages/tokens` before show (currently `visible: true` with a post-setup
  show call), explicit `EXITING` flag for hide-to-tray/Quit/updater relaunch, keyring/PAT auth and
  server profiles/deep links, strict CSP/auth transport decision (Rust authenticated HTTP/SSE proxy
  vs direct WebView fetch), notification/store/dialog/updater plugins registered only when used,
  and tray icon state/badge (P6-02).
- Updater channels/signing plan (P6-07): no updater endpoint or pubkey is baked into
  `tauri.conf.json` yet; generate the real minisign keypair with owner approval in P6-07, keep the
  private key in CI secrets and expose dev/stable manifests separately. The tray "Check for
  updates" item currently focuses Hub as a placeholder.
- Root npm workspace integration: add `packages/ui` and `apps/desktop` to the root
  `package.json` workspaces / `package-lock.json`; build order is
  `@atrium/tokens` -> `@atrium/ui` -> `@atrium/desktop` (current local `file:` dependencies have
  per-package lockfiles). Vite/Vitest dedupe React because `@atrium/ui` is symlinked and keeps its
  own dev React for package tests.
- Placeholder icons in `src-tauri/icons/` are generated simple PNG/ICO marks; replace with the
  P8-05 brand asset kit.
- i18n EN/CS catalogs, auth profiles/login/PAT UI and real server data are P6-01/P6-03 scope; the
  current screen uses deterministic mock data only so it invents no server state.
