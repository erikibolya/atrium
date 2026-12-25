# P0-07 — Extension / Desktop Feasibility Spike

Status: decisions recorded; local build validation pending project-local toolchain (see §9).
Date: 2026-12-15. Owner: P0-07.

## 1. Scope and method

This spike decides the concrete scaffold for:

- `apps/desktop`: minimal Tauri v2 shell hosting a Vite + React + TypeScript + Tailwind CSS 4 +
  shadcn/ui (Radix) + Lucide frontend.
- `apps/extension`: MV3 Chrome/Edge extension skeleton in vanilla TypeScript/HTML/CSS, reusing
  Redline's proven capture/overlay architecture as a reference (not as a dependency).

Method: read `AGENTS.md`, `docs/ADR.md`, `docs/ARCHITECTURE.md`, `docs/PLAN.md`,
`docs/tasks/P0.md`, `docs/DESIGN_SYSTEM.md`; inspect the read-only Redline reference
(`Z:\repos\redline\extension`, `Z:\repos\redline\desktop\app`) and old repo layout; run read-only
environment commands and query npm/crates.io/nodejs.org/GitHub API for current versions and CI
status. Per task ownership, **no application code or build artifacts were written outside these
two docs**, so an actual `tauri build`/unpacked-extension load was not executed in this pass; that
is the explicit follow-up in §9. A toolchain policy companion is in `docs/TOOLCHAIN.md`.

## 2. Verified environment findings

| Item | Observed | Consequence |
|---|---|---|
| Git branch / CI | `dev` at `64419c0`; GitHub Actions run #2 (2026-12-15) **success** for Rust fmt/clippy/test with Postgres 17 service | Rust workspace scaffold is green in CI; only Rust is covered so far |
| Host Node/npm | Node `20.11.1`, npm `10.2.4` | **Blocker for latest frontend tooling**: Vite 8 requires Node `^20.19 \|\| >=22.12`, Vitest 5 requires `^22.12 \|\| ^24 \|\| >=26`, jsdom 31 requires `^22.22.2 \|\| ^24.15 \|\| >=26` |
| WSL Node/npm | Node `20.20.2`, npm `10.8.2` | Satisfies Vite 8, but **not** Vitest 5 / jsdom 31. Standardize project-local Node 24.24.0 (`docs/TOOLCHAIN.md`) |
| Rust host | `rustc/cargo 1.100.1` appeared under `%USERPROFILE%\.cargo\bin` during the check, **not on `PATH`**, not project-local; WSL has no Rust | Use project-local `.tools/` wrapper; CI remains authoritative |
| Windows native build prereqs | VS Community 2026 `18.13`, MSVC `14.52.37025` (`cl.exe`, `link.exe`), Windows SDK `10.0.26100.0`; WebView2 Runtime `159.0.4402.55`; Chrome + Edge `159.0.4402.55` | Tauri v2 Windows prerequisites are installed; Git Bash GNU `link.exe` must not shadow MSVC linker; NSIS/WiX not installed but Tauri downloads them into `%LOCALAPPDATA%\tauri` on first bundle |
| Docker | Docker Desktop CLI `29.10.1`, daemon not running; WSL Docker Engine `29.1.3` running, `postgres:17` image present, no `docker compose` plugin; old `agentatrium-db` runs on host port `5433 -> 5432` | Local `compose.yaml` smoke is blocked on daemon/compose; existing old container must not be touched; port 5432 is free |
| WSL isolation | `automount.enabled=false`, `interop.enabled=false`, `appendWindowsPath=false`; `/mnt/d` empty; `opencode` + `bwrap` + .NET 10.0.405 present; no Playwright/Chromium/xvfb | Repo is not visible from WSL; worker/e2e work needs a native WSL checkout or CI runner |
| Redline reference | MV3 manifest with `activeTab,tabs,storage,sidePanel,scripting,tabCapture,offscreen,debugger`, optional `http/https` host permissions, `minimum_chrome_version: "116"`; overlay iframe from extension origin; `node --test` tests; Puppeteer CDP e2e; Tauri v2 app with tray/single-instance/updater/autostart/dialog/process and NSIS currentUser | Architecture is proven; Atrium should port patterns, trim v1 permissions and use TS + project-local build/test tooling |

## 3. Decisions

