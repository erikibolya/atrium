# Atrium v2 — Long-Term Plan

Status: P0 ready to start. Owner: Erik. Old repos `D:\dev\AgentAtrium` and `Z:\repos\redline` are
read-only references until cutover. Repository: local `D:\dev\Atrium` (remote added later).

## Working model

- [ ] Desktop 0.1.2 Windows x64 preview: validate the installer and publish checksums.

- [x] [Headless access](HEADLESS.cs.md): CLI HTTPS, MCP project check, loop control
  and daily token limits tested locally.
- [x] Confirm live OpenCode MCP and REST project reads with a project PAT.
- [ ] Before pilot dispatch verify worker versions, model availability and review policy.

- One repo, Rust workspace + Tauri desktop + TS extension. ADRs in `docs/ADR.md` are binding
  until revised; record deviations there.
- Work is split into small tasks (`P<phase>-<nn>`). Each task has clear file ownership, red tests
  first where practical, and an acceptance check in CI. Subagents work in separate git worktrees
  or owned directories; integration goes through `dev`; no agent edits shared files concurrently.
- Every task updates docs/tests. Do not fake retries/state in SQL; do not weaken tests to pass.
- The new project dogfoods itself as soon as P2/P3 can manage a task; old AgentAtrium remains
  available as the reference implementation during migration.
- No secrets in repo; project-local toolchains only; host config/containers changed only with
  owner approval.

## Phases

### P0 — Foundations (ready now)
Deliver a clean workspace, pinned toolchain, CI, local dev DB, contract conventions and ADRs.
Acceptance: `cargo fmt/clippy/test` runs on empty workspace crates in CI; extension test harness
runs; docs/ADR/feature inventory committed; Postgres dev container works.

Tasks:
- [x] **P0-01 Repo bootstrap**: workspace `Cargo.toml`, `rust-toolchain.toml`, crate stubs
  (`atrium-core`, `atrium-contracts`, `atrium-server`, `atrium-worker`, `atrium-renderer`,
  `atrium-cli`), `apps/desktop`, `apps/extension` placeholders, `.editorconfig`, license/readme.
- [x] **P0-02 Tooling policy**: project-local/shared Rust toolchain setup (do not write host
  registry/global config), cargo cache layout, dev scripts, WSL/Linux build notes.
- [ ] **P0-03 Dev infrastructure**: `compose.yaml` with Postgres 17 + persistent test DB,
  healthchecks, `.env.example`, test fixture strategy for real Postgres.
- [x] **P0-04 CI**: lint/format/clippy/tests matrix (Rust, extension Node tests, desktop check),
  Postgres service, caching, required checks documented.
- [x] **P0-05 Contracts conventions**: OpenAPI/JSON Schema generation, versioning/compat rules,
  error envelope, event envelope, ID/timestamp conventions, adapter protocol v1 sketch.
- [x] **P0-06 ADR implementation guardrails**: split `docs/ADR.md` decisions into actionable
  checklists, define threat model v1 and secret-handling rules.
- [x] **P0-07 Extension/desktop feasibility spike**: verify Tauri v2 + WebView2/WebKit build and
  MV3 extension skeleton in this workspace; record findings/risks.
- [x] **P0-08 Task backlog sync**: convert phase tasks into `docs/tasks/P*.md` specs with
  acceptance criteria and dependencies; keep this checklist updated.
- [x] **P0-09 Design tokens and theme architecture**: `packages/tokens` schema, built-in themes
  (Atrium Dark/Light/Brand/High Contrast), semantic `--atrium-*` variables, contrast validation,
  shared token output for desktop/Ops/extension; initial brand palette (Atrium Teal seed) and
  no-raw-color lint rule. Unblocks all UI work in P5/P6/P7.

### P1 — Contracts, core domain, Postgres schema and complete auth
Acceptance: clean DB migration; owner bootstrap/login/logout; invite/reset; roles/memberships;
PAT/agent tokens with scopes; CSRF/rate-limit/audit tests; project list/create/archive;
roles/agents/worker registration records; core task/run/goal state rules tested.

Tasks:
- [x] **P1-01 Postgres baseline & migrations**: `_sqlx_migrations` baseline (squashed schema, no
   legacy migration baggage), naming/timestamps/IDs; migration tests.
- [x] **P1-02 Auth core**: Argon2id passwords, sessions, CSRF, cookie policy, login/logout/me,
  password change, rate limiting, audit events.
- [x] **P1-03 Accounts & invites/reset**: owner bootstrap, user CRUD, invite/reset one-time links
  (hashed tokens, TTL/revocation), statuses.
