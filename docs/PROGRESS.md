# Atrium v2 — Progress Log

Rolling checkpoint for the autonomous build (updated by the orchestrator). Detailed task specs
live in `docs/tasks/`; checkboxes in `docs/PLAN.md` are updated only after local/CI verification.

## 2026-12-30 — Integration and handoff

- The worker can verify a pinned update and recover lost acknowledgements.
  Ops shows active jobs and requires a fresh, explicit decision before
  abandoning a stopped worker's job. Managed updates remain opt-in.
- Capture handles large uploads, recording recovery and separate destinations.
  The extension and Hub retain receipts after connection loss. Proof, replies,
  notifications and attention use server-side checks. Confirming a proof leaves
  review and merge unchanged.
- Board and Metrics share team selection. Hub can look up an uncertain task
  submission. Studio and Brief verify preview identity and decision revisions.
  The reviewer correction requires a single raw JSON verdict and read-only work.
- Migration 0101 adds the import ledger, historical records and identity map.
  Installing it leaves old projects untouched. A transfer requires separate
  authorization. [Verification](TESTING.md) and [remaining acceptance work](tasks/BLOCKERS.md)
  cover the release and operational limits.
- Continue work in Atrium from the project's saved queue and existing task
  branches. Preserve stopped and paused loops until their owners resume them.
  Check [dogfooding evidence](runbooks/dogfooding.md) before retiring fallback
  workspaces. The last signed Linux package is [0.1.8](release/0.1.8.md).

## 2026-12-16 — Final overnight state (branch `dev`)

- **CI green on final tip `5f64ca3`** (feature code `7084a8d` + README/Tauri tidy + CI flake
  headroom; all jobs: Rust workspace fmt/clippy/tests with Postgres 17, Atrium Ops web UI,
  Shared UI + desktop shell, Atrium Capture extension, Annotations, Design tokens).
- **Local verification:** 162 Rust test binaries ok (real Postgres 17; Windows local, plus Linux
  target clippy clean); npm: tokens 50, annotations 41, ui 50, extension 130, desktop 264,
  ops 71; Tauri separate workspace 79 Rust tests; desktop-release + legacy-import scripts 16;
  Tauri debug NSIS build succeeded; real local headless Chrome + .NET adapter fixture renders
  passed; Ops/extension/desktop TypeScript typechecks + Vite builds passed.
- **Main checkout:** `D:\dev\Atrium`, branch `dev`, pushed to `erikibolya/atrium`; `main`
  untouched; old `D:\dev\AgentAtrium` and `Z:\repos\redline` untouched.
- **Remaining owner/environment-gated items:** see `docs/tasks/BLOCKERS.md` (live WSL
  OpenCode smoke, real Windows capture backend/clean-profile smoke, real bubblewrap/Docker
  containment + CI browser/toolchain provisioning, updater key ceremony, derived media jobs,
  extension browser e2e, P8-03 live legacy DB import, P8-04 dogfooding/burn-in, P8-05 final
  brand/domain/release/archive, P0-03 Docker Desktop compose smoke).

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
- **P2-02 worker protocol + runtime shell:** additive `run_task`/`merge_run` contracts,
  migration 0004 worker binding/stale build, `/api/v1/worker/*` routes, idempotent registration/
  heartbeat/claim/lease/events/result, worker config/token permission checks, HTTP client,
  runtime loops and `CommandHandler` seam; contracts/server/worker tests verified locally and CI
  green on `cfb08de`.
- **P2-03/P2-05/P2-07 foundations:** worktree service, prompt renderer + OpenCode adapter/fake
  server, and task/run/loop/artifact HTTP API + SSE + CLI verified locally (`83acb37`, `4ae7b83`).
- **P2-06 runs/review/executor:** server transactional completion hook (`RunsCompletionHook`),
  evidence persistence, deterministic retry/infra-budget feedback gate, reviewer/human review
  policy (full autonomy only for implementation + verify + reviewer approve; human approval for
  other kinds; DesignStudy never automerges), merge-to-dev flow, live human review endpoint;
  worker `AtriumExecutor` for `run_task`/`merge_run` with real git worktree, P2-05 OpenCode
  sessions, verify runner, reviewer mutation checks, typed results/failures and fake-runtime
  tests. Core redaction word-boundary fix for `sk-` inside branch names. All workspace tests
  (Postgres, contracts, core, server, worker, CLI) passed locally; CI green on `414bb23`.
