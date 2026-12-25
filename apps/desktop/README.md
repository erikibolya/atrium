# Atrium Desktop

Tauri v2 desktop shell for Atrium (Hub, Atrium Design, Atrium Capture, Atrium Brief) built with
Vite 8 + React 19 + TypeScript 7 + Tailwind CSS 4 and the shared `@atrium/ui` / `@atrium/tokens`
packages (`docs/ADR.md` ADR-008/011/012, `docs/spikes/P0-07-feasibility.md`).

P6-01 (shell/auth/keyring/bridge/multi-window/tray) and P6-02 (SSE realtime/notifications) are
implemented on `dev`. The app has two modes:

- **Preview shell (plain browser/jsdom):** the original offline mock screen used by
  `tests/shell.test.tsx` (renders without auth when no Tauri runtime is present).
- **Runtime shell (Tauri WebView or explicit `runtime` prop in tests):** auth gate, OS keyring
  credential flow, Rust authenticated REST/SSE proxy, localized shell, theme-to-window sync,
  profiles/settings, notification center/tray badge and realtime cache reconciliation.

## Auth transport decision (P6-01)

**Decision: Rust-side authenticated HTTP/SSE proxy commands. The WebView never holds tokens,
session cookies or CSRF secrets.**

- `api_request` validates method + `/api/v1/...` (or `/health/live|ready`) path against the
  configured profile origin (`security::resolve_api_url` rejects traversal, encoded traversal,
  absolute URLs, other hosts, worker/admin routes), loads the credential from the OS keyring,
  attaches `Authorization: Bearer` (PAT) or `Cookie` + `X-CSRF-Token` on unsafe methods (session),
  forwards an optional validated `idempotency_key` as `Idempotency-Key` for Studio retries,
  and returns the upstream status/body/selected headers as typed data. Tokens never appear in
  URLs, logs or error payloads; redirects are disabled; responses are bounded (16 MiB).
- `events_open(request, channel)` / `events_close` open the authenticated SSE request in Rust
  (reqwest streaming, connect timeout, no total timeout, `Last-Event-ID` header, never a token in
  the URL), forward raw UTF-8 chunks immediately over a Tauri `Channel`, and abort on close. Rust
  does not buffer lines; the TypeScript parser handles chunk boundaries, keepalives, multi-line
  data and `retry`.
- **SSE overhead tradeoff:** Tauri Channel IPC adds one serialize/deserialize hop per upstream
  chunk. Chunks are bounded by the server's frames, forwarded without Rust-side buffering/parsing,
  and streams are cancelled on logout/revalidation/profile switch; for Atrium event rates this is
  negligible and buys a tight CSP (`connect-src 'self' ipc: http://ipc.localhost`, no remote
  origins/wildcards/ws), no CORS/Origin weakening on the server, and no token in WebView memory.
  The fetch-based transport (`src/lib/events/transport.ts`) exists only for fake SSE-server tests
  and browser preview; it is never given a production token.
- **Session login** (`auth_login_password`): Rust posts `POST /api/v1/auth/login`, captures
  `atrium_session` + `atrium_csrf` from `Set-Cookie`, stores the credential in the keyring, and
  attaches cookie/CSRF on subsequent proxy calls. **PAT login** (`auth_login_pat`): validates
  `atr_pat_…` format (rejects agent tokens), probes `GET /api/v1/auth/me` with Bearer, stores only
  after success. Login sets the profile active. `auth_logout(revoke)` clears the keyring entry,
  closes streams, clears caches/tray and (optionally) revokes the PAT server-side via
  `DELETE /api/v1/me/tokens/{token_id}` or logs the session out server-side.
- **Keyring storage (DPAPI on Windows):** `keyring` crate 4.2, Windows Credential Manager target
  service `dev.erikibolya.atrium` (frozen identifier D-08), username
  `profile:<profileId>:credential`. Changing the identifier later orphans keyring entries; record
  a migration/upgrade note for P8-05/P6-07 before public release. If the keyring is unavailable,
  login fails closed with `keyring_unavailable` (nothing is written to settings/localStorage/logs).
  Automated tests inject `MemoryCredentialBackend`; the real Windows credential store is not
  exercised by unit tests (manual clean-profile smoke follow-up).
