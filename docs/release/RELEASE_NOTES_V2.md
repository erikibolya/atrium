# Atrium v2 release notes (draft — owner-approved publication required)

Status: **draft, not published.** No `main` update, tag, release artifact, release-channel
publication or old-repository archive has been performed by this draft. Release/tag/archive/main
approval, signing keys/channels and the clean-profile smoke are owner-gated (see
[`docs/cutover/CUTOVER.md`](../cutover/CUTOVER.md) §10 and
[`docs/release/desktop.md`](desktop.md)). This draft records what is in the
repository tree honestly, including parity status and known blockers; update it after final CI and
owner evidence before publication.

Product: **Atrium** — self-hosted operations floor for autonomous AI agents. Sub-brands: **Atrium
Design** (human-only visual design review), **Atrium Capture** (browser extension + desktop
screenshot/video annotation), **Atrium Brief** (authoring), **Atrium Ops** (technical admin
dashboard). Atrium replaces AgentAtrium and Redline. License: MIT (`LICENSE`); historical
attribution/notices for the predecessor projects are preserved.

## 1. Highlights

- **Rust control plane:** `atrium-server` (Axum/Tokio/SQLx/Postgres 17) is the single durable
  authority for auth, projects, tasks/goals, queue/leases, runs, realtime events, artifacts, Ops
  and audit; `atrium-worker` is a disposable executor; `atrium-renderer` runs versioned generic
  renderer adapters; `atrium-cli` covers operator/contracts/ops tooling.
- **Complete auth/ACL foundation:** accounts, sessions + CSRF (HttpOnly/Secure/SameSite cookies,
  rotation, idle/absolute expiry), scoped PATs with project allowlists/read-only/expiry/rotation,
  worker-only agent tokens, invites/reset, rate limits, audit, project roles (owner/admin/manager/
  member/viewer/tester), 401/403/404 policy and project isolation.
- **Deterministic task loop:** Backlog → Ready → Running → Review → Done/Blocked/Cancelled, goals
  as parent tasks with derived child status, dependency/work-scope ordering, transactional queue
  with SKIP LOCKED + leases, one worktree per run (clean sync/conflict untouched), verify + reviewer
  gate, human vs full-autonomy merge policy (`main` never merged automatically), new-signature
  review rejection auto-return, repeated-failure gate, separate infrastructure-failure budget and
  shared failure classifier. Supervisor loop is deterministic (fair-share scheduling, pause/
  resume/drain, deploy drain, budgets, boosts, self-update policy).
- **Knowledge, budgets, audits, metrics, MCP:** Proposed/Active knowledge lifecycle with citations,
  caps, secret scanning, human approval and the trusted four-document auto-curator; project/daily/
  task budgets and cost ledger; read-only audit/remediation reports; metrics read models; hosted
  MCP endpoint with 10 strict-schema tools (proposal-only where required).
- **Atrium Design (human-only):** Design Studio studies/rounds/variants/render jobs/comments/
  decisions/handoff, generic renderer adapter protocol v1 with `static-html`, `playwright-web` and
  `blazor-static` adapters, sandboxed preview/render serving with CSP/rebuild recovery, no automerge
  of design branches.
- **Atrium Capture + visual proof:** shared capture/annotation schema v1 (normalized coordinates,
  rectangles/ellipses/arrows/freehand/pins, video timecodes, trace v1), bounded multipart uploads
  with MIME/size caps and trace scrubbing, capture→task/attach intake, comments, notifications,
  needs-attention, STOP/confirm semantics, worker proof uploads and visual proof comparison
  (evidence only, never an automerge bypass). MV3 extension ported with overlay/annotation/drafts/
  offline export and recording/video/trace features; desktop capture module with drafts/queue.
- **Atrium Desktop (Tauri v2 + React/TS/Vite/Tailwind 4/shadcn/Radix/Lucide):** multi-window
  shell, tray, deep links, OS keyring/DPAPI credential storage, Hub/Board, theme/preferences sync
  (Atrium Dark default, Light, Brand teal seed `#14B8A6`/`#0F766E`, High Contrast, custom themes),
  EN/CS i18n, Studio UI, Capture UI/pairing, Brief shell placeholder, version/build info and
  fail-closed signed updater verification/channel tooling (NSIS per-user packaging).
