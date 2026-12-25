# Atrium Ops (web)

Admin-only technical operations dashboard for Atrium (P7-02). It is a standalone React 19 +
TypeScript + Vite 8 + Tailwind CSS 4 app (not a root npm workspace) served by `atrium-server`
under `/ops` with a strict Content Security Policy. It consumes `@atrium/tokens` semantic
`--atrium-*` variables and `@atrium/ui` shell primitives (AppShell, TitleBar, ActivityRail,
Panel, StatusBar, Button, Input, Select, Tabs, Dialog, Badge) and Lucide icons.

## Commands

```bash
npm ci            # standalone lockfile (apps/ops/package-lock.json)
npm run typecheck
npm test          # Vitest + RTL + jsdom
npm run lint:colors
npm run build     # emits apps/ops/dist (index.html + /ops/assets/<fingerprint>)
```

The server serves the built directory from `apps/ops/dist` by default or from the directory in
`ATRIUM_OPS_UI_DIR`. Vite `base` is `/ops/`, source maps are disabled, `modulePreload.polyfill` is
off, and the built `index.html` only references same-origin `/ops/assets/*` files (no inline
scripts/styles) so it runs under the server CSP.

## Dependencies and CSP note

Charts are lightweight accessible SVG + data-table alternatives and the log/audit detail is a
read-only `<pre>` JSON view with text-only rendering. No Recharts or CodeMirror dependency was
added; this keeps the strict CSP (no `eval`/`unsafe-inline`) simple, keeps the bundle small and is
fully testable in jsdom. No raw color literals exist in `src/` or `tests/` (enforced by
`npm run lint:colors` and a Vitest check).

## Features

- Cookie session login with CSRF (in-memory CSRF token), optional read-only PAT (`ops:read`) kept
  in memory only, admin gate (non-admin/agent tokens see a forbidden state and no Ops data is
  fetched), logout, session-expiry redirect to login.
- Overview/runtime/version/readiness/alerts/workers/queue/storage panels (P7-01 `/api/v1/ops/*`,
  P3-08 `/metrics`, `/workers`, `/queue`).
- Workers list + detail (capabilities, toolchains, capacity, stale-build status, project
  allowlist); queue/run monitor with category/project filters, cursor pagination, safe run detail;
  logs viewer with level/target/request id/project/worker/actor/text/since filters, cursor "load
  older", retention caveat, redaction indicator, read-only JSON detail dialog and sanitized
  current-view download; metrics charts with accessible labels/tables and range selector;
  alerts with text/icon states; storage + artifact verifier backup status.
- Token/session/account admin read views backed by `/api/v1/ops/admin/*` (safe metadata only; no
  hashes, plaintext tokens or secrets) with tabs, filters and cursor pagination plus an audit
  event read tab with expandable redacted metadata.
- EN/CS catalogs complete from day one, locale date/number/duration formatting, theme selection
  (built-in/system/custom themes) synced through P6-03 `/api/v1/me/preferences` with a non-secret
  local cache fallback, keyboard focus, skip link, reduced-motion CSS.

## P7-03 action seam

P7-02 is read-only. Views mount `<OpsActionSlot>` containers (`data-slot="ops-action-slot"`,
`data-action-kind`, `data-action-id`, `data-can-mutate`) only for worker, run, PAT, agent-token and
session targets when an `OpsActionRenderer` is supplied. P7-03 owns `src/features/actions/**` and
`apps/ops` integration: pass `renderAction={({ target, canMutate }) => ...}` to `<OpsApp>` (see
`src/features/action-slot.tsx`) to inject typed-reason dialogs/buttons without editing the read-only
views. `permissions.canMutate` is true for admin cookie sessions or writable PATs with
`ops:admin`/`ops:action`, and false for read-only `ops:read` PATs.