- **Profiles/settings:** non-secret profiles (`id`, `name`, normalized `server_url`), active
  profile, theme preference + resolved native appearance/background, locale (`en`/`cs`), window
  bounds, notification preferences and autostart live in
  `<app config dir>/settings.json` (atomic temp+rename, typed struct rejects secret fields;
  corrupt/unknown fields fall back to defaults). Window-switcher/logout flows isolate credentials
  per profile and close streams.

### CSP / capabilities / navigation

- `src-tauri/tauri.conf.json`: non-null CSP, `withGlobalTauri: false`, `visible: false` for hub
  (themed in Rust before show), hub window config preserved.
- Capabilities `capabilities/{hub,studio,capture,brief}.json` each target one window label with
  only `core:default`; plugins are used from Rust commands only (no JS plugin permissions). Custom
  commands validate all labels, paths, URLs, notification text and theme colours in Rust.
- External links: `external_open` validates `http`/`https` only (rejects `file:`, `javascript:`,
  `data:`, credentials, relative links) then hands off to the system browser via the `open` crate
  (no raw shell strings).
- Deep links: `atrium://open?window=hub|studio|capture|brief[&project_id&task_id&run_id&round_id]`
  or `atrium://<window>`; strict UUID/query/window validation rejects `file:`, `javascript:`,
  unknown hosts/actions, credentials, ports, fragments, duplicates and overlong input. Links never
  auto-authenticate; they only open/focus a window and emit bounded ids to the UI. Startup
  arguments and single-instance forwarding parse links via the same validator. OS protocol
  registration is installer scope (P6-07); no runtime registry writes.
- Single instance (`tauri-plugin-single-instance`): focuses Hub or dispatches a validated deep
  link in the primary instance. Tray: Needs attention (count), Open Hub/Design/Capture/Brief,
  Check for updates, Quit Atrium; left-click toggles Hub; tooltip shows unread/needs-attention
  counts. Closing windows hides to tray unless the explicit exit flag is set (Quit / future update
  relaunch). Bounds are remembered per label and clamped.
- Autostart (`tauri-plugin-autostart`, default off, opt-in in Settings). Updater plugin registered
  without endpoints/pubkey in P6-01 (see handoff below).

## Realtime client + notifications (P6-02)

- `src/lib/events/`: incremental SSE parser (chunk boundaries, CRLF/LF/CR, BOM, comments,
  multi-line data, `id`/`event`/`retry`, bounded buffer), envelope validation matching
  `atrium-contracts::events` (unknown fields/types tolerated), reconnect backoff with equal jitter
  + server `retry` floor, snapshot-first stream client (`fetch snapshot -> as_of_seq -> Last-Event-ID
  -> drop seq <= as_of_seq`, buffer during recovery, `stream.reset`/seq gap/409/410 → snapshot
  refetch, 401/403 → revocation, 404 fallback path once), and `RealtimeQueryBridge` for TanStack
  Query (patches task/run caches by revision, invalidates authoritative board/needs-attention/
  evidence/design/knowledge/metrics queries, ignores duplicate event ids and stale revisions,
  clears project caches on membership removal, clears all on logout/revocation).
- Streams: project `/api/v1/projects/{project_id}/events` (opened when a project is selected);
  account `/api/v1/me/events` with one-time fallback to `/api/v1/events` (current P2-07 server
  serves `/api/v1/events`; P5-07 should add/confirm the account alias). Optional run stream is not
  auto-enabled: P2-07 `/api/v1/runs/{run_id}/events` is the JSON run-event list route today, so
  enabling an SSE run stream needs a server-side route decision (handoff).