- **Atrium Ops (admin web):** redacted structured logs/alerts/metrics/health/version snapshots,
  worker/queue/run/storage read models, admin-only auth and token/session/worker management,
  audited pause/resume/drain loops, stuck-run recover/retry, worker/token/session revocation, backup
  verification/restore-drill plan.
- **Backup/restore and migration tooling:** `atrium-cli ops backup create|verify|restore-drill`
  with content-addressed hash verification and disposable-DB drill; deploy-drain and owner live
  restore checklist (`docs/runbooks/backup-restore.md`); standalone dependency-free Node 24 legacy
  import converter for sanitized AgentAtrium/Redline exports with deterministic ids/dedupe keys,
  strict validation, secret/host-path redaction, artifact hashing and verify/tamper detection
  ([`docs/cutover/LEGACY_IMPORT.md`](../cutover/LEGACY_IMPORT.md)).

## 2. Changelog (by phase, conventional summary)

- **P0 foundations:** Rust workspace/crates, contracts + generated `docs/api` schemas, Postgres
  migrations, auth/redaction/audit primitives, design tokens/themes/no-raw-color lint, task specs.
- **P1 control plane:** auth/sessions/CSRF/rate limits, accounts/invites/resets, projects/
  memberships/roles/agents, PAT/agent tokens + policy middleware, error envelope/audit, task/run
  domain state machines and contracts.
- **P2 runtime:** queue/leases/runtime + events, worker protocol/runtime, worktree service,
  OpenCode adapter (fake-server tests), process runner/sandbox primitives, runs/review/retry gate,
  task/run/loop/artifact HTTP API + SSE + CLI.
- **P3 intelligence/budgets/ops backend:** feedback/retry/unblock/split, deterministic board
  projection, budgets/spend ledger/boosts, knowledge lifecycle/curator/prompt slice, supervisor
  loop + deploy drain, audit tasks/remediation, hosted MCP, metrics, self-update/checkout-sync.
- **P4 artifacts/design:** verified content-addressed artifact store (quotas/retention/GC/backup
  verify), renderer protocol/orchestrator/sandbox plans, `static-html`/`playwright-web`/
  `blazor-static` adapters, Design Studio API/worker bridge, preview/CSP serving + rebuild recovery.
- **P5 visual intake/proof:** visual capture/round/annotation domain/API/uploads/trace scrubbing,
  extension port/recording/video/trace, desktop capture module, visual proof worker/server/UI,
  task intake/comments/notifications/needs-attention/STOP/confirm.
- **P6 desktop/Ops packaging:** Tauri shell/tray/windows/deep links/keyring/realtime/notifications,
  Hub/Board UI, theme preferences sync, Studio UI, Capture UI/pairing, Brief shell placeholder,
  Ops web UI/observability/actions, backup/restore tooling, packaging/version/updater verification
  and release workflow config (owner signing/publishing still gated).
- **P8 docs/tooling (this wave):** cutover/rollback owner runbook, release notes draft, mobile thin
  client API compatibility spike, standalone legacy import converter + synthetic fixture tests +
  runbook. Brief/links and server-side Rust import/export/dogfooding are tracked separately; see §3.

## 3. Parity and migration from AgentAtrium v1 / Redline

Authoritative inventory: [`docs/FEATURE_INVENTORY.md`](../FEATURE_INVENTORY.md). Summary of
disposition and current status (see [`docs/cutover/CUTOVER.md`](../cutover/CUTOVER.md) §2.4 for
the detailed evidence/gates table):

- **Carried forward / reimplemented:** projects/roles/agents/capacities/boosts; auth/ACL/PATs/
  agent tokens/invites/reset/audit; task lifecycle/board/goals; orchestrator split; deterministic
  supervisor loop, failure gates, queue/leases/workers/worktrees/self-update; verify/review gate;
  run evidence; budgets/boosts; knowledge lifecycle/citations/auto-curator; audits/remediation;
  MCP; Design Studio/rendering; visual capture/annotation/rounds/proof/handoff STOP-confirm;
  metrics; deployment drain/backup; desktop suite; localization EN/CS; Atrium Capture extension.
