# Atrium v2 cutover runbook (P8-05, owner-run)

Status: **owner-run checklist and runbook delivered; cutover itself has not been executed.**
Nothing in this document authorizes an autonomous archive, tag, release, live restore, container
or host/WSL change. Every irreversible or live-host action requires the human owner's explicit
approval recorded in §10. Old repositories `D:\dev\AgentAtrium` and `Z:\repos\redline` and the
old `agentatrium-db` container stay read-only references until then (ADR-010).

As of 2026-12-16 the `dev` working tree contains P1–P3 verified commits and P4–P7 wave D/E
implementations tracked in `docs/PROGRESS.md`; P8-01/P8-02 (Brief/links), P8-03 server/CLI
import/export, P8-04 dogfooding burn-in and P8-05 owner approvals were still being integrated
when this runbook was written. Re-check `docs/PLAN.md` checkboxes, `git status`, the latest CI run
on `dev` and the evidence links in §3.5 before using this checklist; never mark a box complete on
documentation alone.

Related documents: [`docs/FEATURE_INVENTORY.md`](../FEATURE_INVENTORY.md) (parity source of
truth), [`docs/PLAN.md`](../PLAN.md) P8, [`docs/tasks/P8.md`](../tasks/P8.md)
(P8-03/P8-04/P8-05/P8-06 acceptance), [`docs/release/RELEASE_NOTES_V2.md`](../release/RELEASE_NOTES_V2.md)
(draft release notes), [`docs/release/desktop.md`](../release/desktop.md) (P6-07
packaging/signing/updates), [`docs/cutover/LEGACY_IMPORT.md`](LEGACY_IMPORT.md) (P8-03 Node
converter), [`docs/runbooks/backup-restore.md`](../runbooks/backup-restore.md) (P7-03
backup/verify/restore-drill/deploy-drain),
[`deploy/backup/restore-live-checklist.md`](../../deploy/backup/restore-live-checklist.md) (owner
live restore), [`docs/SECURITY.md`](../SECURITY.md) §5/§6 P8,
[`docs/ADR.md`](../ADR.md) ADR-008/ADR-010.

## 1. Scope and ownership

- **What cutover means:** Atrium v2 (server + workers in WSL/Linux + Postgres 17 + artifact store
  + Atrium Desktop + Atrium Capture extension + Atrium Ops) becomes the working system; old
  AgentAtrium/Redline are read-only fallback until parity/burn-in evidence and owner approval, then
  archived/retired.
- **Who executes:** the human owner performs every live host step (backup location, migration
  window, DNS/TLS/reverse proxy, secrets/key ceremony, signed build, archive/tag/release, live
  import/restore). Agents may only prepare docs, run local dry-runs/tests against disposable
  targets and collect counts/hashes without secrets or host changes.
- **Never during cutover automation:** modify old repos or `agentatrium-db`; run
  `docker compose down -v`; drop live databases; change Windows registry/PATH/Event Log, WSL
  config, mapped drives, scheduled tasks, host containers or reverse-proxy config without explicit
  owner action; commit/upload secrets, backups, tokens, keys or private exports.
- **Fallback principle:** do not archive, delete or rewrite history of old AgentAtrium/Redline
  until the switch, parity verification, import verification (including artifacts hashes) and
  burn-in criteria are met and the owner says yes. Keep a tested rollback path throughout.

## 2. Pre-cutover checklist

### 2.1 CI, contracts and local verification gates