| ID | Decision |
|---|---|
| D-01 | **Node 24.24.0 LTS** (project-local/CI) for all npm workspaces; npm workspaces + single committed `package-lock.json`; exact version pins + `npm ci` in CI. |
| D-02 | **Desktop**: Vite 8 + React 19 + TypeScript + Tailwind CSS 4 (`@tailwindcss/vite`) + shadcn/ui generated source in `packages/ui` (Radix UI + Lucide), hosted by Tauri v2. |
| D-03 | **Desktop Rust is a separate Cargo workspace** at `apps/desktop/src-tauri` with path dependencies on Atrium crates (e.g. `atrium-contracts`), so headless/CI `cargo test --workspace` does not require WebKitGTK/GTK. |
| D-04 | **Iframe overlay**: page injection only mounts a fixed full-viewport iframe from the extension origin; canvas, screenshot and token stay in extension-origin documents; messages travel via `chrome.runtime`. |
| D-05 | **Least-privilege MV3 v1 skeleton** permissions: `activeTab`, `tabs`, `storage`, `sidePanel`, `scripting`; optional host permissions only for the Atrium server origin requested at connect. No `tabCapture`, `offscreen` or `debugger` in the skeleton; recording permissions land in P5-04 after explicit UX/privacy review. |
| D-06 | **Extension toolchain**: vanilla TypeScript bundled with esbuild (multi-entry, no framework runtime in pages/overlay), Vitest + jsdom unit tests, manifest validation test, Playwright Chromium persistent-context e2e; package ZIP via Node script (no Python dependency). |
| D-07 | **Shared packages**: `packages/tokens` (CSS variables/themes), `packages/ui` (React shell/primitives), `packages/annotations` (framework-free TS geometry/schema) consumed by desktop, extension and Ops. |
| D-08 | **Provisional desktop identifier** `dev.erikibolya.atrium`, freeze before any public release (changing it later resets installer/updater identity and WebView data location; final verification is P8-05). |

## 4. Proposed repository layout (frontend/desktop/extension)

```text
package.json                      # npm workspaces: apps/*, packages/*
package-lock.json                 # committed
.node-version                     # 24.24.0
tsconfig.base.json
scripts/
  build-extension?                # lives in apps/extension/scripts; root scripts orchestrate

packages/
  tokens/                         # @atrium/tokens: schema, built-in themes, CSS compiler, contrast
  ui/                             # @atrium/ui: shadcn/ui components + shell primitives
    src/components/               # copied/owned shadcn source (Radix + CVA + Lucide)
    src/shell/                    # AppShell, TitleBar, Panel, Toolbar, Inspector, StatusBar...
  annotations/                    # @atrium/annotations: framework-free TS geometry/schema

apps/
  desktop/
    package.json                  # @atrium/desktop
    index.html
    vite.config.ts
    tsconfig.json
    components.json               # shadcn config targeting packages/ui
    src/
      main.tsx
      app/App.tsx                 # window-label routing (hub | studio | capture | brief)
      app/window.ts               # Tauri window label/context helpers
      modules/{hub,studio,capture,brief}/
      lib/{api,query,events,theme,i18n}/
      styles.css                  # Tailwind 4 @import + @theme mapping --atrium-* vars
    src-tauri/
      Cargo.toml                  # [workspace] + tauri app package
      build.rs
      tauri.conf.json
      capabilities/
        hub.json
        capture.json
        studio.json
      icons/
      src/{main.rs,lib.rs,windows.rs,tray.rs,auth.rs,updater.rs}
    tests/                        # Vitest/RTL (or colocated *.test.tsx)

  extension/
    package.json                  # @atrium/extension
    tsconfig.json
    manifest.json                 # source manifest (MV3)
    icons/{16,32,48,128}.png
    src/
      background.ts               # service worker: capture, messaging, API client, storage
      content/overlay-host.ts     # injected: mounts/removes extension-origin iframe
      content/action-trace.ts     # P5-04 recording only (deferred)
      overlay/
        overlay.html
        overlay.ts                # frozen screenshot canvas + tools, framework-free
        overlay.css
      sidepanel/
        sidepanel.html
        sidepanel.ts              # control deck: capture, tools, notes, submit/export
        sidepanel.css
      theme-init.ts               # apply cached token CSS vars before paint
      lib/{api,config,storage,redaction}.ts
    tests/
      annotations.test.ts
      api.test.ts
      config.test.ts
      redaction.test.ts
      manifest.test.ts            # MV3/permissions/file-existence assertions
      drafts.test.ts
    scripts/
      build.mjs                   # esbuild bundle + copy static + stamp version into dist/manifest.json
      package.mjs                 # zip dist/ -> dist/atrium-capture-<version>.zip
      e2e.mjs                     # optional scripted Playwright flow
    playwright.config.ts
```

Guidelines:

- The extension source manifest is static and auditable; `build.mjs` writes a copy to `dist/` with
  `version` stamped from `package.json` so version and file references cannot drift.
- No build step in the browser: loaded unpacked extension is `apps/extension/dist/`; `dist/` is
  gitignored. `source maps` only in dev builds.
- `packages/annotations` is pure TS (no DOM globals required for math/schema); extension bundles it
  through esbuild and desktop imports it via npm workspaces. Extension UI consumes the compiled
  `packages/tokens` CSS variables directly; no React runtime is injected into pages.

## 5. Dependency list and pinning

Versions verified from npm registry / crates.io / nodejs.org on **2026-12-15**. Pin exact versions
when scaffolding (`npm install --save-exact`, exact versions in `package.json`, committed
`package-lock.json`; Rust exact-compatible `2.x` or `=` pins plus committed `Cargo.lock`). Re-check
on scaffold day; do not float ranges in committed manifests.

### 5.1 Desktop frontend (`apps/desktop`, `packages/ui`)