- **Retired / not carried forward (per inventory):** AgentAtrium Blazor UI as the primary
  developer/product UI (kept temporarily as fallback/ops until archive); AgentAtrium .NET server/
  core/worker/EF migrations (replaced by Rust/Postgres); Redline standalone server, MCP surface,
  file-session store, Python legacy server, separate agent tray/bridge process and separate desktop
  product brand; Redline auto-merge/handoff integration as a separate service. Optional pixel
  office is optional later, not required parity.
- **Migration path:** old history/artifacts can be exported in a sanitized form and converted to an
  Atrium import bundle ([`docs/cutover/LEGACY_IMPORT.md`](../cutover/LEGACY_IMPORT.md)):
  projects, accounts mapped to existing
  Atrium accounts (no credentials/password hashes; unmapped users disabled), least-privilege
  memberships, tasks/goals/dependencies/status normalized without auto-queuing historical work,
  runs/events/evidence redacted and bounded, knowledge defaulting to **Proposed** (explicit
  owner-approved activation option recorded), design studies mapped where compatible, Redline
  sessions mapped to visual tasks + captures + intake rounds + normalized annotations + artifacts
  (content-addressed, deduped, hash-verified). The converter has no direct DB/network access; live
  old-DB extraction and server-side P8-03 import/export remain owner-run/separate work.
- **Archive/retirement:** old `D:\dev\AgentAtrium` and `Z:\repos\redline` stay read-only
  references until parity/import/burn-in evidence and explicit owner approval; then owner runs the
  secret scan and marks them read-only/archived and Redline retired (checklist in
  `docs/cutover/CUTOVER.md` §6). No repo was archived by this release draft.
- **Deferred/not in this draft's verified scope:** Atrium Brief authoring canvas/conversion and
  brief knowledge/visual links (P8-01/P8-02 owners), server-side Rust P8-03 import/export/CLI live
  migration, P8-04 dogfooding burn-in evidence, mobile app implementation (P8-06 is a docs spike
  only; see [`docs/mobile/MOBILE_SPIKE.md`](../mobile/MOBILE_SPIKE.md)), external AI providers
  beyond OpenCode config, public marketplace/payments, native iOS/Android clients, real-time
  multi-user annotation co-editing, SSO/enterprise federation. Project overview/contracts/plan/
  testing links: [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md), [`docs/ADR.md`](../ADR.md),
  [`docs/PLAN.md`](../PLAN.md), [`docs/TESTING.md`](../TESTING.md),
  [`docs/SECURITY.md`](../SECURITY.md).

## 4. Known limitations and blockers (honest)

These are not waived or hidden; record each as owner-gated/blocked until evidence exists:

- **Live WSL real OpenCode smoke — blocked/pending owner environment.** CI/fake-runtime coverage is
  authoritative for the adapter/protocol, but real OpenCode in WSL/Linux + toolchains has not been
  proven in this environment (`deploy/wsl/SMOKE_RUNBOOK.md` / `SMOKE_EVIDENCE.md` record blocked
  state; do not claim production dogfooding complete).
- **Real Windows screen capture smoke — owner-gated/manual.** Tauri capture module tests exist,
  but real hotkey/region/screen/video capture on a Windows desktop profile must be manually smoked;
  no native OS dialogs/Explorer automation.
- **Playwright browser/CI provisioning — blocked/pending.** `playwright-web` adapter and preview
  rendering need headless Chromium/Playwright installed in worker/CI; browser provisioning and
  real renderer smoke are not provisioned here. Do not claim browser-rendered previews verified.
- **Real bubblewrap/Docker containment — blocked/pending environment.** Sandbox plans/process
  runner tests and protocol validation exist; real bwrap user-namespace and Docker containment
  limits/network isolation must be verified on the target Linux/WSL host before treating untrusted
  projects as multi-tenant isolated. Process mode is dev-only, not a security boundary.
- **Signing key ceremony, release channels and clean-profile smoke — owner-gated.** No production
  minisign key exists in the repo; committed updater config fails closed (`pubkey: ""`, empty
  endpoints), channel templates are placeholders (`.example`). Owner must generate keys, set CI
  secrets/variables, host HTTPS `latest.json`/artifacts, publish signed builds, and execute the
  clean-profile Windows install/update/rejection/rollback smoke in
  [`docs/release/desktop.md`](desktop.md) §6.
  Windows Authenticode is not configured (SmartScreen may warn).
