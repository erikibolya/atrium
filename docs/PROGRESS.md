# Atrium v2 — Progress Log

Rolling checkpoint for the autonomous build (updated by the orchestrator). Detailed task specs
live in `docs/tasks/`; checkboxes in `docs/PLAN.md` are updated only after local/CI verification.

## 2026-12-16 — P1 complete; P2 in progress

- **P1 complete (auth/accounts/projects/tokens/audit/contracts/core):** P1-02 auth core,
  P1-03 accounts/invites/resets/bootstrap, P1-04 projects/memberships/roles/agents + RBAC,
  P1-05 PAT/agent tokens + bearer auth + token policy middleware; all server tests (P1 + P2-01)
  verified locally against PostgreSQL 17 and in GitHub CI (`6482d97` green).
- **P2-01 queue/leases/runtime:** migration 0002 runtime schema, transactional SKIP LOCKED queue,
  leases/heartbeats/recovery, append-only events, command completion hooks; 20 tests local DB.
- **P2-04 worker command runner:** bounded output, env allowlist/guards, path containment, Unix
  process-group containment, sandbox abstraction; Windows + Linux tests (incl. WSL run).
- **P2-08:** WSL systemd/compose templates, security/runbook and smoke tooling in `deploy/wsl/`;
  live smoke intentionally marked blocked until runtime slice lands.
- **In progress:** P2-03 git worktree service, P2-05 OpenCode adapter + prompt renderer,
  P2-07 minimal API/SSE/artifacts/CLI.
- **Next:** P2-02 worker protocol/runtime shell (after P2-03/P2-05/P2-07 interfaces settle),
  P2-06 run executor/verify/review/merge, live smoke.

## 2026-12-15 — P0 foundation, P1 wave A, UI/Capture foundations

### Verified and committed
- **Repo/bootstrap:** Rust workspace (`core`, `contracts`, `server`, `worker`, `renderer`, `cli`),
  Postgres compose, toolchain policy, CI (Rust + Postgres 17, tokens, annotations, extension,
  desktop-ui jobs), MIT license.
- **Design:** `packages/tokens` (108 semantic tokens, 4 built-in themes incl. Atrium Brand teal,
  validator, CSS compiler, WCAG contrast checks, no-raw-color lint; 50 tests); `docs/DESIGN_SYSTEM.md`,
  ADR-011/012.
- **Docs/specs:** `docs/SPEC.md`, `ARCHITECTURE.md`, `FEATURE_INVENTORY.md`, `ADR.md`,
  `TESTING.md`, `CONTRACTS.md`, `SECURITY.md`, `TOOLCHAIN.md`, `spikes/P0-07-feasibility.md`,
  and P0–P8 task specs in `docs/tasks/`.
- **Core domain (P1-06):** `atrium-core` task/run state machines, goal derivation, failure
  classifier, attempts/retry policy, review feedback signatures, fair-share allocation, budgets;
  73 tests.
- **Contracts (P1-07):** `atrium-contracts` DTOs, errors, scopes, events, worker/renderer
  protocols, capture schema, deterministic OpenAPI/JSON Schema export in `docs/api/`; 64 tests.
- **Audit/redaction (P1-08):** pure redaction primitives in core + append-only audit repository in
  server with transaction support, filters/keyset pagination, DB tests against real Postgres.
- **Server skeleton (P1-01):** SQLx migration `0001_baseline.sql` (accounts/sessions/invites/PATs/
  agent tokens/projects/memberships/roles/agents/workers/audit events), config, error envelope,
  health endpoints, isolated per-test Postgres fixture.
- **Capture foundations:** `packages/annotations` (schema v1, normalized geometry, timecodes,
  validation; 41 tests) and `apps/extension` MV3 **Atrium Capture** skeleton (background/overlay/
  side panel/config/API/drafts; build + 42 tests).
- **Desktop foundations:** `packages/ui` (React 19 + Tailwind 4 + shadcn/Radix primitives,
  ThemeProvider/themes, shell/panels/toolbar/status bar/split pane, command palette; 43 tests) and
  `apps/desktop` Vite/React/Tauri v2 shell with Adobe-like compact layout and theme switching
  (22 tests, Vite build).

### In progress
- **P1-02 auth core** (Argon2id passwords, sessions/CSRF, login/logout/me/change-password, rate
  limiting, audit hooks) — subagent running; DB tests will run against Postgres locally/CI.
- **Tauri Rust `cargo check`** for `apps/desktop/src-tauri` — first validation run in progress.
- **P1-03/04/05** (accounts/invites, projects/memberships/RBAC, PAT/agent tokens) — queued after
  P1-02 interfaces land.

### Notes / follow-ups
- Local Postgres 17 test database can be supplied via `TEST_DATABASE_URL`/`DATABASE_URL` for
  server DB tests; CI always provides it.
- P0-03 compose smoke and actual Tauri desktop build remain to validate where Docker Desktop/MSVC
  environment permits; extension MV3 manual Chrome smoke pending P5.
- Fixed P1-08 audit list SQL word-boundary bug (Rust line-continuation concatenated `created_atFROM`)
  discovered by real-Postgres CI; verified locally against Postgres 17 before push.
- CI on `dev` is authoritative; every commit must keep Rust fmt/clippy/test, tokens, annotations,
  extension and desktop-ui jobs green.