- **P3 wave A (verified locally + CI green `311c501`):** P3-02 feedback/retry/unblock/split,
  P3-03 deterministic board projection/API (`/projects/{id}/board`, `/tasks/{id}/children`,
  repeatable-read snapshots, counts == cards), P3-04 budgets/spend ledger/temporary
  boosts/reservations/waits (`0005_budgets.sql`, `cost_micros`, default
  `BudgetSpendCompletionHook`), P3-05 knowledge Proposed/Active lifecycle, human approval,
  four-document trusted curator, active-only prompt slice (`0006_knowledge.sql`). Event catalog
  and generated docs/api schemas updated additively; PAT `task:read` allowed on board reads.
- **P3 wave B (verified locally + CI green `7678008`):** P3-01 deterministic supervisor loop
  (fair-share plan publication, wake broker + polling fallback, pause/resume/drain, deploy
  drain, `0009_supervisor.sql`), P3-06 read-only audit tasks + structured reports/remediation
  (`0007_audit_tasks.sql`, worker audit report contract, completion hook), P3-07 hosted MCP
  `/mcp` endpoint with 10 tools + strict schemas (`schemas/mcp-tools.json`, `0008_mcp.sql`),
  P3-08 project metrics + Ops worker/queue read models, P3-09 checkout-sync outbox
  (`0009`/`0010`) + stale-build/update job policy + signed manifest verifier/staging/sync worker
  (`0010_updates.sql`, `deploy/wsl/P3-09-UPDATES.md`). Completion hook chain is
  `AuditReportCompletionHook` → `UpdatesCompletionHook` → budget spend → P2-06 runs/review.
  Event catalog and docs/api schemas regenerated; all workspace tests/clippy/fmt passed.
- **Wave C (verified locally + CI green `60d720b`):** P4-01 verified artifact blob store
  (`0011_artifacts_blob.sql`: quotas/retention/purge/GC, streaming upload, MIME/caps/hash,
  worker artifact upload lease check, backup verification), P4-02/03 renderer protocol v1 +
  orchestrator (NDJSON, sanitizer/CSP, source snapshot, sandbox plans, worker `design.render`
  bridge) + static-html adapter, P4-06 Design Studio API (`0012_design.sql`: studies/rounds/
  variants/render jobs/comments/decisions/handoff, human-only, never automerge), P5-01/02/07
  visual capture domain/API/intake/comments/notifications/STOP/confirm (`0013_visual.sql`;
  bounded multipart uploads, trace scrubbing, derived media job returns honest
  `derivation_not_configured`), P5-03 extension port (connect/PAT, overlay, offline drafts/
  bundles, 84 tests), P6-01/02 desktop shell (Rust auth/SSE proxy, OS keyring/DPAPI,
  multi-window/tray/deep links, realtime reconciliation/notifications, Tauri debug+NSIS build),
  P6-03 Hub UI + per-account preferences/theme sync (`0014_preferences.sql`, EN/CS). CI fixes:
  Linux renderer stderr drain race, unix test shadowing, platform link check, Czech async wait.