| Package | Verified version | Purpose |
|---|---|---|
| `react`, `react-dom` | `19.3.1` | UI runtime |
| `typescript` | `7.0.2` | Type checking (Node >= 16.20 per registry) |
| `vite` | `8.4.4` | Dev server/build (Node `^20.19 \|\| >=22.12`) |
| `@vitejs/plugin-react` | `6.3.1` | React fast refresh/JSX |
| `tailwindcss`, `@tailwindcss/vite` | `4.3.5` | Styling via CSS-first `@theme` |
| `radix-ui` | `1.8.4` | Accessible primitives used by shadcn/ui (or individual `@radix-ui/react-*` if shadcn generator selects them) |
| `lucide-react` | `1.92.0` | Icons |
| `class-variance-authority` | `0.7.1` | Variant styling |
| `clsx` | `2.1.1` | Class composition |
| `tailwind-merge` | `3.7.3` | Tailwind class merging |
| `tw-animate-css` | `1.5.0` | shadcn/Tailwind 4 animation utilities |
| `@tanstack/react-query` | `5.108.7` | Server state/cache |
| `zustand` | `5.1.0` | Local UI state |
| `react-hook-form` | `7.93.0` | Forms |
| `zod` | `4.6.7` | Schema validation |
| `cmdk` | `1.1.1` | Command palette |
| `recharts` | `3.11.3` | Metrics/charts |
| `@xyflow/react` | `13.1.0` | Brief node graphs (later phase) |
| `@codemirror/state`, `view`, `lang-json`, `merge` | `6.7.6`, `6.44.3`, `6.0.2`, `6.13.0` | Logs/JSON/diff editors (later UI) |
| `@tauri-apps/api` | `2.13.0` | Frontend Tauri API |
| `@tauri-apps/cli` | `2.13.1` | Dev/build/bundle CLI (devDependency) |
| `@tauri-apps/plugin-updater` | `2.14.1` | Updater JS API |
| `@tauri-apps/plugin-notification` | `2.8.1` | Desktop notifications |
| `@tauri-apps/plugin-dialog` | `2.9.0` | Native dialogs |
| `@tauri-apps/plugin-process` | `2.4.0` | Relaunch/exit after update |
| `@tauri-apps/plugin-store` | `2.5.1` | Local settings cache |
| `@tauri-apps/plugin-autostart` | `2.7.0` | Start-at-login option |
| `@tauri-apps/plugin-deep-link` | `2.6.3` | Deep links (later) |
| `shadcn` | `4.24.1` | Codegen CLI only (devDependency; components are owned source in `packages/ui`) |
| Dev/test: `vitest` | `5.1.2` | Unit/component tests (Node `^22.12 \|\| ^24 \|\| >=26`) |
| `@testing-library/react` | `16.3.3` | Component tests |
| `@testing-library/user-event` | `14.6.15` | Interaction tests |
| `@testing-library/jest-dom` | `8.0.0` | DOM matchers |
| `jsdom` | `31.3.0` | DOM environment (Node `^22.22.2 \|\| ^24.15 \|\| >=26`) |
| `@playwright/test` | `1.66.0` | Extension e2e / optional web e2e |

Note: `@tauri-apps/plugin-single-instance` has no npm package in the registry check (empty
version); single-instance is a Rust-only plugin initialized in `main.rs`.

### 5.2 Desktop Rust (`apps/desktop/src-tauri`, crates.io)

| Crate | Verified version | Notes |
|---|---|---|
| `tauri` | `2.13.1` | features `tray-icon`, `image-png` (plus defaults) |
| `tauri-build` | `2.8.1` | build-dependency |
| `tauri-plugin-updater` | `2.14.1` | signed updates; configure pubkey/endpoints |
| `tauri-plugin-notification` | `2.8.1` | desktop notifications |
| `tauri-plugin-dialog` | `2.9.0` | file/folder/message dialogs |
| `tauri-plugin-process` | `2.4.0` | relaunch/exit |
| `tauri-plugin-single-instance` | `2.5.5` | focus existing window |
| `tauri-plugin-deep-link` | `2.6.3` | `atrium://` links later |
| `tauri-plugin-store` | `2.5.1` | settings cache (non-secret) |
| `tauri-plugin-autostart` | `2.7.0` | opt-in start at login |
| `keyring` | `4.2.0` | Windows Credential Manager/DPAPI token storage |
| `atrium-contracts` (path) | workspace | shared DTOs/event types |
| `serde`, `serde_json`, `thiserror`, `tracing` | align with workspace | serialization/errors/logs |

Add plugins only when their feature is implemented (e.g. deep-link at P6 integration); keep
capability permissions aligned with actually registered plugins. Pin to the same minor series as
the JS plugin packages (e.g. updater `2.14.1` both sides).

### 5.3 Extension (`apps/extension`)

| Package | Verified version | Purpose |
|---|---|---|
| `esbuild` | `0.28.2` | Fast TS bundling to static MV3 files (devDependency) |
| `typescript` | `7.0.2` | Type checking (devDependency) |
| `vitest` | `5.1.2` | Unit tests (devDependency) |
| `jsdom` | `31.3.0` | DOM tests for overlay/side-panel logic (devDependency) |
| `@playwright/test` | `1.66.0` | Unpacked-extension Chromium e2e (devDependency) |
| `@atrium/annotations`, `@atrium/tokens` | workspace | shared geometry/schema and theme CSS |