- [x] **P1-04 Project roles/memberships**: owner/admin/manager/member/viewer/tester model,
  project CRUD/settings, membership enforcement matrices, 404/403 policy.
- [x] **P1-05 PAT + agent tokens**: hashed storage, scopes/project allowlists, read-only, expiry,
  rotation/revoke, auth extractor middleware, agent-token route restriction.
- [x] **P1-06 Core domain crate**: task/run state machines, goal parent/child derivation,
  retry/failure classifier, fair-share allocation, review signature rules; exhaustive unit tests.
- [x] **P1-07 Contracts & realtime envelopes**: DTOs, errors, event types, SSE/WebSocket envelope,
  OpenAPI/schema export; auth middleware tests with fake server.
- [x] **P1-08 Auditor/audit log + secret redaction** primitives with tests.

### P2 — Server control plane, worker protocol and vertical run slice
Acceptance: end-to-end local demo — create project/task (auth PAT), worker registers/claims,
OpenCode (or fake runtime for CI) runs in worktree, verify command executes, events stream,
run evidence persisted, review decision applies policy; worker restart/recovery safe.

Tasks:
- [x] **P2-01 Queue/leases**: transactional claim (SKIP LOCKED), lease heartbeat/expiry,
  recovery, stale-run reconciliation, idempotent commands; concurrency tests against Postgres.
- [x] **P2-02 Worker protocol**: registration, capabilities/toolchains/capacity, heartbeat,
  command envelope/result, streaming events, version mismatch/stale-build reporting.
- [x] **P2-03 Worktree service**: one worktree per task run, base branch resolution, reuse +
  clean sync with default branch, conflict abort, dirty tree rejection, cleanup; tests.
- [x] **P2-04 Command runner & process containment**: bounded output/timeouts/process groups,
  env allowlist, PATH/global-tool guards, shell/sandbox abstractions; tests.
- [ ] **P2-05 OpenCode adapter**: session create/prompt/SSE/abort/stats through worker; fake
  server for CI; real WSL smoke; prompt rendering with byte caps and no secrets.
- [x] **P2-06 Run executor/verify/review gate**: run lifecycle transitions, verify command,
  dirty-tree check, reviewer agent, policy full autonomy vs human approval, merge to `dev`
  (never `main`/force), events/evidence.
- [x] **P2-07 Minimal server API + SSE + CLI seed**: projects/tasks/runs/loop endpoints, task
  create/claim/run, artifact upload basics, `/health/live|ready`, CLI prototype; API tests.
- [ ] **P2-08 Local WSL worker bring-up**: headless worker systemd unit, Docker/WSL sandbox
  layout, secrets file perms, smoke run on Atrium test repo; no Windows worker, no host config
  writes.

### P3 — Orchestration parity
Acceptance: deterministic supervisor loop handles multi-project fairness, pause/resume/drain,
retry guidance, repeated-failure gate, goals/split, budgets/boosts, knowledge approval/curator,
audits, MCP read/tools, metrics; flaky/bug lessons covered by regression tests.

Tasks:
- [x] **P3-01 Supervisor loop & fair-share pool**: project selection, capacity/wake signals,
  plan publication ordering, pause/stop/queue-empty restart, deploy drain; race tests.
- [x] **P3-02 Retry/block/review feedback**: retry guidance, feedback signatures, auto-return on
  progressing rejection, split goal creation, max attempts/blocked state.
- [x] **P3-03 Goals/split/children UI projection**: parent status reconciliation, active-child
  board tab placement, expand/collapse, counts match rendered cards; tests.
- [x] **P3-04 Budgets/cost/temporary boosts**: project/daily/task budgets, spend accounting,
  boost capacity expiry/release, over-budget waits.
- [x] **P3-05 Knowledge store & auto-curator**: Proposed/Active lifecycle, citations, byte caps,
  project isolation tests, four stable guideline docs auto-curator with supersede/audit, proposal
  API/UI later.
- [x] **P3-06 Audits & remediation**: audit task kind, read-only reports, remediation task
  generation, report evidence.
- [x] **P3-07 MCP server + tool surface**: auth (agent/PAT/owner), read tools + task/capture
  proposals/tools; contract tests.
- [x] **P3-08 Metrics & Ops read models**: runs/throughput/cost/failures projections, worker/
  queue health snapshots for Ops.
- [x] **P3-09 Checkout sync/self-update policy**: reviewed commits sync to `origin/dev`, platform
  update from expected commit, renderer/dependency sync, stale-build reporting.