- **Wave D + E + P8 tooling (committed `aecb8ac` / `3f16d08`; locally verified):**
  - **P4-07 preview/recovery:** sanitized preview serving with strict CSP/security headers +
    missing-artifact rebuild/recovery (`0015_preview.sql`), manager+ idempotent rebuild,
    descriptors, live preview disabled default; P4-04 `playwright-web` (real headless Chrome
    CDP render locally, screenshots/PDF/Tailwind source rebuild, 6 tests) and P4-05
    `blazor-static` (.NET offline restore/build/render, GC/address-space lessons, 5 tests).
  - **P5-04/05/06/07:** extension recording/video/trace with explicit consent/optional
    tabCapture+offscreen permissions and redaction (130 extension tests); desktop capture
    module + Rust capture commands/draft store/redaction/offline queue (`59` src-tauri tests,
    `260` desktop tests; production capture backend fails closed pending native provider);
    visual proof worker upload/compare API/migration `0016_proof.sql`/`VisualProofCompare`
    UI (`50` packages/ui tests) with prompt visual evidence; intake/comments/notifications/
    STOP/confirm server APIs + extension/Hub integration.
  - **P6-04/05/06/07:** Studio UI (sandboxed preview iframe, variants/viewports/fullscreen,
    brief/render/comments/human decisions/handoff; 37 tests); runtime wiring for Hub/Design/
    Capture/Brief + desktop↔extension pairing with bounded PAT scopes/one-time token; Brief
    placeholder; packaging/release config (NSIS currentUser, fail-closed updater verification,
    channel manifests/scripts/manual release workflow, owner runbook; `79` src-tauri tests,
    9 release-script tests, debug NSIS build succeeded).
  - **P7-01/02/03:** observability backend (redacted bounded log ring + `/api/v1/ops/logs`,
    read-only overview/runs/workers/storage/version snapshots, 9 deterministic alerts; 15
    tests); Ops web UI (`apps/ops`, 44 tests, EN/CS, admin login gate, overview/workers/queue/
    logs/metrics/alerts/storage/access) + server admin read APIs and `/ops` static CSP serving;
    Ops actions backend (`/api/v1/ops/actions/*`, typed reasons, audited, idempotent; loop/
    recover/retry/revoke/backup verify/restore plan), backup/restore CLI & deploy scripts and
    runbook; Ops action UI (`ReasonedActionDialog` + controls via `OpsActionSlot` for loops,
    runs, workers, tokens/sessions, accounts and backup verify/plan; 27 new UI tests, 71 total
    in `apps/ops`).
  - **P8-01/02 Brief authoring + links/review (verified locally):** core pure brief graph/
    sketch/conversion rules; contracts brief/brief_links DTOs; migration `0018_brief.sql`
    (documents/revisions/immutable snapshots/node links/links/reviews); server `/projects/{id}/
    briefs` CRUD/revisions/restore, conversion preview + atomic idempotent Backlog task/goal
    creation (links/citations only approved/visible Active knowledge), review flow
    draft→in_review→approved/changes_requested with human-only approval/feedback, knowledge/
    capture links with Proposed-vs-Active isolation and broken-link degradation; Brief desktop
    module (accessible SVG/DOM graph canvas, inspector, bounded sketch editor, sanitized plain
    markdown, conflict banner, revision history/restore, Convert dialog, links/review panel,
    EN/CS; wired into runtime shell via Rust proxy). Tests: p8_01/p8_02 server HTTP/migration
    + core/contracts + desktop (264 tests). Deviations: task dependencies are carried as
    structured description/links (no new dependency table); no inline capture thumbnail preview
    in links panel; sketch coordinate editing only via server/core validation/clamping.
  - **P8 docs/tooling:** cutover runbook, draft v2 release notes, mobile thin-client API spike,
    sanitized legacy export→Atrium import CLI with deterministic IDs/hashes/redaction and 7
    tests; no live old-DB migration claimed (P8-03/04/05 remain owner/integration-gated).
  - **Contract/schema:** `ops:action` scope added; event/schema docs regenerated for additive
    contract changes. Workspace verification: **158 Rust test binaries ok** (real Postgres,
    fmt + clippy `-D warnings` clean), npm tokens 50 / annotations 41 / ui 50 / extension 130 /
    desktop 260 / ops 44, desktop-release + legacy-import script tests 16.
- **Honest owner/environment-gated items (not faked):** live WSL real-OpenCode smoke
  (`deploy/wsl/SMOKE_EVIDENCE.md` stays blocked), real Windows screen/video capture backend and
  clean-profile GUI smoke, real bubblewrap/Docker containment/CI browser+toolchain provisioning
  (Windows process-mode tests only; adapters have explicit SKIP when tools absent), real
  updater minisign key ceremony/clean-profile update smoke, derived media thumbnail/contact-
  sheet jobs (`derivation_not_configured`), extension Playwright browser e2e (component/unit
  coverage only), live legacy DB import/P8-01/02/04 Brief authoring/dogfooding/burn-in,
  final brand/domain/trademark approval and archive of old repos (owner only).
- **Next:** final CI verification on `dev`, owner-gated smoke/signing/cleanup, and cutover per
  `docs/cutover/CUTOVER.md` once approved.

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