- `src/lib/notifications/`: tolerant normalizer + injectable `NotificationsAdapter`
  (`createHttpNotificationsAdapter` calls provisional P5-07 endpoints `/api/v1/notifications`,
  `POST /api/v1/notifications/{id}/read`, `POST /api/v1/notifications/read-all`,
  `GET /api/v1/needs-attention`; 404 returns an empty snapshot for older servers), `NotificationsStore`
  (server snapshot authoritative; live `notification.created/read/read_all/updated` events deduped
  by id; mark read/all persists through adapter and rolls back on error), delivery service with
  opt-in default off, mute/DND/quiet-hours (overnight), permission denied/unavailable/prompt →
  in-app fallback toast, snapshot/replay suppression, dedupe by notification/event id, bounded
  generic OS copy from EN/CS catalogs (never server titles/summaries/secrets), validated deep-link
  navigation on click, and tray badge sync (unread + needs-attention counts, cleared on logout).
- UI: bell + notification center (rendered text/classes/geometry, plain-text server content,
  mark read/all, loading/empty/error+retry), status bar connection state (`idle/connecting/live/
  reconnecting/offline/revoked/error`), unread/needs-attention counts.
  OS notifications go through Rust `notification_show` which normalizes/bounds and rejects
  token-like secret markers before the notification plugin.

## Localization / theme / shell

- `src/lib/i18n/`: EN/CS catalogs (completeness + placeholder parity enforced by tests),
  `I18nProvider`/`useI18n`, locale date/time/number formatting (`en-US` / `cs-CZ`). Runtime shell,
  auth, settings and notifications are fully localized; Hub/Studio/Capture/Brief screens own their
  module catalogs (P6-03..P6-06).
- Theme: `ThemeProvider` consumes `@atrium/tokens` built-ins + System-follow; `src/lib/theme/native.ts`
  maps resolved themes to validated `{appearance, background}` for native windows
  (`window_set_theme`, applied before show and cached in settings for next startup). `main.tsx`
  reads cached settings and applies theme CSS variables before React paints. `window_set_theme`
  persists only appearance/background; the preference id (including custom theme ids owned by
  P6-03) is saved by `settings_update(theme_preference)`.
- Keyboard/reduced motion/focus: Ctrl/Cmd+K command palette, Ctrl/Cmd+1..4 modules/windows,
  visible focus rings via shared UI primitives, shared `prefers-reduced-motion` CSS.

## Hub → Environments / Správa prostředí (AT-S16)

`EnvironmentsPanel` in `src/modules/hub/EnvironmentsPanel.tsx` adds the project-scoped
environment management tab: environment list with URL/kind/status/policy/current commit and last
deployment, add/edit/delete forms (manager+), exact-commit deploy dialog with idempotent
deployment trigger, deployment timeline, provider refresh/cancel, beta candidate picker for done
tasks (explaining the immutable snapshot impact, requiring passing tests/conflict resolution),
production panel showing the latest stable beta snapshot with a manager/owner-only
"Deploy to production" confirmation (reason + explicit checkbox), and rollback to a previous
succeeded deployment. Task detail shows the server task deployment projection, including honest
not-deployed/needs-attention states for checkout-sync failures. Environment/deployment SSE events
invalidate the `["environments", projectId]` and `["task-deployments", taskId]` query caches.
All strings live in the Hub EN/CS catalogs and all styling uses `@atrium/ui` + semantic tokens.

## Settings → AI Models (AT-S11)

`SettingsDialog` includes the **AI Models / AI modely** tab over the AT-S09 instance defaults
(`GET|PUT /api/v1/settings/model-defaults`). `src/lib/models/model-defaults.ts` wraps the shared
authenticated proxy client and mirrors the contract with strict response validation; it also
exposes curated provider/model/variant suggestions, custom-value inputs, syntax validation and
the server permission matrix (global owner/admin with a session or non-read-only `ops:admin` PAT).
Each role row edits provider, model and optional variant with accessible labels. Saving first
opens the shared `ConfirmDialog` explaining that inheriting projects adopt the new defaults while
explicit project role/agent exceptions remain unchanged; only confirmation sends the
`expected_revision` `PUT`. Save failures retain the draft in a localized `role="alert"`;
`revision_conflict` offers **Load latest** to refetch and replace the draft. The Settings dialog is
bounded to the viewport (`max-h-[85vh]`) and scrolls so all role rows and the Save action stay
keyboard-reachable; opening/reopening the tab always reloads authoritative values from the API.
Choosing a custom provider requires an explicit provider id, so a nested model id is never
silently reinterpreted as a different provider.