No runtime npm dependencies in the packaged extension; all runtime code is bundled into
`dist/`. Browser requirement: Chromium MV3 (Chrome/Edge), `minimum_chrome_version: "116"` (same
baseline Redline ships; `sidePanel` + `offscreen` era APIs). Firefox/Safari are out of scope.

### 5.4 Pinning approach

- Node: `.node-version` = `24.24.0`; root `"engines": { "node": ">=24.15.0 <25" }` (or strict
  `24.24.0` with `engineStrict` not enforced by npm; CI and docs pin exact `24.24.0`).
- npm workspaces: exact versions, no `^`/`~` in committed manifests; `package-lock.json` committed;
  CI uses `npm ci`; dependency updates are separate reviewed PRs with CI green.
- Rust: `Cargo.lock` committed for root and `apps/desktop/src-tauri`; `rust-toolchain.toml`
  eventually pinned to the validated stable version (see `docs/TOOLCHAIN.md` §4).
- Tauri JS/Rust plugin versions stay in the same 2.x minor; update together.
- Playwright browser binaries are not committed; install into a project-local cache
  (`PLAYWRIGHT_BROWSERS_PATH=.tools/...`) or CI-managed cache, pinned by `@playwright/test`
  version.

## 6. Package scripts

Root `package.json` (proposed):

```json
{
  "private": true,
  "workspaces": ["packages/*", "apps/*"],
  "engines": { "node": ">=24.15.0 <25" },
  "scripts": {
    "typecheck": "npm run typecheck --workspaces --if-present",
    "test": "npm run test --workspaces --if-present",
    "test:tokens": "npm test --prefix packages/tokens",
    "test:extension": "npm run test -w @atrium/extension",
    "typecheck:extension": "npm run typecheck -w @atrium/extension",
    "build:extension": "npm run build -w @atrium/extension",
    "test:extension:e2e": "npm run test:e2e -w @atrium/extension",
    "build:desktop": "npm run build -w @atrium/desktop",
    "test:desktop": "npm run test -w @atrium/desktop",
    "tauri:dev": "npm run tauri:dev -w @atrium/desktop",
    "tauri:build": "npm run tauri:build -w @atrium/desktop"
  }
}
```

`apps/desktop/package.json`:

```json
{
  "name": "@atrium/desktop",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "preview": "vite preview",
    "typecheck": "tsc --noEmit",
    "test": "vitest run",
    "test:watch": "vitest",
    "tauri": "tauri",
    "tauri:dev": "tauri dev",
    "tauri:build": "tauri build",
    "tauri:build:debug": "tauri build --debug"
  }
}
```

`apps/extension/package.json`:

```json
{
  "name": "@atrium/extension",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "node scripts/build.mjs --watch",
    "build": "node scripts/build.mjs",
    "typecheck": "tsc --noEmit",
    "test": "vitest run",
    "test:watch": "vitest",
    "test:e2e": "node scripts/e2e.mjs",
    "package": "node scripts/build.mjs && node scripts/package.mjs"
  }
}
```

Notes:

- `tauri dev` runs `beforeDevCommand` (`npm run dev`) and Vite; `beforeBuildCommand` (`npm run
  build`) produces `dist/` consumed by `frontendDist: "../dist"`.
- Extension `build.mjs` must fail the build if manifest references files missing from `dist/`
  (manifest validation is also a unit test).
- CI commands: `npm ci`, `npm run typecheck`, `npm test`, extension `npm run build` + manifest/e2e
  tests, desktop `npm run build`; Tauri Rust check/build job separately (P0-04).

## 7. Desktop shell (Tauri v2) design

### 7.1 `tauri.conf.json` notes

- `$schema: "https://schema.tauri.app/config/2"`, `productName: "Atrium"`, `version` kept in sync
  with package/manifest, `identifier: "dev.erikibolya.atrium"` (provisional, see D-08).
- `build`:
  - `beforeDevCommand: "npm run dev"`, `beforeBuildCommand: "npm run build"`.
  - `devUrl: "http://127.0.0.1:1420"`, `frontendDist: "../dist"`.
  - Vite: `server.port = 1420`, `strictPort = true`, `host = "127.0.0.1"`, `clearScreen: false`;
    `envPrefix` exposes only needed Tauri env vars (`TAURI_ENV_*`); `build.target` modern
    (`esnext`/WebView2/WebKitGTK current) and sourcemaps only for debug.
- `app.windows`: define the primary `hub` window; create `studio`, `capture`, `brief` lazily from
  Rust (`WebviewWindowBuilder`) with labels, per-window size/min size, `visible: false` until
  first paint/token theme applied, and reuse/focus existing window per label (Redline pattern).
  Window routes can be selected by label/query (`?window=studio`) in `App.tsx`. Remember window
  bounds per label in store/settings (not secrets).
