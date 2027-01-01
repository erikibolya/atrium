# Atrium v2 — Long-Term Plan

Owner: Erik. Old repos `D:\dev\AgentAtrium` and `Z:\repos\redline` are read-only
references until cutover. [Local checks](TESTING.md) and [deployment and release
requirements](tasks/BLOCKERS.md) are tracked separately.

## Working model

- [x] **Reliability follow-up (local branch)**: full workspace and desktop checks
  of lease expiry, delivery replay, review evidence, [usage](tasks/AT-S02.md),
  Autonomy report versions and verification availability (worker stderr retained,
  exit 75 or `ATRIUM_VERIFY_UNAVAILABLE:` classified as infrastructure with
  exponential backoff, and Ops resume preserving a future absolute deadline)
  passed locally (2027-01-01). See
  [targeted checks](TESTING.md#reliability-follow-up). Release and deployment
  require separate approval.

- [x] **Desktop workspaces (local)**: use one project switcher and consistent headers
  across Hub, Design, Brief and Capture. Keep the roster alongside Hub navigation,
  place the current tab summary above its results and preserve filters on return.
  Verify narrow windows, larger text, keyboard navigation and a saved Capture pin.
- [x] **Responsive navigation and Capture (local)**: show module names on wide
  windows, preserve a manual choice, keep board filters together and offer import
  when capture is unavailable. Verify portrait crops and protect unsaved media
  across navigation and account changes. Bind recording controls to the initiating
  window and recording ID. Linux recording checks are listed under P5-05.
- [x] **Desktop account isolation (local)**: bind Capture drafts, queue, REST and
  live subscriptions to the verified account, profile and origin. Check a second
  window during sign-in, offline logout, session rotation and delayed responses.
  Leave drafts without a verified owner untouched and outside automatic upload.
- [x] **Capture task recovery (local)**: use the exact account, task and round on
  replay. Hide deleted tasks and use the persisted creation link to prevent a
  duplicate after the desktop request key expires.
- [x] **Design recovery (local)**: catch a missing managed Designer model at dispatch
  and claim, retain the brief and link the failure to the editable role.
- [x] **Designer deadlines (local)**: save the project or server agent timeout in
  each new plan. Bound the complete session and show the saved limit on failure.
  Keep the original deadline on retry and the separate ceiling on manual renders.
- [x] **Render and rebuild recovery (local)**: admit compatible workers, isolate
  invalid plans, verify the current source, round and command, replay the original
  request safely and refresh the preview after a rebuild.
- [x] **[Design approval and implementation](tasks/Design-previews.md#approve-a-variant) (local)**:
  recheck both revisions and the active round before approval. Preserve the
  original decision and member approval gate. Bind the run to the verified
  publication, suspend on missing files and require fresh review after a change.
- [x] **[Run admission](tasks/AT-S02.md#admission-contention-and-recovery) (local)**:
  recheck prices, limits and authorization under lock. Settle the original
  receipt once and retain reviewed plans when only some children fit. Release
  idle estimates for prerequisites and readmit the original command. Invalidate
  the single-use escalation when its retry loses funding.
- [x] **[Subscription quota](tasks/AT-S13.md#measurement-contract) (local)**:
  preserve valid Go windows independently. Keep missing readings out of phase
  totals and estimates, and check replay through PostgreSQL and the Hub.
- [x] **[Worker presence](tasks/lease-delivery.md#operational-limits) (local)**:
  use the configured heartbeat threshold for scheduling, claims and diagnostics.
  Verify all five command kinds at the cutoff and require a fresh heartbeat
  after a prolonged outage.
- [x] **[Worker delivery](tasks/lease-delivery.md#temporary-delivery-conflicts) (local)**:
  repeat only a confirmed temporary conflict under the same lease. Verify the
  event sequence, single completion and all six preview artifacts after a
  blocked write. Preserve the timeout and cancellation across retries.
- [x] **[Worker updates](tasks/P3.md#p3-09-checkout-syncself-update-policy) (local)**:
  check the original grants through commit, drain command and checkout leases,
  require matching evidence on replay and verify the installed files before
  restart. Test a lost restart reply with the runtime, HTTP and PostgreSQL.
- [x] **Design availability (local)**: check the worker build on registration,
  heartbeat, refresh and claim. Withhold an incompatible manual preview while
  keeping independent static generation available.
- [x] **Worker release delivery (local)**: verify signed files and pinned HTTPS
  downloads, retry a lost acknowledgement with the same attempt and supervise a
  single Linux restart. Check the replacement registration and heartbeat.
- [ ] **Worker deployment**: provision the approved publisher, keys and service.
  Exercise the systemd handoff and check the running replacement and its adapters.
- [ ] **Deployment verification**: check namespace isolation on the intended
  renderer host and verify a preview with the configured Designer provider.
- [x] **[One Design preview](tasks/Design-previews.md) (local)**: recover the
  original Capture notes, allow one authorized claim, pause and require a new
  manager decision before reopening the queue. Check saved previews, role
  restrictions and lost responses with Chrome, HTTP and PostgreSQL.
- [x] **[Waiting work](tasks/AT-S04.md) (local)**: show the current hold,
  scoped prerequisite counts and links. Keep stopped work out of worker alerts.
- [x] **[Windows reviewer](tasks/AT-S15.md) (local)**: verify the independent
  reviewer on a 1 MiB stack and through the pinned CLI with a loopback provider.
- [x] **Review recovery (local)**: surface the required human input, split current
  findings into Backlog and reject stale dialogs. See [AT-S17](tasks/AT-S17.md).
- [x] **[Unconfirmed merge](tasks/AT-S17.md#unknown-merge-outcome) (local)**:
  preserve verification and approval, end a failed run's hold and release the
  agent. Require branch evidence after a lost final lease or timeout. Verify
  agreement between Hub, HTTP, MCP and subsequent recovery on PostgreSQL.
- [x] **[Capture evidence](tasks/Design-capture-context.md) (local)**: retain the
  selected round and proof manifest, check original permissions and command
  limits, and bind review to both the task's inputs and the Design publication.
  Keep the supporting Studio task out of implementation and merge queues.
- [x] **Hub changes under concurrent use (local)**: check project revisions,
  deletion receipts, current membership and account-specific notifications.
  Keep unsaved text during lost access and reject late replies from other views.
- [x] **[Hub reconnect and roster](tasks/P6.md) (local)**: refresh the team
  list, active runs and evidence after lost events. Distinguish released
  assignments and unreadable status. Reject incomplete approval, dependency
  and beta lists. Keep removed tasks out of offline views and late responses.
- [x] **[Deployment controls in the Hub](runbooks/environments.md) (local)**:
  bind the selected tasks and destination to their displayed revisions. Recheck
  review, approvals, configuration and access before publishing a candidate or
  requesting a deployment. Recover a lost beta response, approve production and
  reopen the task through Chrome, HTTP and PostgreSQL with an isolated provider.
- [x] **[Preview retries and receipts](tasks/Design-previews.md#diagnose-before-retrying) (local)**:
  verify the original generation, render and rebuild commands, claim history
  and funding. Check cancellation, replay, delayed settlement and independent
  progress under contention on PostgreSQL.
- [x] **Regression checks (local)**: reconcile distinct same-phase
  [calls](tasks/AT-S02.md), protect the one [escalation](tasks/AT-S05.md) from
  runner summaries and preserve small [preview images](tasks/AT-S06.md).
- [ ] Verify the actual Design study with an operator-approved model, a single
  authorized generation and human selection. Keep the project queue on hold.
- [x] Verify structured review retries and bounded diagnosis through worker HTTP,
  Git and PostgreSQL with scripted model responses.
- [ ] Confirm a consecutive rejection and read-only diagnosis on a live autonomous run.
  The worker can request one diagnosis after a second rejection when reviewer and
  orchestrator use the same configured model. The diagnosis shares the review
  deadline, reservation and usage ledger. Only the builder edits files. Server
  policy can stop a retry, and a single-task selection fixes the attempt ceiling.
- [x] Verify project-specific, pre-dispatch task approval in production (held intake in Backlog with zero attempts).
- [ ] Verify the compact roster, task author, and Approvals tab with the updated Windows client and server.

- [x] Desktop 0.1.2 Windows x64 preview: validate the installer and published checksums.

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
- [x] **P0-03 Dev infrastructure**: loopback PostgreSQL 17 with persistent volume, TCP
  health check, `.env.example` and isolated databases per test. See [P0-03](tasks/P0.md).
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
  clean sync with default branch, conflict abort, dirty tree rejection, cleanup; tested with
  long Windows paths through sync, pinned verification and Design retry cleanup.
- [x] **P2-04 Command runner & process containment**: bounded output/timeouts/process groups,
  env allowlist, PATH/global-tool guards, shell/sandbox abstractions; tests.
- [ ] **P2-05 OpenCode adapter**: session create/prompt/SSE/abort/stats through worker; fake
  server for CI; real WSL smoke; prompt rendering with byte caps and no secrets.
  - [x] Confirm usage, cancellation, interruption and disconnect with OpenCode
    2.5.1 and a loopback provider on isolated Linux. The WSL check is still open.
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
- [x] **P3-09 Checkout sync/self-update policy**: reviewed commits sync to `origin/dev`,
  worker updates require the expected commit, and Ops reports stale builds.
  The managed launcher verifies renderer and dependency files. Operators still
  provision these tools and check their registration. See [P3-09](tasks/P3.md#p3-09-checkout-syncself-update-policy).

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
- [x] **P4-02/03 Studio publication (local)**: validate upload receipts, publish manifest-relative
  paths for both default and custom prefixes, and serve Markdown assets as plain text. Rebuild
  one variant, replay both deliveries and reopen the saved previews with fresh server state.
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
- [x] **P5-02 Visual API + artifact integration**: stream media to private staging,
  authorize downloads, create rounds and optionally generate a thumbnail,
  annotated PNG or [isolated WebM contact sheet](runbooks/visual-decoder.md).
  Check bounded server memory, responsiveness and rollback with PostgreSQL.
- [x] **P5-03 Extension port**: move Redline MV3 extension into `apps/extension`, rebrand to
  Atrium Capture, connect to Atrium API/PAT with origin-scoped permission, preserve overlay
  screenshots/annotations/drafts/offline export.
- [x] **P5-04 Extension recording/video**: tabCapture/offscreen/debugger trace/redaction caps,
  video annotation timeline/contact sheet; tests/e2e in Chromium.
  - [x] Verify two-minute static and moving recordings, offline playback and
    interval navigation, quota failure and 500 MiB storage, export and upload.
  - [ ] Approve the [permission and privacy notice](../apps/extension/PRIVACY.md)
    and test the packaged extension on the intended Chrome and Edge versions.
- [x] **P5-05 Desktop capture module**: Windows and Linux screenshots, annotation
  editor, private versioned drafts, offline queue, verified upload and intake receipts.
  - [x] Linux screen, window and region screenshots via the ScreenCast portal and
    PipeWire. Check exact pixels, one grant per image, cancellation, private draft
    storage and clipboard import without a portal on a disposable KDE Wayland desktop.
  - [x] Linux silent WebM recording with explicit consent and native limits. Check
    stop, cancel, source loss, playback, seek and local draft integrity. Keep
    screenshots available when video plugins are missing. See [Linux Capture](TESTING.md#linux-capture).
  - [x] Play a local video draft, draw at the paused frame and return to it from a saved note.
    Chrome verifies decoded pixels and the overlay after restoring an offline WebM.
  - [x] Recover a lost study creation response from the original draft and open
    the saved variants. Local Chrome and PostgreSQL checks include an approval hold
    on the separate task. Native tests cover restart, expiry and account isolation.
  - [x] Test the Windows recording state machine, picker cancellation, MP4 editor,
    keyboard region selection and hotkey controls on synthetic sources. Check
    the platform adapter against the MSVC target.
  - [ ] Verify `windows-recording` in a [native Windows build](runbooks/windows-capture.md)
    on clean profiles: system picker, H.264, WebView2, tray, hotkey, DPI, draft
    permissions and reconnect. Keep recording disabled by default.
- [x] **P5-06 Visual proof in runs/review**: agent prompt receives annotations; worker uploads
  proof artifacts/events; review UI/API compares original annotations and latest proof; no
  automerge bypass.
  Hub and Studio verify the chosen round, media and access. Timed proof notes
  require a single video with a known duration in that proof round.
- [x] **P5-07 Task intake & handoff UX**: create task from capture, attach capture to existing
  task, notifications/needs-attention, comments/thread, STOP/confirm semantics.
  - [x] Verify separate capture destinations, editable Backlog fields, scoped
    receipt replay after a lost response, plain-text replies and tester access
    in Chromium against the server and PostgreSQL.
  - [x] Check private notifications and matching Board, needs-attention and
    Metrics counts with role and team limits. Keep human decisions separate
    from automatic merge and Design Studio.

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
  Active filters show a count. Each field can be cleared with Escape. Invalid
  priorities or searches show localized explanations and leave other filters active.
  Check an uncertain task or intake submission using the original receipt key.
  The lookup cannot create a task. Preserve team selection across Board and
  Metrics and require reselection of a role that became unavailable.
- [x] **P6-04 Studio UI**: variant compare/preview, viewports/resizer/fullscreen, brief/comment/
  decision panels, annotations/visual proof comparison; keyboard/focus tests.
- [x] **P6-05 Capture UI integration**: desktop capture window + extension pairing/connection,
  upload/draft status.
- [x] **P6-06 Brief shell**: placeholder/initial Brief window integrated with auth/navigation.
- [x] **P6-07 Packaging/release**: Windows installer (NSIS), dev/stable update manifests,
  version/build info and automated signing checks with test keys.
  - [ ] Complete the [Windows clean-profile test](release/desktop.md#6-clean-profile-windows-smoke-checklist-manual-owner-gated)
    and resolve the distribution checks before publishing a new build.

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
  Edits made during a restore or a conflict reload stay in the draft. Only a
  successful restore by this editor advances the draft's base revision.
- [x] **P8-02 Knowledge/visual links**: briefs link to project/role knowledge and captures;
  inspect the linked revision, submit, approve or request changes. Remove stale
  previews on conflict or loss of access. Knowledge approval stays separate.
- [ ] **P8-03 History import/export**: export/import tools from old AgentAtrium Postgres and
  Redline sessions into Atrium domain + artifact store (optional migration; verified counts/
  hashes).
  - [x] [Fixture roundtrip](../scripts/legacy-import/README.md): read isolated
    sources, verify a reviewed plan, dry-run, import archived projects, replay,
    export and verify. Check counts, legacy mappings and stored artifacts.
    Preserve original task states and Redline dates in history. Keep artifact
    references to historical runs separate from executable runs.
  - [ ] Verify actual source schemas, approvals, media and history before cutover.
- [ ] **P8-04 Dogfooding rollout**: switch Atrium development to Atrium v2 loop/workers; parity
  burn-in; fix blockers; keep fallback. Follow the [evidence checklist](runbooks/dogfooding.md).
- [ ] **P8-05 Rebrand & release**: app ids/icons/domains, docs/website, archive old repos,
  mark Redline retired, publish v1/v2 notes.
  - [x] Check [identity](release/identity.md), [web](release/web-notices.md),
    [Rust](release/rust-notices.md) and [asset](release/asset-notices.md)
    inventories locally. Open reviews block publication.
- [x] **P8-06 Mobile thin client design spike**: API compatibility review for iOS/Android later.

### P9 — Parity, multi-team runtime and operational hardening
Full task specs and waves live in `docs/tasks/P9.md`. Wave 1 (safe parallel autonomy):
- [x] **P9-01 Task dependencies & work-scope serialization**
- [x] **P9-02 Supervisor loop safety gates & stopped lifecycle**
- [ ] **[P9-02b No-progress policy](tasks/P9-02b.md)**: off pending an owner
  decision on mode, window, qualifying progress and team scope.
- [x] **P9-03 Checkout sync worker wiring**
- [x] **P9-04 Output language directive**
Wave 2 (teams/routing): [x] P9-05 teams as runtime scope + worker capability routing; [x] P9-05b
worker capacity control plane (no-restart overrides + cleanup); [x] P9-06 autonomy safeguards.
- [x] **P9-05b disk protection**: worker and host space checks, safe Cargo cleanup,
  bounded compiler cache and Ops heartbeat telemetry. See [P9](tasks/P9.md).
  - [x] Isolate the host-pressure tests from local disk usage. Exercise active
    leases, cleanup and recovery on temporary volumes above and below 20% free.
- [ ] Enable the physical host sampler and optional WSL TRIM on a live installation
  after operator approval. Verify fresh telemetry, recovery and existing leases in Ops.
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

### P9 — Original goals and reusable guidance

- [x] **P9-14 Goal acceptance:** preserve the original request, review the plan separately
  and require evidence for every check on the integrated build. Surface service failures and
  repeat verification without spending an implementation attempt.
- [x] **P9-15 Reusable rules:** assess future applicability during planning, preserve the
  original quote, and propose guidance for independent human approval per audience. Include
  approved rules in subsequent prompts alongside default guidelines.
- [ ] **Operational rollout:** configure trusted probes and environments per project before
  upgrading the live server and workers. Verify a real import, loss of access and recovery
  against a dedicated test tenant. See [operator procedure](runbooks/goal-acceptance.md).

### P9 — Design Studio decoupling, AI generation and regression coverage (verified slices)

Acceptance: Design Studio studies are independent of board/backlog tasks, auto-approve their brief
and request deterministic AI generation of 2-3 variants; a human approves one variant to create and
queue one linked implementation task; design branches never automerge; legacy studies with backing
tasks stay readable and hidden from board projections; infrastructure failures/retries, project
isolation, secret redaction and the authoritative activity rail projection (including live SSE
updates) are regression-tested against real PostgreSQL and a fake worker/OpenCode path.

Tasks:
- [x] **P9-08 Decoupled Design Studio study lifecycle**: `task_id = NULL` studies with auto-approved
  brief and automatic generation request; legacy `DesignStudy` tasks preserved and hidden from
  board/task/needs-attention projections; human variant approval creates/queues one linked
  Implementation handoff task idempotently and never enqueues a merge; cancelled/superseded
  auto-generation is not counted as failed; activity rail projection; supervisor generation
  trigger. Verified by `crates/atrium-server/tests/p9_08_design_study_lifecycle.rs`.
- [x] **P9-09 Deterministic AI variant generation**: worker `design.generate` with fake OpenCode and
  real isolated git branch/commit provenance, 2-3 sanitized previews, preview serving, human
  selection, regeneration into a new round, infrastructure-vs-task failure classification and
  retry budget, project isolation, redaction, failed-attempt worktree cleanup and rerunnable
  migrations. Verified by server/worker `tests/p9_09_design_generation.rs`.
- [x] **P9-10 Cross-cutting Design Studio regression coverage & docs**:
  Capture-to-handoff real-Postgres + fake-worker/SSE workflow, live authoritative activity rail
  projection, no board/backlog task before approval, linked implementation task creation/queueing
  without merge, infrastructure failure/retry preserving attempts, project isolation and persisted
  secret-redaction scan across events, audits, captures, studies, variants, generation jobs,
  handoffs, commands, tasks, artifacts, decisions and comments; legacy migration readability and
  hidden backing-task compatibility covered by `p9_08_design_study_lifecycle.rs`; shared
  `ActivityRail` badge live update/accessibility test. Automated coverage (real PostgreSQL + fake
  worker; executed by CI's PostgreSQL workspace job):
  `crates/atrium-server/tests/p9_10_design_studio_e2e.rs` (2 tests), `p9_08` (4 tests),
  server/worker `p9_09_design_generation.rs` (11 + 5 tests, including pre-dispatch cancellation
  preserving the round `source_ref`), and `packages/ui` suite: 7 files, 53 tests, including
  `tests/shell.test.tsx` 15 tests for ActivityRail badge live update/removal/accessibility.
  Desktop Design Studio, Capture→study and activity-rail suites: 9 files, 87 tests:
  `p6_04_studio_api.test.ts` (4), `p6_04_studio_generation.test.tsx` (4),
  `p6_04_studio_decisions.test.tsx` (12), `p6_04_studio_views.test.tsx` (9),
  `p6_04_studio_preview.test.tsx` (12), `p5_05_capture_ui.test.tsx` (16),
  `p6_05_runtime_wiring.test.tsx` (8), `activity-rail.test.tsx` (13),
  `reconcile.test.ts` (9). Desktop runtime-shell live rail-badge wiring is covered by
  `activity-rail.test.tsx` and Capture→study UI wiring by `p6_05_runtime_wiring.test.tsx`
  alongside the server activity/SSE feed and shared `ActivityRail` behavior above.
- [x] **Studio discovery and API (local)**: find failed generations by title and status,
  retry from the detail view, and ignore late pages when the project or filter changes.
  Export the registered study, job, human decision, Brief link and preview routes in OpenAPI.
- [x] **Study creation retries (local)**: replay the same authorized study after a lost
  response from Studio, Brief or Capture. Retain the Studio draft in the current window,
  require confirmation before discarding it, and ignore responses for a previous selection.
- [x] **Studio preview regression (local)**: `test:studio` exercises study creation, a failed
  first draft, human retry, authenticated HTML/CSS previews, comparison, regeneration and round
  history in Chrome against a real worker and PostgreSQL. Only the model response is scripted.
  The sanitizer now consumes the closing delimiter of HTML/SVG declarations so the artifact
  store can identify documents by their bytes.
- [x] **Existing Studio drafts (local)**: start generation explicitly with a non-empty brief,
  create a missing first round once, distinguish paused and restricted loops, and reload
  variants that arrived during the initial read.
- [x] **Designer model (local)**: pin the effective role model at dispatch, require compatible
  workers and check the selection again at claim. Reject unavailable models before prompting
  without charging the project or retrying with a different model.
- [ ] **Studio deployment validation**: verify migrated studies, the packaged renderer,
  active worker capabilities and authorized provider access on the deployment before closing
  the operational task. Keep review and approval human-only.
- [x] **AT-S16 Environment Management**: project-scoped alpha/beta/production/custom environments
  with additive contracts, pure core state machines/guards (alpha auto only for reviewed default
  branch commits after confirmed checkout sync with idempotency; beta immutable candidate
  manifests selecting done tasks/merge commits with conflict/test checks, server-authoritative
  persisted verification/review evidence and transitive merge prerequisites at freeze and
  promotion; production never automatic and only explicit human owner/manager approval of the
  latest current stable beta snapshot with durable distinct-approver thresholds
  (`required_approvals` 1–10) and no provider dispatch below threshold; rollback to previous
  succeeded deployment that supersedes the live deployment only after provider/CI confirms the
  restored commit, so failed rollbacks preserve current state and task visibility, with idempotent
  replay that cannot mutate current state; concurrency/revision/invalid-transition guards;
  current deployment evidence bound to immutable dispatch identity plus the environment's
  configured destination so destination edits clear persisted current evidence, exclude old
  destination deployments from rollback choices and reject direct rollback to them with zero
  provider dispatch while preserving rollback for matching destinations, and complete
  configuration-change auditing records every field's safe before/after values; alpha provider
  `ref` bound to the actual synchronized branch; per-environment and per-deferred-commit alpha auto-deploy savepoint
  isolation with visible failed deployments/timeline/audit on idempotency conflicts or
  recoverable SQL failures, subsequent pending commits progressing, and non-duplicating replay;
  server background reconciliation sweeping active dispatched deployments and draining deferred
  alpha commits unattended, with transient status-observation outages (transport unavailable,
  timeout/rate-limit/5xx) recorded as visible timeline/audit observations that keep the deployment
  active instead of producing false terminal failures; contradictory provider success evidence
  (conflicting status/conclusion/boolean/error fields) fails closed before any succeeded transition
  and latest stable beta selection follows authoritative append-only confirmation event ordering;
  desktop deployment timeline sorts events oldest-first by id and renders transient status
  observations as non-terminal localized notices, and timeline/beta-candidate query failures
  render localized EN/CS error states with retry instead of empty states; non-2xx provider poll
  response statuses are classified through the same transient/terminal observation rules; the
  bounded timeline API returns the newest 500 events (still ascending by id) so recent activity
  beyond 500 total events remains visible),
  PostgreSQL migrations `0057_environments.sql`, append-only
  `0058_environment_production_approvals.sql`,
  `0059_environment_pending_alpha_deployments.sql` (distinct alpha commits retained while active
  and dispatched FIFO after terminal status),
  `0060_environment_manifest_capacity.sql` (candidate manifests and deployment snapshots accept
  large contiguous prefixes; core/contracts candidate validation has no fixed lifetime merge
  history task-count ceiling, with SSE event task attribution bounded for payload safety) and
  `0061_environment_pending_alpha_sequence.sql` (monotonic queue sequence for deterministic FIFO
  alpha draining) and `0062_environment_policy_lane_guards.sql` (approval policy production-only
  DB invariant) and
  `0063_environment_production_immutability_and_dispatch_claims.sql` (database trigger forbidding
  any production kind reclassification plus autonomously committed provider dispatch claims for
  replay-safe fail-closed dispatch across transaction/commit failures) and
  `0064_environment_secret_bindings.sql` (owner/admin-authorized project + provider + secret_ref +
  destination bindings) and
  `0065_environment_candidate_composition.sql` (deterministic composition request digest +
  exact composed commit SHA/tree SHA/immutable artifact digest/provider persisted on candidates) and
  `0066_environment_production_approval_replay.sql` (production approval request replay key per
  distinct approver);
  published migrations through `0056_project_loop_configuration_pause.sql` retain their
  checksums; real PostgreSQL tests cover fresh installation and the upgrade from `0056`),
  provider-delegated candidate composition/tests over the actual selected base/head source
  commits before freeze (composition conflicts/failed tests/source mismatches/missing identity/
  unproven baseline/unverified ancestry rejected before candidate/deployment persistence or
  deployment dispatch; baseline is the proven persisted project baseline or selected predecessor
  commit and provider reports must echo it plus verified ancestor evidence; beta promotion,
  production approval/rollback and task summaries all use the frozen composed identity, verified
  ancestry and selected contents; task environment membership follows verified commit ancestry
  from persisted merge evidence and fails closed when ancestry evidence is missing or tampered), project-scoped audited HTTP API + RBAC
  (scoped project PATs, interactive production operators, worker tokens denied), isolated provider
  adapter with fake + signed Gitea Actions/Watchtower-like fixture where success requires exact
  commit/tag confirmation bound to the exact dispatched provider handle/run and secrets never
  persist (provider config whitelist/URL validation, sanitized provider-returned run URLs,
  namespaced secret resolver, owner-authorized `environment_secret_bindings` enforced at
  environment create/update and before every provider dispatch/refresh/cancel (owner/admin-only
  binding management, cross-project and destination isolation, fail-closed revocation), isolated
  test registry, beta candidate selection resolves persisted run base-commit prerequisites so
  dependent predecessors must be included (rejected before dispatch) while independent later tasks
  can be selected without unrelated earlier tasks, with legacy/unknown bases failing closed and no
  lifetime merge-history ceiling, alpha immediate and deferred dispatch
  fail closed unless the exact checkout-sync task/run has persisted done-task merge evidence,
  passing verification and latest approved review (missing/rejected review never dispatches),
  production eligibility bound to the
  deployment snapshot's original `environment_kind = "beta"` so reclassifying a previously
  deployed custom environment can never establish production eligibility, rollback snapshots
  preserve the target deployment's original `environment_kind` provenance (so rollback cannot
  launder custom/alpha deployments into stable beta), candidate requests fail
  closed on unverified facts or missing transitive predecessors, dispatch
  run correlation required and dispatch persistence
  failure recovered to a durable failed deployment without duplicate triggers), approval-pending
  production refresh closed (409 for every queued pre-dispatch row regardless of mutable snapshot
  flags/thresholds, no provider poll), production kind immutable across reclassification in both
  directions via pure core guard, service conflict and migration 0063 database trigger (no
  custom/beta/alpha environment can become production with or without deployment history and
  production cannot be downgraded), approval policy explicitly disallowed outside production in
  core/contracts/service + migration 0062 + desktop form (including contract PATCH kind/policy
  pair validation and service required-approvals validation) so unsupported approval gates never
  silently behave as manual deployment, provider dispatch claims committed before external
  triggers so transaction/commit failures fail closed without duplicate provider requests, alpha
  auto-dispatch and pending drain bound to the actual synchronized checkout-sync branch/ref equal
  to the project non-protected default branch and environment target branch, rollback
  re-authorizing inside the locked environment transaction so a
  concurrent kind reclassification cannot bypass production approval/human-session requirements,
  provider poll/cancel binding credentials and signed requests to the exact dispatched destination
  (immutable dispatch-identity handle snapshot rejects rewritten destinations even when mutable
  config matches; config changes/tampered handles fail closed; Debug output redacts credential
  headers), cancellation terminalizing only on a provider-confirmed report (pending/queued cancel
  responses return `409 conflict`, negative/error responses, contradictory status fields and
  mismatched provider run/deployment/commit/tag/image identities fail closed, and none marks the
  deployment `cancelled` or drains pending alpha commits), with
  distinct alpha pending commits drained FIFO before newer syncs, configuration changes invalidating pending
  multi-approval production requests, frozen production confirmation targets validated against the
  immutable snapshot plus frozen destination environment revision in desktop confirmations, fresh
  approvals after cancellation without an explicit idempotency key, production replay identity
  bound to the immutable beta deployment id with explicit-key and implicit-key retry-lineage
  replay checked before active/stale guards and the frozen destination revision check (including
  per-approver multi-approval replay keys, original frozen revision after success, mixed
  explicit-first/no-key-later multi-approval replay after success, and repeated requests after a
  successful implicit-key retry replaying that retry), and failed/cancelled/
  rolled-back implicit-key retries creating fresh deployments,
  failed/cancelled rollback attempts retryable for the same target, live-vs-latest environment list
  state, provider confirmation bound to the append-only dispatch run/image record, and candidate
  task membership bound to the actual confirmed candidate head commit, SSH
  `ssh://user@host:port/path` URL validation fix with
  regression tests, checkout-sync needs-attention visibility forcing task deployment summaries to
  not present tasks as deployed, task attribution bound to persisted merge evidence across manual
  triggers/checkout sync/candidate manifests, current-snapshot task deployment visibility across
  superseding deployments and rollback lineage, environment deployment events carrying
  `task_id`/`task_ids` for SSE task-summary reconciliation, desktop Hub "Environments / Prostředí" tab
  (list/add/edit with Gitea and generic webhook status/cancel/image configuration/beta
  picker paginating done tasks beyond the first 100/production confirmation/rollback/SSE), and
  runbook `docs/runbooks/environments.md`.
  Verified by core/contract/provider tests and `at_s16_environments_http.rs` +
  `at-s16-environments.test.tsx` suites (real PostgreSQL + isolated provider; no live
  deployment).

### Protected delivery

- [x] **Direct alpha delivery (local)**: save the pending request with the
  checkout, dispatch in order after commit and resume after contention or
  restart. Show waiting work and unresolved provider requests in the Hub.
  Keep the live version tied to its confirmed history through rollback.
- [x] **Checkout history (local)**: migration 0100 checks the original request,
  claim, retry, PR, merge and completion records through worker replay, delivery
  and independent acceptance. Verify fresh installation and upgrade from 0088.
  Stop automatic recovery when an issued lease has lost its supporting evidence.
- [x] **Maintenance during delivery (local)**: count active Git and observation
  leases, hold new claims and automatic provider work, allow authorized results
  to finish and resume pending alpha commits in order. Verify worker drain,
  revocation and concurrent writes through Ops and PostgreSQL. Reconfirm a
  maintenance action if another operator replaced the window.
- [x] **Local integration for AT-S16.1 and AT-S16.2**: exercise the worker,
  local Git and SSH, loopback HTTP and real PostgreSQL. Verify the merged
  history, push workflow, publish job, signed digests and independent
  readiness with disposable fixtures. No live project was enabled.
- [ ] **[AT-S16.1](tasks/AT-S16.1.md)** — verify owner-scoped Gitea PR publication,
  exact reviewed history and remote ancestry in independent review. Resolve
  the outstanding escalation through the owner's normal approval process.
- [ ] **[AT-S16.2](tasks/AT-S16.2.md)** — observe the existing post-merge push workflow;
  require the exact publication, signed registry and runtime digests, and independent
  alpha readiness. Verify Git ancestry through service acceptance. Local fixtures
  cover the read-only path; independent review and the owner’s evidence source are pending.
- [ ] **AT-S16.3** — explicit owner authorization, version and permission checks,
  then prove the first automatic delivery in the approved project. Preserve
  historical jobs, manual beta promotion and protected production.

## Local worker integration

- [x] **AT-S14 worker sign-in (local)**: renew a persistent ChatGPT connection, show
  owner-only worker alerts, and exercise device verification, restart and retry with
  a simulated issuer. Preserve the paused queue and blocked task. See [AT-S14](tasks/AT-S14.md).
- [ ] **AT-S14 live check**: after an approved rollout, have the owner verify the worker
  from the desktop and confirm an independent review on the selected model.
- [x] **Desktop updates (local)**: check from Settings or the tray in Czech and English.
  Exercise signed discovery and cancellation through native IPC, protect hidden windows,
  drafts and active transfers. Build a test-signed Windows x64 NSIS package and verify its
  channel manifest, installer and checksums without installing it. See [desktop release](release/desktop.md).
- [x] **Linux x86_64 desktop updates (local)**: build a native ELF, check a
  separate signed channel at Hub startup, and exercise consent, same-PID
  restart and recovery with a disposable installation and test key.
- [x] **Linux release check, [0.1.8](release/0.1.8.md)**: verified the signed
  manifest and binary, the workstation upgrade, sign-in and profile preservation.
  The Windows channel stayed on 0.1.6.
- [x] **Restart protection (local)**: preserve model defaults across Settings tabs, veto
  restart with pending inline edits or a missing reply, and block deep links while frozen.
- [x] **Incomplete updates (local)**: recover a lost install reply using the native result
  for that window and offer. Keep the editor locked during handoff. Protect Brief creation,
  feedback, links, conversions and diagram labels across navigation and restart checks.
- [x] **Settings theme picker (local)**: verify pointer hits, keyboard selection and
  persisted appearance after reloading in Chrome. See [the regression record](tasks/theme-picker.md).
- [x] **Workstation preflight (local)**: verify a published release by exact tag, version and
  SHA-256 from both a mixed cache and the GitHub download. Refuse an in-use desktop.
- [ ] **Operational rollout**: provision the approved signing key and HTTPS endpoints, run
  the clean-profile upgrade, and verify the installed and running version on the workstation
  after each approved release. The local test key cannot be used for distribution.
- [x] **Capture discussion (local)**: restore private threads, send the selected image
  with permitted context, and include only manually reviewed documentation in task
  intake. Exercise cancellation, scope changes, budgets and recovery on PostgreSQL;
  verify the desktop, extension and isolated OpenCode process with synthetic images.
  See [Capture discussion](CAPTURE_DISCUSSION.md). A live provider remains opt-in.
- [x] **Backlog (local)**: separate saved tasks from Queued. Verify an active supervisor
  leaves saved submissions untouched, the designated approver can admit them, and both
  languages support saving, reloading, filtering and queueing. Retain the combined view
  for older servers. Check partial shell metadata, reject mismatched HTTP responses
  and preserve one banner when switching projects. See [P3-03](tasks/P3.md) and
  [P6-03](tasks/P6.md).
- [x] **Board terminology (local)**: show Blocked / Blokované for blocked cards, preserve the
  `failed` filter, distinguish retryable work and keep the Needs attention view separate.
- [x] **AT-S12 dispatch (local)**: validate prescribed implementation and reviewer models before
  claim, persist the exact selected model and team, and scope availability warnings to permitted teams.
- [x] **Roster and project totals (local)**: open bootstrap and user-created agents from the
  MCP roster. Include standalone Studio work and private Capture charges in project totals,
  and scope role capacity, queue counts and costs to the selected team.
- [x] **Team access (local)**: check the current task team and historical agent and reviewer
  assignments in REST, MCP, metrics and worker operations. Recheck locked resources on writes,
  protect hidden task links, and restrict checkout and deletion jobs to project-wide workers.
- [x] **Stop run (local)**: stop the selected run at the displayed revision, retain evidence and
  spending, and block the task for explicit requeue. Preserve a newer attempt. Refuse cancellation
  once a worker has started the merge, including recovery after a lost lease.
- [x] **Prepared task verification (local)**: [admit one local commit](tasks/verify-existing.md)
  atomically with a restricted resume. Verify and review without a builder, require human
  approval, and check both Git heads, the target and the project check through merge and recovery.
- [x] **Lost verification lease (local)**: only the original executor can release its clean
  checkout after the verifier has exited and any reviewer runtime has confirmed shutdown.
  Keep the branch and both commits. Preserve modified, locked and replaced checkouts.
  Let a replacement on the same worker wait for cleanup even when heartbeat reports
  cancellation first. Return reviewer usage even if the lease expires while normal
  cleanup is already waiting for a Git lock. Keep both guards until that job finishes.
- [x] **Reviewer authorization (local)**: distinguish reservation denial, infrastructure outage,
  lease loss and revocation. Honor server backoff even on cancelled usage reports.
- [x] **Single-task repair (local, scripted models)**: verify a correction after feedback and
  stop after two identical rejections. Exercise the worker, server and Git without a remote.
- [x] **Upgrade of queued tasks (local)**: migrate a paused queue from version 45, adopt one
  lower-priority child and preserve the other 23 commands. Verify that only the approved merge
  closes the child and its parent. Check missing model handling and pre-session accounting.
- [x] **Review evidence (local)**: check long Windows checkout paths, compact diffs with oversized
  context, complete evidence boundaries and the actual check output sent to the reviewer.
- [x] **Worker tools (local)**: run isolated Rust and Node tests as non-root with clean homes and
  verify the optional Linux image can build and test an Atrium checkout.
- [ ] **Live pilot**: reconcile the worker repository, obtain deployment and run approval,
  then observe one selected task, its actual cost, review evidence and the automatic pause.
- [x] **AT-S15**: verify version-pinned programmer guards, parser and hook tests,
  isolated replay, authenticated decisions and PostgreSQL event deduplication. See
  [the experiment](tasks/AT-S15.md). Guards are disabled by default.
- [x] **OpenCode V2 roles**: test a clean installation, explicitly named profiles and
  missing profiles, including a stalled final catalog read. Exercise the implementation
  and the separate review session with real OpenCode processes and an isolated scripted provider.
- [ ] Rebuild and verify the combined Linux worker image with its static renderer and
  plugin before operational rollout. Real-provider cost and quality remain unmeasured.

## Cross-cutting workstreams (run throughout)

- Security: threat model, dependency/secret scanning, authz matrix, sandbox/containment tests.
- Reliability: crash/restart recovery, idempotency, database backup/restore, failure-injection
  tests.
- UX/brand: Atrium identity, desktop design system, EN/CS localization, accessibility.
- Performance: worker throughput, queue latency, artifact upload/streaming, UI responsiveness.
- Documentation: ADR updates, task specs, runbooks, testing inventory.