## Agent model source and unavailability (AT-S12)

The Hub compact roster and **Roles & Agents** project settings show each agent's effective model,
optional variant and inheritance source (`Agent`, `Team`, `Project`, `Global role`, `Worker`) from
the AT-S10 API fields. The roster separately shows the model snapshotted on the current run
(`current run` vs `effective model` for next work). Active model-availability pauses are rendered
in both surfaces as localized EN/CS warnings naming the role and worker (no attempt consumed);
**Refresh roster** and the settings **Refresh** action reload active pauses from
`GET /api/v1/projects/{project_id}/model-availability`. A failed refresh keeps the last confirmed
pauses visible; a successful response after recovery clears resolved warnings. Shared display helpers live in
`src/modules/hub/model-display.tsx`.

## Commands (project-local Node 24.24.0)

There is no root npm workspace yet (P5-03 owns it), so install/build per package in this order:

```bash
export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH"
export PATH="/c/Users/eriki/.cargo/bin:$PATH"

# 1. Shared packages
npm ci --prefix packages/ui && npm run build --prefix packages/ui
npm test --prefix packages/ui

# 2. Desktop frontend
npm ci --prefix apps/desktop
npm run typecheck --prefix apps/desktop
npm test --prefix apps/desktop
npm run build --prefix apps/desktop        # tsc --noEmit && vite build -> apps/desktop/dist
npm run lint:colors --prefix apps/desktop  # scans src + tests (see note below)
npm run dev --prefix apps/desktop          # Vite dev server http://127.0.0.1:1420 (strict)

# 3. Rust shell (separate Cargo workspace with committed Cargo.lock)
cd apps/desktop/src-tauri
cargo test
cargo check
cd ../../..
npm run tauri:build:debug --prefix apps/desktop
```

**P6-01/P6-02 verification evidence (2026-12-16, local Windows Git Bash):**

- `npm run typecheck --prefix packages/ui` ✅; `npm test --prefix packages/ui` ✅ 6 files / 43 tests;
  `npm run build --prefix packages/ui` ✅.
- `npm run typecheck --prefix apps/desktop` ✅; `npm test --prefix apps/desktop` ✅ 20 files / 152
  tests (includes existing shell/window/tauri-config tests and concurrent P6-03 hub tests);
  `npm run build --prefix apps/desktop` ✅ (Vite chunk-size warning only).
- `node packages/tokens/scripts/lint-no-raw-colors.mjs apps/desktop/src ...` ✅ clean for all
  P6-01/P6-02 source and test files. Note: the package-wide `npm run lint:colors` currently reports
  raw hex literals in `tests/p6_03_hub_theme.test.tsx` (P6-03-owned test fixtures, out of scope).
- `cargo test` in `apps/desktop/src-tauri` ✅ 49 passed; `cargo check` ✅ no warnings.
- `npm run tauri:build:debug --prefix apps/desktop` ✅ succeeded: built
  `apps/desktop/src-tauri/target/debug/atrium-desktop.exe` and NSIS installer
  `apps/desktop/src-tauri/target/debug/bundle/nsis/Atrium_0.1.0_x64-setup.exe` (6.77 MiB). Tauri
  CLI downloaded NSIS into its per-user `%LOCALAPPDATA%\tauri` cache. A manual GUI launch smoke
  (window/tray/quit/theme) was not performed in this headless agent pass — follow-up owner smoke.

## Source layout