- `app.security`: set a non-null `csp` (no `null` like Redline's scaffold). Baseline for bundled
  assets: `default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline';
  font-src 'self'; script-src 'self'`. Because the Atrium server URL is user-configurable,
  `connect-src` must allow the server (or API calls go through Rust): decide in P6-01 between
  (a) direct WebView fetch with a controlled `connect-src` allowlist (`http://127.0.0.1:*`,
  `https:`) or (b) Rust-side authenticated HTTP/SSE proxy commands so the WebView never holds the
  token and CSP stays tight. Option (b) fits keyring token storage and avoids CORS/CSP looseness;
  evaluate SSE streaming overhead in P6-02 before locking it in. `withGlobalTauri: false`;
  no remote URL navigation inside the main WebView; external links open in the system browser.
- `bundle`: `active: true`, `targets: ["nsis"]` (Windows first; MSI/WiX optional later),
  `createUpdaterArtifacts: true`, icons (`32x32`, `128x128`, `128x128@2x`, `icon.ico`, `icon.png`),
  `windows.nsis.installMode: "currentUser"`, languages `English` (+ Czech once catalogs exist).
  `windows.webviewInstallMode`: `downloadBootstrapper` default; use `embedBootstrapper` or
  `offlineInstaller` for offline/air-gapped packaging; `fixedRuntime` only if version pinning is
  required. No custom NSIS hooks needed (unlike Redline's separate Agent app).
- `plugins.updater`: `endpoints` (stable channel first, e.g. GitHub Releases `latest.json` or
  Atrium-hosted manifest; dev channel separate), `pubkey` (minisign public key); private key only
  in CI secrets (`TAURI_SIGNING_PRIVATE_KEY` etc.), never in repo/`.tools`. Generate keys before
  P6-07; placeholder pubkey is not shippable.

### 7.2 Tauri Rust shell (`src-tauri`)

- `Cargo.toml` starts with `[workspace]` so it is independent of the root Rust workspace (same
  proven layout as Redline `desktop/app`); path-depend on root crates as needed (e.g.
  `../../../crates/atrium-contracts`) without adding desktop to root `cargo test --workspace`.
- `build.rs`: `tauri_build::build()`.
- `main.rs`/`lib.rs`: builder with plugins — single-instance (focus/show Hub), updater, process,
  dialog, notification, store, autostart (opt-in), deep-link later. Tray via `TrayIconBuilder`
  with icon, tooltip, menu (Open Hub, Capture, Check for updates, Quit); left-click toggles/focuses
  Hub; closing windows hides to tray while an `EXITING` flag lets explicit Quit/update relaunch
  bypass `RunEvent::ExitRequested { api.prevent_exit() }` (Redline lesson: without the flag, Quit
  silently does nothing). Autostart default off; user toggle in settings.
- Capabilities (`capabilities/*.json`): least privilege per window label. Start with `core:default`
  plus only the plugin permissions each window uses (e.g. `core:window:allow-show`, notification
  default, updater default, dialog default). Never grant broad filesystem/shell plugin access.
  Custom Rust commands are the narrow OS bridge (capture, keyring, tray state, server proxy).
- Token/auth storage: OS keyring (`keyring` crate / Windows Credential Manager DPAPI) for PAT or
  refresh material; session cookie flow uses WebView cookie jar with CSRF per ADR-003. Never store
  tokens in `localStorage`, logs or `tauri-plugin-store`. Auth design is finalized in P6-01.
- Theme: apply `packages/tokens` window background/titlebar theme before showing windows to avoid
  white flash; listen for theme changes and update native window background from the same tokens.
- Multi-window state: Hub/Studio/Capture/Brief labels; window-specific capability files; single
  app process; no second instance creates duplicate trays/WebViews.

### 7.3 WebView2 / WebKit considerations

- **Windows (WebView2, Chromium/Edge):** primary target; runtime `159.0.4402.55` observed. Evergreen
  runtime auto-updates; installer bootstrapper covers clean machines. WebView2 supports modern
  CSS used by Tailwind 4 (cascade layers, `@property`, `color-mix`/oklch) and extension-like
  DevTools (debug builds). WebView2 user data folder is per identifier; don't lose tokens on
  identifier/bundle changes. Test DPI scaling, IME, clipboard, file dialogs and tray on Windows.
- **Linux (WebKitGTK 4.1):** build needs `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
  `libayatana-appindicator3-dev`, `librsvg2-dev`, `libxdo-dev`, `libssl-dev`, `build-essential`
  in CI/worker image (not host). WebKitGTK 4.1 is not Chromium: verify CSS/Tailwind 4 features,
  focus rings, custom fonts, `<dialog>`/popover, drag/drop, scrollbars and tray indicators on the
  target distro; avoid Chromium-only APIs in desktop UI. Ubuntu 24.04 ships a modern WebKitGTK;
  still run a smoke render on WebKit before relying on Linux desktop as a first-class target.
- **macOS (WKWebView):** later; keep WebKit-safe CSS and no Chromium-only assumptions from day
  one, but no CI target in P0/P6.
- **Extension vs desktop:** extension is Chromium-only (Chrome/Edge MV3) and may use Chromium
  APIs; desktop UI must stay WebView-neutral (WebView2 + WebKitGTK). `packages/ui` tests render in
  jsdom; visual/token parity checked in both engines when desktop packaging runs.

## 8. MV3 extension skeleton

### 8.1 Redline reference findings (Z:\repos\redline\extension, read-only)

- Manifest v3, `minimum_chrome_version: "116"`, side panel as control deck
  (`sidePanel.setPanelBehavior({ openPanelOnActionClick: true })`, no `default_popup`), background
  module service worker, `web_accessible_resources` overlay HTML/JS/CSS/theme-init under
  `<all_urls>`.
- Screenshot flow: side panel asks for page origin when needed, captures visible tab, background
  keeps active capture state, injected `overlay-host.js` creates one fixed iframe
  (`overlay.html#session=...`) from extension origin; overlay receives the screenshot and
  annotations; page CSS/scripts cannot read the token or canvas; side panel and iframe exchange
  messages via `chrome.runtime`.
- Capture/annotations/drafts/offline export are plain ESM JS in `src/lib/` and tested with
  `node --test`; page trace action collector is a separate content script; recording uses
  `tabCapture` + offscreen `MediaRecorder` + `chrome.debugger` metadata; packaging is a Python
  zip script; e2e is Puppeteer-core against an external Chromium CDP endpoint with a temporary
  copy of the manifest that injects `host_permissions` for the test server.
- Lessons to carry: iframe isolation, no React in injected pages, side-panel control deck, drafts
  in `chrome.storage.local`, per-origin server permission, explicit click before recording,
  redaction utilities, store-package manifest validator. Lessons to improve: TypeScript + build
  validation, Node (not Python) packaging, minimal v1 permissions (recording later), Node/Playwright
  e2e instead of Puppeteer external CDP.

### 8.2 Proposed v1 manifest (`apps/extension/manifest.json`)

```json
{
  "manifest_version": 3,
  "name": "Atrium Capture",
  "version": "0.1.0",
  "description": "Capture, annotate and send visual intake or proof to Atrium.",
  "minimum_chrome_version": "116",
  "permissions": ["activeTab", "tabs", "storage", "sidePanel", "scripting"],
  "optional_host_permissions": ["http://*/*", "https://*/*"],
  "background": { "service_worker": "background.js", "type": "module" },
  "action": {
    "default_title": "Atrium Capture",
    "default_icon": { "16": "icons/16.png", "32": "icons/32.png", "48": "icons/48.png", "128": "icons/128.png" }
  },
  "side_panel": { "default_path": "sidepanel.html" },
  "web_accessible_resources": [
    {
      "resources": ["overlay.html", "overlay.js", "overlay.css", "theme-init.js"],
      "matches": ["<all_urls>"]
    }
  ],
  "icons": { "16": "icons/16.png", "32": "icons/32.png", "48": "icons/48.png", "128": "icons/128.png" }
}
```

Permission rationale:

- `activeTab`: screenshot/capture only after the human clicks the action.
- `tabs`: read active tab title/URL for capture context and show side panel state (Redline ships
  this; review in P5-03 whether `activeTab` alone suffices where possible).
- `storage`: server config (URL + scoped PAT in `storage.local`, never `sync`), active capture,
  drafts; theme cache.
- `sidePanel`: control deck.
- `scripting`: inject the small overlay-host script into the captured tab after explicit click.
- `optional_host_permissions` (http/https): requested at connect time only for the configured
  Atrium server origin (`chrome.permissions.request({ origins: ["<origin>/*"] })`); no host
  permission at install. Extension origin must be listed in server CORS/auth policy (P1/P5).
- **Deferred to P5-04:** `tabCapture`, `offscreen`, `debugger` for recording/trace. Do not ship
  `debugger` in the skeleton; gate recording behind explicit Record click, redaction and privacy
  review, and check whether optional permissions are viable before expansion. For screenshot
  fallback when `activeTab` is unavailable, request page-origin permission rather than attaching
  the debugger by default. Store listing/privacy copy must match final permissions.

### 8.3 Overlay and capture architecture

```text
Toolbar action click
  -> side panel opens (no popup)
  -> user clicks "Screenshot current tab"
  -> ensure page origin permission if needed (optional host permission flow)
  -> background captures visible tab -> PNG data URL stored in active capture/draft
  -> side panel injects content/overlay-host.ts via chrome.scripting.executeScript
  -> host mounts fixed full-viewport iframe (extension origin: overlay.html)
       overlay renders frozen screenshot + annotation canvas
  -> side panel (tools/notes/destination/actions) <-> chrome.runtime messages <-> overlay iframe
  -> annotations use @atrium/annotations (normalized x/y/w/h, shapes: rect/ellipse/arrow/pen/pin)
  -> draft persisted in chrome.storage.local; submit sends PNG + annotations JSON + metadata to API
  -> overlay closes, scrollbars/page state restored
```

- Iframe isolation gives CSS/script isolation from arbitrary pages and CSP/web-accessible-resource
  constraints only on the tiny host iframe wrapper; screenshot/queries happen in background.
- Offline/not-connected: keep drafts and local export (PNG + annotations JSON + review markdown +
  prompt, mirroring Redline) as fallback; never block capture on network.
- Server config: one Atrium server profile (URL + scoped PAT created for extension, project
  allowlist/read-only as chosen); token never printed after save; Test connection against
  `/health` and projects endpoint; API client in `src/lib/api.ts` shared/testable; all server
  fetches from background service worker with `Authorization: Bearer`.
- Theme: extension pages and overlay load token CSS variables from `packages/tokens`; `theme-init`
  applies cached theme before first paint; `chrome.storage.local` cache; sync when P0-09 theme sync
  API exists.
- P5-04 recording adds explicit Record click, `tabCapture`+offscreen `MediaRecorder`, trace
  collection (console/network metadata + actions), caps and redaction, and debugger only if
  approved; P5-03 skeleton ships screenshot + annotation + drafts + offline export.

## 9. Test strategy

| Layer | Tooling | What must be covered |
|---|---|---|
| Rust workspace | CI fmt/clippy/test + Postgres 17 | Existing P0 gate; contracts/core later share DTOs with desktop server proxy |
| Tokens (`packages/tokens`) | Vitest (Node 24) | Theme schema round-trip, built-in contrast checks, CSS variable compiler, no-raw-color lint, extension/desktop token parity |
| Shared annotations (`packages/annotations`) | Vitest (jsdom only if needed) | Normalized geometry, hit-testing, bounds, shape schema, timecode helpers; project isolation not relevant |
| Desktop UI | Vitest + RTL + jsdom | Shell/panels render with token classes, keyboard/focus, theme provider, window routing, stores/queries; assert rendered text/classes/state |
| Desktop shell Rust | `cargo test` in `src-tauri` workspace; `cargo tauri build --debug` smoke | Tray/exit flag logic, window label creation helpers, updater config parse, capability/window label consistency; manual Windows clean-profile smoke |
| Extension unit | Vitest + jsdom | API client, config/storage (no token leakage to sync/logs), redaction, drafts, annotation operations, overlay/sidepanel message handlers with mocked `chrome.*` |
| Extension manifest/build | Node test + build script assertions | MV3 fields, minimal permission allowlist, service worker/side panel/web-accessible files exist in `dist/`, version matches `package.json`, no zip/dist committed |
| Extension e2e | Playwright Chromium persistent context + local test page + fake/real Atrium API | Load unpacked `dist/`, capture path/overlay injection, draw rectangle + note, draft survives panel reopen, offline export, submit to API; assert DOM/geometry + received upload payload |
| CI integration | P0-04 workflows | Node 24.24.0, `npm ci`, typecheck/tests/builds; extension e2e with Chromium (+xvfb on Linux if needed); desktop Tauri check/build on Windows runner; Postgres 17 service for Rust DB tests |

No feature should be reported done without user-visible path + persisted state tests per
`docs/TESTING.md`. E2E should not depend on the old Redline server; a local fixture HTTP server or
Atrium test server is used. Manual extension smoke: load `apps/extension/dist` unpacked in Chrome
and Edge on Windows, capture a page, annotate, close/reopen side panel, export offline, submit to a
local Atrium server when P5-02 exists.

## 10. Risks / blockers and mitigations

| Risk / blocker | Severity | Mitigation |
|---|---|---|
| Host/WSL Node 20 too old for Vite 8/Vitest 5/jsdom 31 | High (blocks npm tests/builds locally) | Project-local portable Node 24.24.0 in `.tools/` + wrapper scripts (`docs/TOOLCHAIN.md`); CI uses setup-node 24.24.0; never rely on host Node |
| Host Rust not on `PATH`; WSL has no Rust; host rustup appeared mid-check outside `.tools` | High | Project-local `.tools` RUSTUP_HOME/CARGO_HOME + wrapper; CI authoritative; no profile/PATH writes; install Linux Rust in native WSL checkout for worker work |
| Git Bash GNU `link.exe` conflicts with MSVC linker; `cl/link` not on `PATH` | High for Windows Tauri build | Wrapper prepends MSVC `bin\Hostx64\x64` + SDK bin per process; verify `where.exe link`; use VS Dev environment; test minimal Tauri build early in P6-01 |
| Actual Tauri build not executed in this docs-only spike | Medium | Dedicated follow-up (P0-07 validation / P6-01) runs `npm run tauri:build:debug` on Windows and records output; CI desktop job catches regressions |
| Docker Desktop daemon down; WSL lacks compose plugin; old `agentatrium-db` on 5433 | Medium (blocks local compose smoke) | Owner-approved start Docker Desktop or WSL compose/`docker run`; leave old container untouched; CI Postgres 17 service until then |
| WSL automount disabled; repo not visible in WSL | Medium (blocks local WSL worker/Playwright) | Stage native WSL checkout synced via git (P2-08); don't edit `/etc/wsl.conf` without approval; use Windows/CI for extension e2e meanwhile |
| Playwright Chromium/xvfb absent in WSL; extension e2e headless quirks | Medium | Project-local Playwright browser cache; prefer `channel: "chromium"`/new headless or xvfb in CI; manual Windows Chrome/Edge smoke; keep e2e deterministic with local fixtures |
| NSIS/WiX download + updater signing keys in CI | Medium | Tauri CLI downloads bundler tools on first bundle (network); generate minisign updater keypair in P6-07, store private key only in CI secrets; `createUpdaterArtifacts` + signed release workflow; never commit keys |
| Identifier changes after release break updates/WebView data | Medium | Freeze `dev.erikibolya.atrium` (or final verified id) in P6-01; final domain/trademark verification P8-05 before public release; document migration if changed |
| WebView2 vs WebKitGTK rendering/API divergence; Tailwind 4 modern CSS | Medium | Windows WebView2 primary; WebKit smoke check before Linux desktop; avoid Chromium-only APIs in desktop UI; test tokens/shell in both; CI Windows check preferred |
| Auth/CSP design: token in WebView vs Rust proxy, user-configurable server URL | Medium | Decide in P6-01 between strict CSP + Rust authenticated proxy/keyring vs controlled connect-src; keep tokens in OS keyring only; CORS allowlist on server for desktop origin/extension |
| Extension permission expansion (recording/debugger) hurts store review/trust | Medium | Ship minimal v1 permissions; defer `tabCapture`/`offscreen`/`debugger` to P5-04 with explicit Record click, redaction, privacy copy; verify optional-permission support before committing |
| Tauri plugin JS/Rust version skew | Low | Pin same minor series (e.g. updater 2.14.1) and update both together; capability files checked in tests |
| Linux Tauri build deps not present in CI/WSL | Low/Medium | Add required apt packages in CI desktop job if Linux target enabled; keep root `cargo test --workspace` free of Tauri |
| shadcn/ui component source drift/raw colors | Low/Medium | Components owned in `packages/ui`, themed only via `--atrium-*` tokens; no-raw-color lint (P0-09); pin CLI/Radix versions |

## 11. Recommended follow-up tasks

P0:

- **P0-02 implementation**: add `scripts/toolchain.{sh,ps1}` wrappers + checksum-verified bootstrap
  for project-local Rust/Node 24 per `docs/TOOLCHAIN.md`; ensure `.tools/` stays ignored.
- **P0-04 CI**: align Rust toolchain with `rust-toolchain.toml` pin; add Node 24.24.0 jobs for
  packages/tokens tests, extension typecheck/unit/manifest/e2e, desktop frontend
  typecheck/test/build, and a Windows `cargo check`/Tauri build smoke; document required checks.
- **P0-07 follow-up validation** (after toolchain ready): scaffold minimal desktop + extension
  skeleton, run `npm run tauri:build:debug` (Windows) and load unpacked extension in Chrome/Edge,
  record build evidence and any corrections in this spike/PLAN checkbox.
- **P0-09 tokens**: publish CSS output/build API consumed by both React desktop and vanilla
  extension; keep no-raw-color lint and tests in the Node 24 CI job.

P6:

- **P6-01 Tauri shell**: scaffold `apps/desktop` + separate `src-tauri` workspace with pinned
  deps; implement `tauri.conf.json`, capabilities per window, Hub/Studio/Capture/Brief window
  lifecycle, tray/exit flag, single-instance, autostart option, keyring/DPAPI auth and login/PAT
  flow, deep-link scheme, strict CSP/auth transport decision, theme-to-window background.
- **P6-02 realtime/notifications**: SSE reconnect/Last-Event-ID client, notification permissions
  and quiet behavior, needs-attention badge/tray state.
- **P6-07 packaging/release**: NSIS currentUser build, WebView2 install mode choice, updater
  minisign key generation/secret storage, stable/dev manifests, version/build commit reporting,
  clean Windows profile smoke, optional MSI/WiX and code signing later.

Related (not P6 but unblocked by this spike):

- **P5-03 extension port**: scaffold `apps/extension` vanilla TS/esbuild MV3 skeleton, manifest
  validator, side panel/overlay iframe split, screenshot/annotation/drafts/offline export, origin-
  scoped PAT connect flow, shared `packages/annotations` + `packages/tokens`, Playwright e2e.
- **P5-04 recording/video**: add `tabCapture`/offscreen/debugger permissions behind explicit
  Record click after privacy/redaction review; trace/action collector, caps, contact sheets.
- **P4-04 `playwright-web` adapter**: reuse Node 24/Playwright browser cache policy in worker
  toolchain; keep Chromium provisioning project-local in worker sandbox.
- **P2-08 WSL worker**: native WSL checkout + Linux Rust/Node 24/Playwright toolchains; systemd
  unit; avoid depending on Windows mount/automount changes.

## 12. Acceptance status (P0-07)

- Minimal Vite/React/TS/Tailwind 4/shadcn/ui + Tauri v2 shell decisions recorded: **yes** (§4–§7).
- MV3 skeleton, permissions, overlay architecture, test strategy recorded: **yes** (§8–§9).
- WebView2/WebKit and Windows toolchain findings/risks logged: **yes** (§2, §7.3, §10).
- Actual local Tauri build + unpacked extension smoke: **not run in this docs-only task**; CI Rust
  check is green, Windows prerequisites (MSVC/SDK/WebView2) are present, Node/Rust project-local
  tooling is the remaining blocker; follow-up in §11.