- [ ] CI on `dev` is green for the integration commit being cut over: Rust fmt/clippy/tests
      (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace --all-targets` with Postgres 17 service), `atrium-cli contracts
      check`, tokens/annotations tests, extension tests/build, desktop React/Vite/Tauri tests and
      build check. Current CI workflow is `.github/workflows/ci.yml`; ensure the Node 24
      legacy-import tests and docs link/format checks are wired in by the orchestrator/CI owner
      (this P8-05/P8-03 docs/script work does not edit root workflows).
- [ ] `atrium-cli contracts check` regenerated `docs/api/*.json` / `schemas/mcp-tools.json` if
      additive P4–P7 routes/events changed; committed OpenAPI baseline was 58 paths before wave
      D/E integration — do not cut over with stale schema artifacts.
- [ ] Targeted verification for touched areas per `docs/TESTING.md`; all P8 security gates in
      `docs/SECURITY.md` §6 pass: secret redaction, project isolation, token scopes/CSRF, upload
      caps, sandbox containment, no secrets in logs/reports, no host config writes.
- [ ] Docs checks pass: markdown links in changed docs resolve; no secrets/private keys/real
      tokens or absolute host paths in docs/fixtures (fixtures use clearly fake values only).
- [ ] Node 24 legacy converter tests pass:
      `export PATH="/d/dev/Atrium/.tools/win-x64/node:$PATH" && node --test scripts/legacy-import/tests/legacy-import.test.mjs`.
- [ ] Desktop release checks pass after any P8-05 brand/icon/version edits:
      `node scripts/desktop-release/check.mjs` and
      `node --test scripts/desktop-release/tests/release-scripts.test.mjs` (owner-approved identity
      changes only; see §7/§8).
- [ ] Version consistency: run `node scripts/desktop-release/version.mjs check` and confirm
      workspace/app versions/channel/build metadata policy per `docs/release/desktop.md`.
- [ ] No runtime dependency from Atrium on old `D:\dev\AgentAtrium`/`Z:\repos\redline`,
      `agentatrium-db` or Redline sessions; grep repo/CI/deploy templates and confirm. The legacy
      converter is an explicit opt-in tool only.

### 2.2 Backups, restore drill and deploy drain (P7-03)

Follow [`docs/runbooks/backup-restore.md`](../runbooks/backup-restore.md) exactly; summary:

- [ ] Backup location is encrypted/restricted, outside the repository and outside
      `ATRIUM_ARTIFACT_ROOT` (0700 dir / 0600 files on Unix; verify NTFS ACLs on Windows). Backup
      directories are secret material and never committed or uploaded unencrypted.
- [ ] Drain and quiesce before a production backup or restore:
      1. announce maintenance/record operator+reason;
      2. pause/drain project loops (`POST /api/v1/projects/{project_id}/loop/pause|drain` or Ops
         actions `/api/v1/ops/actions/loops/{project_id}/pause|drain`) and/or deploy drain;
      3. verify zero active leases/runs or explicitly expired/recovered runs; workers heartbeat
         desired state `drain`;
      4. stop writers (server/workers) for the dump/snapshot window — no new run/artifact writes
         while `pg_dump` and artifact snapshot run; never touch the legacy `agentatrium-db`
         container (port 5433) as part of Atrium backup/restore.
- [ ] Create an Atrium backup (`atrium-cli --json ops backup create --backup-dir ... --artifact-root
      "$ATRIUM_ARTIFACT_ROOT" --database-url-env DATABASE_URL`) and verify it with
      `atrium-cli --json ops backup verify --backup-dir ... --database-url-env DATABASE_URL`
      (checks counts, metadata digest, every blob sha256/size, dump sha256/size).
- [ ] Run a restore drill into a disposable database + temp artifact root:
      `atrium-cli --json ops backup restore-drill ... --admin-database-url-env TEMP_DB_ADMIN_URL`
      or `bash deploy/backup/restore-drill.sh <backup-dir>`; require exit `0`, table counts match,
      metadata digest matches and cleanup complete. If pg tools are unavailable, exit `7` means
      blocked — do not claim a restore passed.
- [ ] Owner takes/retains a read-only backup of the legacy AgentAtrium database/artifacts and
      Redline sessions before any migration, stored separately from Atrium backups. This is an
      owner step outside this repo's scripts; never modify the source.
- [ ] Pre-cutover rollback backup of the current Atrium state exists before any live restore or
      schema/migration change; record backup directory/evidence ids without secrets.
- [ ] Recovery windows/retention/offsite copies agreed with owner; restore-live procedure follows
      `deploy/backup/restore-live-checklist.md` with explicit owner approval (never in-place
      restore without rollback backup and verification).

### 2.3 Export, import and verification (P8-03)

Read [`docs/cutover/LEGACY_IMPORT.md`](LEGACY_IMPORT.md) for full schema, mapping, redaction and
limitations. The
standalone Node converter is delivered; live old-DB extraction and server-side import/export
(P8-03 Rust/service) remain separate owners and must be verified before claiming live migration.

- [ ] Owner produces sanitized legacy exports + read-only artifact staging from:
      - old AgentAtrium Postgres via a read-only dump/transaction/fixtures (schema
        `atrium.legacy.agentatrium.export.v1`), excluding or letting the converter redact tokens,
        password/session hashes, security stamps, SMTP/env credentials, embedded query tokens/
        headers/private keys and host paths;
      - Redline file sessions exported to a sanitized read-only directory/export (schema
        `atrium.legacy.redline.export.v1`), with media/trace/review files listed relative to an
        artifact root.
      Do not run a direct DB migration from an agent session or point the tool at live repos.
- [ ] Owner prepares `--user-map` mapping legacy accounts/emails to **existing** Atrium account
      UUIDv7 ids; unmapped accounts stay `unmapped_disabled` with no login and skipped
      memberships; no passwords/credential material imported. Legacy global admins are not
      granted global admin automatically; project memberships use least privilege
      (`manager` for legacy project owner, `member` for `can_review=true`, `viewer`/`tester`
      otherwise with warning). Redline project memberships are set manually by the owner.
- [ ] Dry-run report precedes writes:
      `node scripts/legacy-import/cli.mjs plan --input <export> [--artifact-root <dir>]
      [--user-map <file>] --json`. Review source/import counts, deterministic id map/dedupe keys,
      warnings (redaction, skipped unsupported fields, unmapped accounts, knowledge downgraded to
      Proposed, skipped captures/annotations, design branches/comments not imported) and planned
      knowledge status.
- [ ] Knowledge policy: legacy Active knowledge imports as **Proposed** by default; only an
      explicit owner action with `--activate-knowledge --owner-approval <label>` preserves Active
      status and records the approval label in payload/plan. Atrium server knowledge lifecycle
      remains authoritative (Proposed never reaches active reads/prompts until a human approves
      via the P3-05 path; curator path untouched).
- [ ] Write bundle to a new/empty restricted directory and verify with source re-conversion:
      `node scripts/legacy-import/cli.mjs write ... --out <bundle> --json` then
      `node scripts/legacy-import/cli.mjs verify --dir <bundle> --input <export> [same options]
      --json`. Require `verified: true`, zero errors, matching counts/hashes; verify catches
      tampered artifacts, payload/manifest hash mismatch, count/manifest mismatch, unexpected
      files, symlinks and secret patterns. Treat the bundle as confidential data; never commit it.
- [ ] Perform the actual Atrium import through the approved P8-03 server/CLI path against a clean
      target project/database (or review/approve the payload through the owner-run import tool),
      with the pre-import backup already verified. Confirm:
      - persisted counts match the plan (projects/memberships/tasks/goals/runs/run events/
        knowledge/design studies/captures/rounds/annotations/artifacts);
      - artifacts are stored through the P4-01 content-addressed store with matching sha256/size
        and access-controlled downloads;
      - ACL/project isolation matches the user map; unmapped users cannot log in;
      - knowledge docs stayed Proposed unless individually approved; no secrets appear in DB
        tables, events, logs, reports, exports or prompts (search fixture fake secrets);
      - re-running the import creates no duplicates (legacy_id_map/dedupe keys idempotency) and
        legacy sources/old repos are unchanged (read-only check).
- [ ] Verify portable project export if used: manifest + JSONL/data + artifacts with hashes,
      independent verification passes, tampered file fails, no tokens/password/session hashes/
      private keys/secrets in output. (Server export CLI/API is P8-03 implementation owned; do not
      claim it verified until its tests/evidence exist.)
- [ ] Import rollback/cleanup policy confirmed before commit import: restore pre-import backup or
      clean target; never delete/modify legacy source; record batch id and cleanup steps.
- [ ] Live migration evidence (real old DB dump + real server import) is **owner-gated and not
      claimed by this runbook**; record exact fixture/live environment and counts/hashes in the
      approval record without secrets.

### 2.4 Feature parity status against `docs/FEATURE_INVENTORY.md`

Legend: **Tree-tested** = code + automated tests exist in this repo (some wave D/E items still
pending final integration/CI — verify before ticking); **Owner-gated/blocked** = requires owner
environment/approval or manual smoke; **Retired** = intentionally not carried forward. This table
is a status summary, not a substitute for CI/evidence.

| Inventory area | v2 status in repo | Evidence / remaining gate |
|---|---|---|
| Projects/roles/agents/desks/teams (AgentAtrium) | Tree-tested: projects, memberships, roles, agent instances, capacities/boosts; pixel office optional/not carried | P1/P3 tests; P7 Ops views. Office/desks UI optional later (retired/optional per inventory). |
| Auth/ACL (AgentAtrium/Redline) | Tree-tested: accounts, sessions+CSRF, PAT scopes/read-only/expiry, agent tokens worker-only, invites/reset, rate limits, audit | P1 auth/security tests. Verify CI green + no host secrets. |
| Task lifecycle/board/goals | Tree-tested: Backlog/Ready/Running/Review/Done/Blocked/Cancelled, goals as parent tasks with derived status, tabs/search, board snapshot counts | P1/P2/P3/P6 tests; goal-tab projection lesson covered. |
| Orchestrator/split, supervisor loop, failure gates, retries | Tree-tested: pure core rules, fair-share deterministic loop, new-signature rejection auto-return, repeated-failure gate, infra classification, budgets | P1/P2/P3 tests; burn-in evidence still P8-04. |
| Queue/leases, workers, worktrees, self-update | Tree-tested: SKIP LOCKED queue/leases, worker registration/heartbeat/claim, one worktree per run, clean sync/conflict untouched, update policy; **live WSL worker/OpenCode smoke owner-gated/blocked** | P2 tests + WSL templates/smoke runbooks (`deploy/wsl/SMOKE_RUNBOOK.md`, `SMOKE_EVIDENCE.md`). Live real OpenCode/WSL smoke is **blocked/pending owner environment** — do not claim real dogfooding complete until run. |
| OpenCode runtime/prompts/knowledge/citations | Tree-tested: OpenCode adapter + fake runtime tests, server-rendered bounded prompts, active-only knowledge slices, citations | Live real OpenCode smoke **blocked/pending** as above; check `deploy/wsl/SMOKE_EVIDENCE.md` honestly. |
| Verify/review gate, automerge policy | Tree-tested: deterministic verify/reviewer policy, human vs full autonomy, never merge `main`/force, design never automerge | P2 tests; live WSL smoke blocked. |
| Run evidence, artifacts, visual proof | Tree-tested: run events/evidence/cost, P4-01 content-addressed store/quotas/retention/GC, capture/round/annotation proof compare, worker proof uploads | P2/P4/P5 tests; derived media jobs (thumbnail/contact sheet/annotated image) return honest `derivation_not_configured` — **blocked/pending follow-up**, never faked. Real Windows screen capture smoke owner-gated. |
| Budgets/boosts, metrics, audit tasks/remediation, MCP | Tree-tested: caps/ledger/boosts, metrics read models, read-only audits + remediation links, hosted MCP 10 tools with schemas | P3 tests; no P8 blockers known beyond CI evidence. |
| Design Studio, generic renderer, static-html/playwright-web/blazor-static adapters | Tree-tested code/config for P4-06/P4-07 preview CSP/rebuild + adapters; **real bubblewrap/Docker containment and Playwright Chromium browser CI provisioning owner-gated/blocked** | P4 tests use fixture/sandbox-capable environment where available; real containment/browser CI and live renderer smoke remain **blocked/pending owner/CI environment**. |
| Visual capture intake/rounds/comments/notifications/STOP/confirm | Tree-tested: bounded multipart uploads, trace scrubbing, needs-attention, comments, notifications, task-from-capture/attach, STOP/confirm semantics, visual proof compare | P5 tests. Derived media blocked as above. |
| Extension port (Atrium Capture MV3) | Tree-tested: ported overlay/annotation/drafts/offline export, recording/video/trace (P5-04) unit/security tests | **Extension Playwright browser e2e not run/blocked** (no Playwright browser provisioning; see P5/P6 evidence). Real Chrome manual smoke owner-gated. |
| Desktop suite (Atrium Desktop Tauri v2) | Tree-tested: shell/tray/windows/deep links/keyring, Hub/Board/theme/i18n/preferences, Studio UI, Capture UI/pairing, Brief shell placeholder, packaging config/updater verification | P6 tests. **Real Windows screen capture smoke, real signed installer/key ceremony, clean-profile smoke owner-gated**; Brief authoring UI is P8-01 separate. |
| Atrium Ops dashboard/observability/actions/backup | Tree-tested: redacted logs/alerts/metrics/health/version, Ops web UI + admin auth, pause/resume/drain/retry/recover/revoke actions audited, backup create/verify/restore-drill CLI/plan | P7 tests; live host restore is owner-approved only; restore drill requires pg tools (exit `7` if blocked). |
| Localization EN/CS, tokens/themes | Tree-tested: desktop/extension/Ops catalogs EN/CS, four built-in themes + custom theme sync, contrast/no-raw-color lint | P0/P6 tests; verify catalogs complete in CI. |
| Redline extension capture/recording/video/annotation/offline export | Tree-tested: reimplemented as Atrium Capture extension; offline folder/ZIP fallback kept | Extension Playwright e2e **blocked/pending**; human click required for recording/trace. |
| Redline standalone server, MCP, file sessions, Python server, separate agent tray/bridge, auto-merge service | **Retired** per `docs/FEATURE_INVENTORY.md`; historical Redline sessions import via P8-03 optional path only | No runtime dependency; old repo archived only after owner approval. |
| AgentAtrium Blazor primary UI, .NET core/worker/EF stack | **Retired** as product platform; old DB/site remain read-only fallback until cutover | P8-05 archive after owner approval + secret scan. |
| Atrium Brief authoring + knowledge/visual links (P8-01/P8-02) | **Separate P8 owners**; P6-06 Brief shell placeholder exists; do not claim Brief conversion/links complete without their tests/CI | Verify in `docs/PLAN.md` before cutover if Brief is in cutover scope; otherwise keep as planned feature per release notes. |
| Dogfooding/burn-in (P8-04) | **Not verified here / owner-gated**: self-hosted v2 runs in WSL/OpenCode require environment; fallback/rollback drill evidence required | Do not claim v2 builds itself until burn-in evidence exists (`docs/runbooks/dogfooding.md` / `scripts/dogfood/**` when delivered). |
| Legacy import/export (P8-03) | Node converter delivered with synthetic fixture tests; server Rust import/export + live old DB migration **not implemented/verified here** | See §2.3; owner-run live migration evidence required before retiring fallback. |
| Mobile thin client (P8-06) | Design spike docs only (`docs/mobile/MOBILE_SPIKE.md`), no mobile app/wire changes | Future additive work; not a v2 cutover blocker. |

**Known limitations / blockers to state honestly in release/cutover evidence** (also listed in
[`docs/release/RELEASE_NOTES_V2.md`](../release/RELEASE_NOTES_V2.md)): live WSL real OpenCode
smoke, real Windows screen capture
smoke, Playwright browser/CI provisioning, real bubblewrap/Docker containment, minisign signing
key ceremony + clean-profile Windows smoke, derived media jobs (`derivation_not_configured`),
extension Playwright e2e, Brief P8-01/P8-02 delivery, server-side P8-03 import/export + live old
DB migration, P8-04 dogfooding burn-in, final domain/trademark/brand icon approval, owner signing
keys/release channels, and owner approval to archive old repos. None may be reported as done
without recorded owner/CI evidence.

### 2.5 Owner-gated identity, brand and domain checks

- [ ] Confirm final app identifier `dev.erikibolya.atrium` remains valid for the owner's domain/
      trademark check (see §7). P6-07 froze it in `apps/desktop/src-tauri/tauri.conf.json`; changing
      it after release breaks installer/updater identity, WebView2 data dirs and keyring targets
      and requires the migration note in §7.
- [ ] Owner approves final brand kit: logo/mark/icons all sizes/formats for Windows/Tauri
      (`apps/desktop/src-tauri/icons/**`), extension (`apps/extension/icons/**`), Ops/website/
      favicons, Atrium Teal palette/tokens (`#14B8A6`/`#0F766E` seed, no raw colors outside theme
      files). Current icons are P6-01 placeholders; P8-05 final replacement/validation is
      owner-gated and must keep `scripts/desktop-release/check.mjs` green. Do not claim final brand
      assets are approved until the owner signs off.
- [ ] Owner verifies domain/website/DNS/TLS/reverse-proxy and docs/website content; external
      hosting changes are outside this repository and performed by the owner only. Document
      in-repo vs external follow-ups honestly; agents do not change DNS/proxy/host config.
- [ ] Product/sub-brand naming consistency checked across desktop titles/configs, extension
      manifest name/description, Ops title, README/docs: Atrium, Atrium Design, Atrium Capture,
      Atrium Brief, Atrium Ops. `README.md` remains orchestrator-coordinated (not edited by this
      task); verify before release.
- [ ] MIT license and third-party notices/attributions present; historical references/license
      notices to old AgentAtrium/Redline kept when archived.

### 2.6 Release channels and signing keys (owner-gated)

Reference [`docs/release/desktop.md`](../release/desktop.md) §4–§5; no secret material is
committed here.

- [ ] Owner completes the minisign key ceremony outside the repo and `.tools/`: generate the
      keypair, store private key + passphrase only in the owner-controlled secret store and GitHub
      `desktop-release` environment secrets (`TAURI_SIGNING_PRIVATE_KEY`,
      `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`), put only the real public key in the owner-approved
      repository variable `ATRIUM_UPDATER_PUBKEY`. Never commit keys/passwords or place them in
      docs/artifacts/logs/backups.
- [ ] Owner configures real HTTPS channel variables
      `ATRIUM_UPDATER_DEV_ENDPOINT`, `ATRIUM_UPDATER_STABLE_ENDPOINT`,
      `ATRIUM_UPDATER_DEV_ARTIFACT_BASE_URL`, `ATRIUM_UPDATER_STABLE_ARTIFACT_BASE_URL` and hosts
      `latest.json` + immutable artifacts at channel-specific paths (TLS; no credentials/query
      tokens; no placeholder `.example`/`.test` domains). Committed base config stays fail-closed
      (`pubkey: ""`, `endpoints: []`); `updater_status` reports `updater_not_configured` until a
      real release overlay is supplied. The test-only fixture key under
      `scripts/desktop-release/tests/fixtures/p6_07_test_only/` must never be used for a release.
- [ ] Owner adds required reviewers/restrictions to the `desktop-release` environment; manual
      `workflow_dispatch` only; no automatic tag/`main` push; release publish only after the
      owner-created tag exists and owner approves.
- [ ] Owner validates signed channel manifest/artifacts (`manifest.mjs verify`, `package.mjs`),
      confirms signatures/hashes/commit/channel/version and keeps `SHA256SUMS.txt` evidence in
      release notes/docs without secrets.
- [ ] Clean-profile Windows smoke (`docs/release/desktop.md` §6) executed on a clean profile with
      owner-signed (or owner-approved test-signed) build: install/currentUser, WebView2, identity
      `dev.erikibolya.atrium`, version/build info, keyring auth, Hub/Design/Capture/Brief windows,
      signed update + rejection drills, rollback check, uninstall. Record date/commit/version/
      SHA-256/pass-fail; do not mark P6-07/P8-05 acceptance complete without this evidence.
- [ ] Owner approves release notes (`docs/release/RELEASE_NOTES_V2.md` draft), final version
      bump/tag on `main` (only after `dev` CI green and explicit yes), and publication; no agent
      pushes `main`, creates tags or publishes releases autonomously.

## 3. Cutover day sequence (owner)

1. **Freeze and announce:** confirm CI green on the chosen commit, note rollback owner/window,
   pause non-critical work. Record approval in §10.
2. **Re-verify backups/restore drill** on the final pre-cutover state; verify legacy source
   backups are separate and untouched.
3. **Drain Atrium loops/workers and quiesce writes:** follow §2.2; stop workers/server before
   destructive/live restore actions; never touch `agentatrium-db`.
4. **Final export/import check:** if migrating legacy history, finish the approved import into the
   cutover target and verify counts/hashes/ACL/redaction per §2.3. If import is deferred, record
   that fallback stays read-only/available and adjust archive decision (do not archive old repos
   until migration/parity is verified or explicitly accepted by owner).
5. **Start/resume Atrium v2:** start Postgres/artifact targets, `atrium-server` (migrations current,
   `/health/ready` ready), workers in WSL/Linux with systemd units and `0600` secret files outside
   the repo, then resume deploy drain and project loops per `docs/runbooks/backup-restore.md` §4.
6. **Switch clients:** install signed Atrium Desktop build (§4), update/replace Atrium Capture
   extension in Chrome/Edge, configure server profiles (HTTPS endpoint behind proxy), scoped PATs/
   sessions in keyring, verify Hub/Design/Capture/Brief/Ops health.
7. **Smoke checks:** log in with an owner account, confirm project/board/needs-attention snapshot,
   open a task/run evidence, verify SSE updates/reconnect, open Ops overview/logs/alerts/storage/
   backup status, run one controlled test task only if worker/OpenCode environment is approved and
   ready; record evidence without secrets. If live OpenCode/WSL smoke is not available, record the
   blocker honestly and keep fallback.
8. **Observation window:** watch Ops alerts, run failures (infra vs task classification), audit
   events, token usage, budgets, backup status; document incidents/rollback decisions.
9. **Post-cutover:** update `docs/PROGRESS.md`/`docs/PLAN.md` only through orchestrator after
   verified acceptance; retain old repos read-only until archive approval (§6).

## 4. Switch Atrium Desktop users and Capture extension

- **Desktop:** distribute the owner-approved signed NSIS installer/update artifacts from the
  official release channel (`Atrium_<version>_x64-setup.exe`, `SHA256SUMS.txt`, `latest.json`),
  not unsigned local builds. Each user installs per-user (`currentUser`); sign in through the
  server profile with a scoped PAT/session (OS keyring/DPAPI stores credentials; never
  `localStorage`, logs or shared screenshots). Verify About/version shows the expected
  version/build commit/channel; check Hub/Board, Atrium Design, Atrium Capture, Atrium Brief
  placeholder/window per smoke list. Retire old AgentAtrium/Redline desktop/tray/bridge shortcuts
  only after users are switched; keep old binaries/read-only access as fallback until archive
  approval. Users with old credentials must not reuse old tokens; create least-privilege PATs
  scoped to needed projects/scopes (read-only where sufficient).
- **Extension:** ship the Atrium Capture MV3 package (final name/description/icons after owner
  approval), load/update it in Chrome/Edge; configure the Atrium server origin and a scoped
  non-admin PAT with origin-scoped host permission only (never owner/admin session). Verify
  capture/annotate/upload, drafts/offline export, explicit-click recording/trace, and that no
  token appears in logs/UI/exports. Old Redline extension should be disabled/removed only after
  users are switched and fallback policy allows; archive references follow §6.
- **Ops/admin:** keep Atrium Ops web admin-only (owner/admin accounts), served by the server on
  the configured origin; do not expose Ops to extension/mobile/non-admin tokens. Break-glass
  admin account/secret handling stays in the owner's secret store.

## 5. Keep fallback (until owner approves retirement)

- **Fallback remains available read-only:** old AgentAtrium database/site and Redline session
  store stay untouched/read-only. Do not delete, rewrite history, rotate/destroy old credentials
  or archive repos before cutover criteria + import verification + owner approval.
- **Fallback procedure:** if Atrium v2 is unusable, drain/pause Atrium loops and workers (do not
  lose Atrium data), stop writers if restoring, and point users back to the old read-only
  AgentAtrium/Redline access per owner instructions. Restore old process/containers only with
  owner action; never modify `agentatrium-db` from Atrium or agent tooling. Keep new Atrium
  data/backups intact for investigation; record incident/audit evidence. If a live restore of
  Atrium is needed, follow `deploy/backup/restore-live-checklist.md` into clean targets with
  rollback backup; never in-place overwrite without a verified rollback backup.
- **Keep fallback at least through observation/burn-in** and until the owner approves archive in
  §6. Document any remaining parity gaps (e.g., Brief/links, live OpenCode smoke, derived media,
  Playwright/browser containment, signing/clean-profile smoke) that keep fallback relevant.

## 6. Archive old AgentAtrium/Redline after parity (owner-only, explicit approval)

Only after §2 parity/import/burn-in criteria are verified and the owner explicitly approves:

- [ ] Confirm no runtime/CI/deploy/config/docs dependency from Atrium references old repositories,
      `agentatrium-db` or Redline sessions as a runtime dependency (historical references/
      attribution and the opt-in legacy import tool are fine).
- [ ] Run a secret/credential scan over old AgentAtrium/Redline repositories (owner-approved
      tooling; do not copy secret values into Atrium, reports, docs or commit messages). If secrets
      are found, report locations/redacted evidence to the owner and resolve per owner decision
      **before** any public archival; never rewrite history without explicit instruction.
- [ ] Record the owner approval (who/when/what exact repos/actions) and secret-scan summary
      (pass/issue count, no secret values) in the §10 evidence record / handoff.
- [ ] Mark repositories read-only/archived through the owner's Git host UI/API only; do not
      delete/rewrite history, do not modify old repos content. Mark Redline retired in docs/notes
      (`docs/FEATURE_INVENTORY.md` already records the retirement list; release notes state the
      migration/retirement path). Keep LICENSE/attribution/history references.
- [ ] Update docs/release notes/PROGRESS via orchestrator with archive evidence and date; confirm
      fallback plan post-archive (backup/restore of final Atrium) is documented and tested.
- [ ] This runbook does not perform the archive itself; an agent must never execute it.

## 7. DNS, domain and app identifier notes (`dev.erikibolya.atrium`)

- The provisional/frozen Tauri/extension identity is `dev.erikibolya.atrium` (product `Atrium`,
  publisher `Erik Ibolya`, MIT, NSIS currentUser). P6-07 warns that changing the identifier resets:
  - NSIS install/upgrade and updater identity (old installs cannot auto-update into a new id);
  - WebView2/user data and app config directories under the app identifier;
  - OS keyring credential target (`dev.erikibolya.atrium` / `profile:<id>:credential`) — users
    must re-authenticate/migrate credentials manually.
- Final domain/trademark/website verification is **owner-gated** before public release. If the
  owner keeps `dev.erikibolya.atrium`, record confirmation; if it changes, write an owner-approved
  migration note covering reinstall/uninstall old id, profile/data/keyring migration, updater
  channel identity, extension/WebAuth/app-id updates and clean-profile smoke before publication.
- Server domain/DNS/TLS/reverse proxy, Ops origin, release download host (`latest.json`/artifacts)
  and extension store listing are owner-managed external infrastructure; this repo contains only
  placeholders/config templates and no host/DNS automation. Never put credentials in URLs/query
  strings or commit certificates/private keys. Use HTTPS with valid TLS; native/native-like clients
  validate certificates (no insecure transport flags).

## 8. Rollback steps

1. **Before any live change:** confirm pre-cutover backup + restore drill passed and rollback
   backup exists; know the last known-good commit/version/artifact hashes and fallback access.
2. **Import/cutover failure before switch:** stop/abort the import, keep the bundle and logs
   (counts/hashes only), restore the target database/artifact root from the verified pre-import
   backup into clean targets per `docs/runbooks/backup-restore.md` (never in-place without backup
   and owner approval), or discard the clean target; revoke any temporary migration tokens;
   verify old AgentAtrium/Redline untouched. Fix blocker through normal task/CI route and retry
   later; record owner incident evidence.
3. **Failure after switch:**
   - drain/pause Atrium project loops (`/api/v1/ops/actions/loops/{project_id}/pause|drain` or
     project loop controls) and stop workers/server if restoring; preserve Atrium DB/artifacts,
     audit logs and backups;
   - if reverting server data, restore pre-cutover backup to clean targets, verify counts/
     digests/hashes, switch `DATABASE_URL`/`ATRIUM_ARTIFACT_ROOT` back, start server (`/health/
     ready`), then workers; resume drain/loops only when healthy;
   - point users back to read-only old AgentAtrium/Redline fallback per §5; revoke migrated/temporary
     tokens/workers as needed; do not delete old repos/data;
   - record incident timeline, data-loss assessment, failed commit/version and follow-up
     regression tests/owner decision.
4. **Desktop update failure:** verification rejects unsigned/tampered/wrong-hash/wrong-commit/
   wrong-channel manifests before install; running build stays intact (`docs/release/desktop.md`
   §7). Dev rollback: owner restores previous signed `latest.json`/artifact pair; builds do not
   auto-downgrade (`allowDowngrades: false`) — reinstall older installer manually if needed.
   Stable rollback: roll forward with a higher-version revert or owner-provided previous signed
   installer; never disable signature/hash/commit/channel checks to force rollback.
5. **Extension failure:** disable/reload the previous approved extension build or remove the
   unpacked build; revoke the scoped PAT; users keep offline export fallback; investigate without
   weakening origin-scoped permission/CSP.
6. **Rollback of knowledge activation/import:** knowledge stays Proposed unless individually
   approved; if an owner-approved activation import was performed, use knowledge lifecycle/history
   per P3-05/ops audit (never delete audit rows) and record approval/reversal.

## 9. No-secrets checklist (applies to docs, scripts, reports, fixtures, bundles, backups)

- [ ] No `.env`, `*.pem`, `*.key`, `*.pfx`, tokens, passwords, cookies, signing keys, DB URLs with
      credentials, private exports or backup files committed to this repo or old repos.
- [ ] Test fixtures use obviously fake secrets only (e.g. `TEST_FAKE_*` matching redaction
      patterns); legacy converter tests assert secrets/host paths never appear in outputs or
      artifact blobs.
- [ ] Reports/plans/CLI output include counts/hashes/codes/relative paths only — no absolute host
      paths, tokens or raw values; errors/warnings never echo secrets.
- [ ] Backups and import bundles are secret/confidential material: restricted permissions
      (0700/0600), encrypted at rest/offsite, outside repo/artifact root/backup root confusion,
      never uploaded unencrypted.
- [ ] Old-repo secret scan run by owner before archival; results summarized without secret values;
      resolve findings before public archive.
- [ ] Signing/keys/update endpoints configured only via owner-approved GitHub environment/
      variables/secret store or owner-hosted external config; committed base config stays
      fail-closed with empty pubkey/endpoints.
- [ ] If any credential leaks into output/commit: stop, revoke/rotate immediately, audit Ops/logs,
      remove from history only with owner instruction, document incident.

## 10. Owner approval and evidence record (fill on execution; do not commit secrets)

| Field | Value |
|---|---|
| Cutover commit / version / build commit | |
| CI run / plan checkboxes verified | |
| Owner approval for cutover (name/date/scope) | |
| Pre-cutover backup dir id + verify result | |
| Restore drill result (counts/hash/duration) | |
| Legacy source backup id (owner-held) | |
| Legacy export schema/input summary + counts/hashes | |
| Import target/batch id + verify result + idempotent re-run result | |
| ACL mapping summary (mapped/unmapped accounts, memberships) | |
| Knowledge status summary (Proposed/active approvals) | |
| Artifact counts/bytes/sha256 manifest hash | |
| Owner identity/domain/trademark decision (`dev.erikibolya.atrium` keep/change) | |
| Brand assets approved (date/reviewer) | |
| Signing key ceremony complete (public key fingerprint only; no private material) | |
| Signed build hashes/commit/channel + clean-profile smoke result | |
| Live WSL/OpenCode smoke result or blocker | |
| Known limitations accepted by owner (signature/date) | |
| Rollback/fallback drill result | |
| Old repo secret scan result (no secret values) | |
| Owner approval to archive old repos (name/date) | |
| Archive completed/evidence link | |

## 11. Owner-gated blockers / not claimed

- Not executed here: live cutover, live old-DB migration, live import into production, live host
  restore, DNS/TLS/proxy changes, key ceremony, signed build/update install, clean-profile Windows
  smoke, real Windows screen capture smoke, live WSL OpenCode smoke, real Playwright browser CI
  provisioning/extension e2e, real bubblewrap/Docker containment, derived media jobs, P8-01/P8-02
  Brief/links, P8-03 server Rust import/export, P8-04 dogfooding burn-in, final brand
  icons/domain/trademark confirmation, archive/tag/release/main push.
- Record each as owner-gated/pending in release notes and evidence; do not claim v2 parity or
  cutover complete on the basis of this runbook.