```text
apps/desktop/
  src/
    main.tsx                     # cached-theme bootstrap + error boundary + App
    styles.css                   # Tailwind 4 + @atrium/tokens + @atrium/ui theme
    app/
      App.tsx                    # preview shell vs runtime (Tauri/test) selection
      window.ts                  # window label parsing + WINDOW_META
      runtime/
        runtime-app.tsx          # QueryClient/Settings/I18n/Tooltip/Theme/Auth providers
        runtime-shell.tsx        # auth-gated shell: title bar, rail, status bar,
                                 # streams, notification delivery, tray sync, settings, palette
        runtime-hub.tsx          # server project snapshot (P6-03 replaces/extends Hub)
        runtime-placeholder.tsx  # localized Design/Capture/Brief/Ops placeholders
        notification-center.tsx  # bell + center UI
        settings-dialog.tsx      # general / account / notifications / profiles / AI models tabs
        ai-models-settings.tsx   # instance role model defaults settings tab (AT-S11)
    lib/
      api/{client,errors}.ts     # typed REST client over Rust proxy, error envelope parsing
      auth/{AuthContext,LoginScreen,validation}.tsx
      events/{parser,backoff,transport,client,reconcile,types}.ts
      i18n/{catalogs.ts,index.tsx}
      models/model-defaults.ts   # instance model-defaults wire API + validation/permissions
      notifications/{types,adapter,store,quiet,delivery,tray}.ts
      runtime/{types,tauri}.ts   # wire contracts + Tauri IPC bridge (injectable for tests)
      settings/SettingsContext.tsx
      theme/native.ts            # token -> native window theme + pre-paint bootstrap
  tests/                         # shell + window + P6-03 + P6-01/P6-02 UI/Rust-contract tests
  src-tauri/
    Cargo.toml / Cargo.lock      # separate [workspace], pinned Tauri 2.13.1 + plugins + keyring 4.2
    tauri.conf.json              # dev.erikibolya.atrium, strict CSP, hub hidden until themed
    capabilities/{hub,studio,capture,brief}.json  # core:default only, one window each
    src/
      lib.rs                     # BackendState, plugins, command registry, tray/exit lifecycle
      commands.rs                # settings/profiles/auth/api/window/deeplink/external commands
      auth.rs                    # profiles, PAT validation, keyring/DPAPI + memory backend
      security.rs                # URL/path/theme/colour validation
      settings.rs                # non-secret settings + bounds store
      api.rs                     # authenticated REST proxy + login/logout/revoke
      events.rs                  # SSE proxy + stream registry
      notifications.rs           # bounded OS notification + tray badge commands
      windows.rs                 # window specs, lazy create/reuse, bounds, native theme
      tray.rs                    # tray menu, toggle, badge updates
      deeplink.rs                # atrium:// parser/validator
      updater.rs                 # updater channel/signing plan + verification guards
```

## Updater channels/signing plan (handoff to P6-07)

- **Channels:** stable manifest `https://<release-host>/atrium/stable/latest.json` and dev manifest
  `https://<release-host>/atrium/dev/latest.json` (separate endpoints/artifacts; dev never points
  at stable). P6-01 registers `tauri-plugin-updater` with **no** baked endpoint/pubkey (verified by
  Rust test); `updater_status` reports `configured: false` / `updater_not_configured`.