### P4 — Generic renderer, artifact store, Design Studio backend
Acceptance: shared artifact blob store with permissions/retention; adapter protocol v1; adapters
static-html, playwright-web (headless browser over web project), blazor-static (.NET external
toolchain); sandbox limits; human-only Design Studio workflow with brief → variants → decision →
implementation task; regression tests for renderer lessons.

Tasks:
- [x] **P4-01 Artifact blob store**: content-addressed blobs, metadata, access checks, size/MIME
  caps, retention/cleanup, upload/download APIs, backup notes; tests (incl. path traversal).
- [x] **P4-02 Renderer adapter protocol + orchestrator**: JSON protocol, sandbox plan
  (bubblewrap/Docker/process rules), time/CPU/memory/address-space/file limits, source snapshot
  sanitization, no secrets, infrastructure classification; unit/containment tests.
- [x] **P4-03 `static-html` adapter**: manifest validation, preview assets, security sanitization.
- [x] **P4-04 `playwright-web` adapter**: build/serve project profile, headless Chromium render
  at viewports, screenshot/PDF/HTML output, Tailwind/build from source, offline safety.
- [x] **P4-05 `blazor-static` adapter**: .NET toolchain bridge, Razor component rendering,
  Tailwind from source, correct dotnet/Tailwind/NuGet resolution; regression tests from
  AgentAtrium renderer audit.
- [x] **P4-06 Design Studio domain/API**: studies, rounds, variants, comments, decisions, brief
  approval, revision request, variant approve/reject, implementation task handoff + reference
  materialization; never automerge.
- [x] **P4-07 Preview/recovery service**: static preview serving/CSP, missing artifact rebuild,
  live preview host contract (optional/disabled by default).

### P5 — Visual intake, capture and visual proof
Acceptance: extension + desktop capture submit annotated screenshot/video/trace to Atrium; task
can be created from capture; agent run receives annotations and returns visual proof round; review
compares original vs proof; drafts/offline export work; security/redaction tests pass.

Tasks:
- [x] **P5-01 Visual domain/data model**: `VisualCapture`, `VisualRound`, `Annotation`, media
  metadata, normalized schema, links to task/run; migrations + validation tests.
- [x] **P5-02 Visual API + artifact integration**: multipart/streaming uploads with caps,
  thumbnail/contact-sheet jobs, download/preview auth, round creation/listing; contract tests.
- [x] **P5-03 Extension port**: move Redline MV3 extension into `apps/extension`, rebrand to
  Atrium Capture, connect to Atrium API/PAT with origin-scoped permission, preserve overlay
  screenshots/annotations/drafts/offline export.
- [x] **P5-04 Extension recording/video**: tabCapture/offscreen/debugger trace/redaction caps,
  video annotation timeline/contact sheet; tests/e2e in Chromium.
- [x] **P5-05 Desktop capture module**: Tauri hotkey/tray screenshot + region capture (Windows
  first), frozen overlay/annotation, video/screen capture, local drafts/offline queue, upload.
- [x] **P5-06 Visual proof in runs/review**: agent prompt receives annotations; worker uploads
  proof artifacts/events; review UI/API compares original annotations and latest proof; no
  automerge bypass.
- [x] **P5-07 Task intake & handoff UX**: create task from capture, attach capture to existing
  task, notifications/needs-attention, comments/thread, STOP/confirm semantics.

### P6 — Atrium Desktop suite (Tauri v2)
Acceptance: Atrium Desktop connects/auths, shows live board/tasks/runs, opens Studio, Capture
and Brief windows, handles notifications/tray/updater and offline/token storage on Windows; tests
and packaging documented.

Tasks:
- [x] **P6-01 Tauri shell**: workspace app, tray, multi-window, deep links/profiles, keyring/DPAPI
  token storage, login/PAT flow, updater channels/signing plan.
- [x] **P6-02 Realtime client + notifications**: SSE client with reconnect, desktop
  notifications, needs-attention badge, shared contracts with server.
- [x] **P6-03 Hub/Board UI**: projects, board tabs, task detail, needs-attention, run evidence,
  metrics summary; responsive/keyboard accessible; i18n EN/CS.
- [x] **P6-04 Studio UI**: variant compare/preview, viewports/resizer/fullscreen, brief/comment/
  decision panels, annotations/visual proof comparison; keyboard/focus tests.
- [x] **P6-05 Capture UI integration**: desktop capture window + extension pairing/connection,
  upload/draft status.
- [x] **P6-06 Brief shell**: placeholder/initial Brief window integrated with auth/navigation.
- [x] **P6-07 Packaging/release**: Windows installer (NSIS), dev/stable update manifests,
  version/build info, smoke test on clean profile.