- **Derived media jobs — blocked/pending.** Thumbnail/annotated image/contact-sheet/video-frame
  derivation returns honest `derivation_not_configured`; no fake derived artifacts are produced.
  Visual capture/proof review works with source media/annotations, but derived evidence needs a
  configured worker media pipeline follow-up.
- **Extension Playwright e2e — blocked/pending.** Extension unit/security/build tests exist, but
  browser e2e loading the unpacked extension and driving overlay/recording/submit against a server
  has not run/needs Playwright provisioning; manual Chrome/Edge smoke remains owner-gated.
- **Brief (P8-01/P8-02) and P8-03 Rust server/CLI import/export/P8-04 burn-in** were tracked by
  other owners and not claimed verified in this draft; re-check `docs/PLAN.md`/CI before release.
- **Live legacy database migration** is not performed by the Node converter (sanitized exports
  only) and is not claimed; server import/export tests/evidence and owner migration window are
  required. Binary visual media/PDF are hash-verified but not scanned for embedded secrets/PII.
- **Brand/domain/trademark final approval — owner-gated.** Current desktop/extension icons are
  placeholders until owner-approved final brand assets replace them and `check.mjs` passes. Final
  verification of `dev.erikibolya.atrium`/domain/trademark is required before public release;
  changing the identifier resets installer/updater identity, WebView2 data directories and keyring
  targets (migration note required).
- **Platform scope:** desktop packaging is Windows NSIS only; MSI/Linux/macOS desktop packaging is
  out of scope. First NSIS bundle needs network to populate Tauri's local cache.
- **Operational gates pending evidence:** P7 live restore drill on host (owner-approved only; CLI
  exits `7` if `pg_dump`/`pg_restore` unavailable), Ops/metrics verification in real deployment,
  and final dependency/secret scans/CI green on the exact release commit. Check `docs/TESTING.md`
  and `docs/PROGRESS.md` notes for environment-dependent gates.

## 5. Upgrade, signing and release checklist

- **Upgrade/migration:** keep backups/verify/restore drill before any upgrade; follow
  [`docs/runbooks/backup-restore.md`](../runbooks/backup-restore.md) deploy-drain/backup/restore
  sequence. Desktop updates verify
  signed channel manifest/hash/commit/version; `allowDowngrades: false` — rollback is dev-channel
  manifest restore or stable roll forward/new higher-version build or owner-provided previous signed
  installer ([`docs/release/desktop.md`](desktop.md) §7). Never disable signature/hash checks to
  roll back.
- **Signing:** owner ceremony and channel setup in `docs/release/desktop.md` §4–§5; private keys
  and passwords only in owner secret store/GitHub Actions `desktop-release` environment secrets;
  public key in owner-approved repo variable; release host serves immutable artifacts + `latest.json`
  over HTTPS. No secrets in repo/docs/reports/backups.
- **Owner-gated identity/brand:** confirm domain/trademark/app id and final icons/assets, update
  `apps/desktop/src-tauri/tauri.conf.json`/icons and `apps/extension/icons` only with owner approval;
  re-run `node scripts/desktop-release/check.mjs` and release-script tests.
- **Release gate checklist for `main`/tag/release (owner explicit yes required):**
  - [ ] CI green on `dev` for the release commit (Rust fmt/clippy/tests with Postgres 17, contracts
        check, tokens/annotations/extension/desktop tests, legacy-import Node tests, docs link/
        format checks, secret/dependency scans).
  - [ ] Version consistency (`scripts/desktop-release/version.mjs check`), build commit/channel
        metadata injected, updater manifest/signatures/checksums verified with `manifest.mjs verify`.
  - [ ] Owner-approved final app identifier/icons/brand/domain/trademark verified; consistency/
        asset/no-raw-color/license/notice checks pass.
  - [ ] Signed artifacts built by manual workflow; `latest.json` + `SHA256SUMS.txt` + SHA-256
        evidence attached to release notes without secrets; clean-profile Windows smoke recorded.
  - [ ] Owner explicit yes for `main` update/tag/release publication; apply branch protection/
        review; never force-push/no secrets committed; release notes updated from known limitations.
  - [ ] Old repo secret scan + owner approval executed before any archive; archive evidence
        recorded in handoff (never done by an agent autonomously).