- **Signing ceremony (P6-07, owner approval):** generate the Tauri/minisign keypair; private key
  and password live only in CI secrets (`TAURI_SIGNING_PRIVATE_KEY`,
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`), never in repo or `.tools/`. Public key goes in
  `tauri.conf.json` → `plugins.updater.pubkey`; placeholder keys are not shippable.
  `createUpdaterArtifacts: true` + NSIS `currentUser` stay P6-07 bundle config work.
- **Verification guards already in `src-tauri/src/updater.rs`:** `verify_update_offer` rejects
  unsigned/unverified, missing/malformed SHA-256, mismatched commit (short/full SHA prefix), and
  non-newer/downgrade offers; channel manifest paths are distinct. `UpdaterStatus` is the IPC
  boundary exposed to the WebView; the WebView never chooses endpoints/pubkeys or talks to the
  updater plugin directly. P6-07 wires `check-updates` event → Rust check/verify/drain/relaunch
  using the explicit exit flag (already implemented: `BackendState::request_exit`).

## Handoff notes

- **P6-03 (Hub/Board):** Runtime shell mounts `RuntimeHub` in `runtime-shell.tsx`; replace/extend
  that content with the real Hub module (keep `src/modules/hub/**` ownership). Providers are in
  `runtime-app.tsx`; pass P6-03 custom themes into `ThemeProvider` via `customThemes` (currently
  omitted) and keep theme preference ids saved through `settings_update` (Rust `window_set_theme`
  only caches appearance/background). Reuse `apiClient` (`createApiClient(runtime.native, ...)`),
  `queryKeys`/`RealtimeQueryBridge`, `useI18n` catalogs (add Hub keys to both locales; parity test
  guards completeness), `SettingsDialog`/`SettingsContext`, and `useAuth` (session account/projects).
  Notifications endpoints/event names are provisional until P5-07 lands; reconcile
  `src/lib/notifications/adapter.ts` + `types.ts` normalizers with the final contract. P6-03 theme
  tests currently contribute raw hex fixtures flagged by package-wide `lint:colors`.
- **P6-04 (Atrium Design/Studio):** window label `studio`, route `?window=studio`, placeholder in
  `runtime-placeholder.tsx`; open via rail/tray/deep link. Preview iframes must stay sandboxed
  independently (P4-07/P6-04 preview component); do not embed untrusted HTML in the app WebView.
- **P6-05 (Capture/pairing):** window label `capture`, tray item and deep link ready. Create scoped
  PATs through `runtime.native.apiRequest("POST", "/api/v1/me/tokens", ...)` while signed in with a
  session (Rust adds CSRF/cookies); never expose tokens to WebView logs/URLs/notifications. Hotkey
  registration and pairing endpoints are not added yet; coordinate in P6-05.
- **P6-06 (Brief):** window label `brief`, tray item, placeholder ready.
- **P6-07 (Packaging/release):** updater config/pubkey, installer protocol registration for
  `atrium://`, NSIS/bundle signing, version/build/commit info (`updater_status` currently uses
  `CARGO_PKG_VERSION` and debug/release channel), clean-profile keyring/real-credential-manager
  smoke, and docs. Known deviation: `tauri-plugin-store` is not used; non-secret settings live in
  our typed JSON store (`settings.rs`) under the Tauri app config dir.
- **P7 (Atrium Ops):** admin routes (`/api/v1/admin/*`, `/api/v1/worker/*`) are blocked by the Rust
  proxy; rail Ops opens `<profile server_url>/ops` via `external_open` with an informational toast.
  Ops is the web admin dashboard, not a desktop window.
- **P5-06/P5-07:** `packages/ui` was not modified by P6-01/P6-02 (existing baseline primitives and
  43 tests preserved); P5-06 compare component and P5-07 notification/comment components can be
  consumed by P6-03/P6-04. P5-07 must keep notification payloads secret-free/bounded and either
  serve `/api/v1/me/events` or confirm the `/api/v1/events` fallback; add run-stream routing if the
  optional run stream is wanted (today `/runs/{id}/events` is JSON).

## Deviations / known limitations

- No root npm workspace/lockfile edits (P5-03 owns); `apps/desktop/package-lock.json` updated with
  exact `@tanstack/react-query@5.108.7`. `packages/ui` untouched.
- Deep-link and store Tauri plugins are deliberately not registered (argv parsing + own JSON
  settings store); single-instance, notification, autostart and updater plugins are registered.
- Real OS credential-manager read/write and OS notification/tray visuals are implemented via the
  `keyring`/Tauri plugins but unit tests use injectable memory/fake bridges; manual Windows smoke
  needed. GUI launch smoke was not run in this pass (debug build succeeded).
- `apps/desktop` Vite build emits a >500 kB chunk-size warning (React + UI + Query bundle); no
  runtime failure. Code-splitting can be revisited in P6-07/P7.
- Account stream path `/api/v1/me/events` is contract-first with automatic fallback to the current
  P2-07 `/api/v1/events`; notification API paths are provisional pending P5-07.
- Legacy preview shell mock strings remain in `App.tsx`/`hub-board.tsx`/`inspector-panel.tsx` for
  the existing preview tests; runtime shell/auth/settings/notifications shell strings are all in
  EN/CS catalogs.