### P7 — Atrium Ops dashboard and observability
Acceptance: web admin dashboard (served by server, separate from product UI) shows service/
worker/queue health, active/stuck runs, logs, metrics, alerts, storage and token management; all
actions audited; structured logs/tracing/metrics; backup/restore and deploy drain docs.

Tasks:
- [x] **P7-01 Observability backend**: tracing/log fields, structured logs API, uptime/worker/
  queue snapshots, alerts thresholds, build version reporting.
- [x] **P7-02 Ops web UI**: services/workers/services status, queue/run monitor, logs viewer,
  metrics charts, alert states, token/session admin; admin-only auth tests.
- [x] **P7-03 Operations actions**: pause/resume/drain loops, retry/recover stuck runs, worker
  revoke, backup/restore instructions + verification; typed reasons/audit.

### P8 — Brief/Task authoring, dogfooding, cutover
Acceptance: Atrium Brief creates structured briefs/diagrams that produce tasks/knowledge;
Atrium v2 builds itself under its own supervisor/workers; old history/artifacts import verified;
old AgentAtrium/Redline archived; release docs complete.

Tasks:
- [x] **P8-01 Brief/Task domain & canvas**: documents, flowchart/dependency/machine graph nodes,
  design proposal sketches, convert selected nodes to tasks/goals/acceptance criteria.
- [x] **P8-02 Knowledge/visual links**: briefs link to project/role knowledge and captures;
  review/approve flow.
- [ ] **P8-03 History import/export**: export/import tools from old AgentAtrium Postgres and
  Redline sessions into Atrium domain + artifact store (optional migration; verified counts/
  hashes).
- [ ] **P8-04 Dogfooding rollout**: switch Atrium development to Atrium v2 loop/workers; parity
  burn-in; fix blockers; keep fallback.
- [ ] **P8-05 Rebrand & release**: app ids/icons/domains, docs/website, archive old repos,
  mark Redline retired, publish v1/v2 notes.
- [x] **P8-06 Mobile thin client design spike**: API compatibility review for iOS/Android later.

### P9 — Parity, multi-team runtime and operational hardening
Full task specs and waves live in `docs/tasks/P9.md`. Wave 1 (safe parallel autonomy):
- [x] **P9-01 Task dependencies & work-scope serialization**
- [x] **P9-02 Supervisor loop safety gates & stopped lifecycle** (no-progress gate documented as not yet ported)
- [x] **P9-03 Checkout sync worker wiring**
- [x] **P9-04 Output language directive**
Wave 2 (teams/routing): [x] P9-05 teams as runtime scope + worker capability routing; [x] P9-05b
worker capacity control plane (no-restart overrides + cleanup); [x] P9-06 autonomy safeguards.
Wave 3 (lifecycle/learning): [x] P9-07 audit controls (finding status/dismiss/restore,
remediation linkage, audit request creation controls in REST/MCP/UI and threshold/mode/scope/
max-auto/budget/focus auto-create hook); [x] P9-08 permanent delete cleanup; [x] P9-09 run
evidence & knowledge learning (owner decision 2026-12-19: keep full-text/ILIKE fallback, no
embeddings/hybrid retrieval planned);
[x] P9-10 design preview/metrics (host/reaper + design metrics + Studio controls + signed-URL
disabled-by-default live-preview proxy/frame); [x] P9-11 temporary boost modes (planner, Duration/TaskSet/Auto backend + reaper/Auto
reconcile, Budgets UI, board + Ops indicators, run-to-agent assignment + temporary-agent claim
gating, supervisor agent-capacity planning, desktop roster role grouping/assigned-busy/legacy
fallback and live status bar, Designer selectors and Orchestrator system-managed singleton guard).
Deferred: P9-12 Pixel Office/live roster UI. P9-13 optional runtime/UX extras are complete: MCP
resources + single-agent get, per-worker hardware profile UI, deterministic hiring calculator,
worker live OpenCode probe, task-scoped remediation chat and shared native provider adapter for
role drafts/chat (provider disabled by default). See P9.md.

## Cross-cutting workstreams (run throughout)

- Security: threat model, dependency/secret scanning, authz matrix, sandbox/containment tests.
- Reliability: crash/restart recovery, idempotency, database backup/restore, failure-injection
  tests.
- UX/brand: Atrium identity, desktop design system, EN/CS localization, accessibility.
- Performance: worker throughput, queue latency, artifact upload/streaming, UI responsiveness.
- Documentation: ADR updates, task specs, runbooks, testing inventory.
