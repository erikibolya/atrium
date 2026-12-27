# AT-S16 — Environment Management: alpha, beta and production deployment of a project

Status: local implementation. Independent review and live activation are separate decisions.
The current acceptance rules are in the architecture and acceptance sections below.
Earlier attempt reports retain their original test counts and migration numbers.

### Implementation history

Attempt 25 closes the production reclassification, approval-policy,
alpha-branch-binding and dispatch-durability follow-ups with real-PostgreSQL HTTP regressions and
an additive migration: production kind cannot enter/leave the lane at contract, core, service or
PostgreSQL trigger level; unsupported approval policies are rejected in create/update contracts,
service and DB constraints; alpha immediate/deferred dispatch is bound to the actual synchronized
default branch/ref with recording-transport assertions of zero provider dispatch for rejected
cases; durable dispatch claims committed before external provider calls make transaction/commit
failures fail closed without duplicate provider triggers; candidate selection has no fixed
lifetime task-count ceiling. Attempt 27 preserves all existing dev migration versions and
checksums (`0032`–`0035`), renumbers only the new environment migrations to `0036`–`0043`, and
adds real-PostgreSQL fresh-install and dev-upgrade compatibility tests. Attempt 28 extends the
real-PostgreSQL HTTP unsupported-policy regression with manual/automatic/unprotected production
create rejections (persisted state unchanged, zero provider dispatch). Attempt 29 closes the
remaining review feedback: owner/admin-authorized provider secret bindings bound to projects and
exact provider destinations (`0043_environment_secret_bindings.sql`, audited API, enforced at
environment create/update and before every provider dispatch/poll/cancel, isolated-transport
zero-request regressions) and selective beta prerequisite resolution allowing an independent
later task to deploy without an unselected predecessor while dependent/conflicting selections
fail before any candidate/deployment/provider dispatch. Attempt 30 closes the candidate-composition
review feedback: beta candidate freeze now delegates composition/tests of the actual selected
task-tree source commits (base/head from persisted runs, earliest selected base) to the
provider/CI adapter and validates the exact composed commit SHA, tree SHA, immutable `sha256:`
artifact digest, exact included source commits, passing test summary and absence of conflicts
before persisting any candidate/deployment or dispatching a deployment. `0044_environment_candidate_composition.sql`
persists the deterministic request digest, composed identity and provider; beta promotion,
production approval/rollback, provider requests and task summaries use that composed identity and
selected contents; composition conflicts/failed tests/source mismatches/missing or tampered
identity reject with zero persisted candidate/deployment and zero deployment dispatch. Attempt 31 adds persisted-ancestry membership and proven-baseline composition: the project
baseline is the recorded base of the earliest merged task, every selected task base must match
that baseline or a selected predecessor's merge/head commit (unlinked bases fail closed), the
provider/CI composition report must echo the exact baseline and list verified ancestors
containing it plus every selected task head commit, and task deployment summaries attribute
tasks only through persisted merge-edge ancestry (or provider-verified candidate ancestors in
the frozen manifest), failing closed when tampered. Attempt 32 closes production
reclassification/unsupported approval-policy/alpha synchronized-branch feedback and binds current
deployment evidence to configured provider destinations across edits. Attempt 33 closes the
destination-change rollback gap: rollback choices and direct rollback targets must be bound to the
environment's currently configured provider destination (old destination A deployment is absent
from `previous_succeeded_deployment`, direct rollback to A is rejected with zero provider
dispatches, matching destination B rollback still succeeds) with a real-PostgreSQL HTTP
regression. Attempt 33 adjusted the migration sequence after a dev sync. The final environment
schema starts at `0057` and preserves all published checksums through `0056`.
Attempt 34 closes production replay identity/retry and frozen destination confirmation feedback:
the deterministic production replay key now includes the immutable `beta_deployment_id` so two
beta snapshots sharing a commit/tag cannot collide or replay each other; explicit-key replay is
checked before pending/active/stale-target guards and per-approver multi-approval replay keys are
persisted additively in `0066_environment_production_approval_replay.sql`; failed/cancelled/
rolled-back implicit-key retries still create fresh deployments; desktop production/rollback
confirmations freeze the destination environment revision captured on open (displayed in the
production dialog and submitted as `expected_revision`) and surface stale-edit conflicts; covered
by real-PostgreSQL HTTP replay/retry regressions and a desktop revision-freeze regression.
Awaiting independent review.

## Problem

Atrium merged reviewed work into the local dev worker repository and created a checkout-sync job,
but a failed checkout sync (for example the false `embedded_credentials` validation on
`ssh://git@gitea.example.invalid:2222/org/repo.git`) left visible `done` tasks that were never
actually deployed. A `done` task must never imply "maybe deployed": deployments are now durable,
project-scoped, audited records tied to a real environment, exact commit/tag and confirmed
provider/CI result.

## Architecture implemented

1. **Pure domain rules (`atrium-core::environments`)**
   - `EnvironmentKind` (alpha/beta/production/custom), `DeployPolicy` (auto/manual/approval),
     `DeploymentStatus` state machine (`queued → building → deploying → succeeded | failed |
     cancelled`, `succeeded → rolled_back`; invalid transitions rejected).
   - Alpha auto guard: only alpha + auto policy + exact reviewed commit on the default branch +
     confirmed checkout sync; duplicate exact commit is a no-op (`Duplicate`), active deployment
     rejects concurrency.
   - Beta candidate manifest validation/freeze: non-empty selection of done tasks with exact
     merge commits, no duplicates/conflicts/duplicate merge commits, server-verified task
      evidence (passing verification + approved review), all transitive merge prerequisites and
     passing tests + summary; deterministic canonical SHA-256 digest and immutability once frozen.
   - Production guard: always protected + approval policy; automatic production is impossible
     (`auto_deploy_allowed(production, _) == false` and auto config rejected); requires explicit
     human owner/manager authorization, reason, latest succeeded stable beta snapshot and exact
     commit; concurrency/revision errors are typed.
   - Rollback validation: same environment, different previous succeeded deployment, no active
     deployment; superseded succeeded deployment becomes `rolled_back`.
   - Provider config validator rejects raw secret-like keys/values and allows only secret
     references (`secret://`, `env://`, `vault://`, `ref://`); URL/ref validation rejects
     credential-bearing URLs and direct `main`/`master` branch deployments.
2. **Contracts (`atrium-contracts::environments`)**
   - Additive DTOs for environments, deployments, deployment timeline events, immutable candidate
     manifests, production target projection, task deployment summaries, requests and event
     payloads; new scopes `environment:read|deploy|approve|manage`; new event types
     `environment.created|updated|deleted|deployment_status_changed|candidate_created`.
   - `validate_remote_url` regression fix: allows `ssh://<username>@<host>:<port>/<path>` for SSH
     while still rejecting passwords/tokens/userinfo in `ssh://` and any `@` in `https://`.
3. **PostgreSQL migration `0057_environments.sql`** (additive, idempotent; environment migrations
   are `0057`–`0066` after dev migration `0056_project_loop_configuration_pause.sql`, with
   `0066_environment_production_approval_replay.sql` adding per-approver production approval
   replay keys)
   - `environments`, `environment_deployments` (unique per environment idempotency key, partial
     unique one active deployment per environment, confirmed-success CHECK constraint requiring
     exact confirmed commit), `environment_candidates` + `environment_candidate_tasks`, and
     append-only `environment_deployment_events` with mutation-forbid triggers.
   - Migration `0100_checkout_receipts.sql` verifies each checkout against the original
      request, worker claims, bounded retries and ordered results. Direct alpha delivery,
      protected integration, observed builds and independent acceptance use the same
      check. Historical rows keep their original evidence. A lost or changed claim
      cannot authorize a fresh worker attempt.
4. **Server (`atrium-server::environments`)**
    - `EnvironmentRead` allows project readers (`environment:read` or `project:read` for PATs).
      `EnvironmentDeploy` requires member rights and `environment:deploy` for PATs.
      `EnvironmentManage` requires a project manager, global admin or owner and `environment:manage`
      for PATs. `EnvironmentApprove` requires that role and a human session for every production
      operation including refresh and cancel. Team-restricted and agent tokens cannot use these routes.
   - CRUD + optimistic revisions (`expected_revision`/`If-Match`), deployment trigger/refresh/
     cancel/rollback, beta candidate create/list/promote, production target and explicit
     production approval, task deployment summary. Production approval and production rollback
     require a human browser session (manager/owner); PATs with `environment:approve` and all
     automated principals are rejected. Every mutation writes an audit row and a project SSE
     event in the same transaction.
   - Server-authoritative candidate verification: candidate freeze queries persisted merged run
     status/verification (`verify_exit_code = 0`) and latest approved review decision per selected
      task. Each selected branch must start from the proven project baseline or a selected
      predecessor. Independent branches can be selected separately. `selection_contiguous`
      records that the prerequisites are complete. The manifest contains
      `verification.authority = "server"` and task/run/review evidence. Promotion and beta
      triggers re-validate the prerequisites and exact manifest head; provider requests carry the
     verified candidate facts and fail closed (`candidate_verification_missing`,
     `candidate_unverified`, `candidate_selection_noncontiguous`, `candidate_head_mismatch`).
   - Current-snapshot task visibility: `task_deployment_summary` reports only the environment's
     current confirmed snapshot as deployed, following candidate manifest, `beta_deployment_id`
     and `rollback_of_deployment_id` lineage; superseded succeeded deployments no longer count,
     rolled-back deployments show `rolled_back` with `deployed = false`, and rollback replay with
     the same idempotency key returns the existing deployment before mutating current state.
   - Provider adapter interface (`provider.rs`): operational Gitea Actions adapter
     (`workflow_dispatch` payload, HMAC-SHA256 signed request, real HTTP dispatch/poll/cancel
     through `ReqwestHttpTransport` with rustls/no redirects, exact commit/tag/image-tag status
     confirmation), operational generic webhook adapter (signed trigger/cancel + status URL poll),
     and environment-backed owner secret resolver (fail-closed for unavailable/vault refs).
     The deterministic fake adapter is isolated behind the explicit test registry
     (`EnvironmentProviderRegistry::with_fake`); the default server registry rejects `fake` and
     missing providers. Provider handles/snapshots/events/audits never contain secrets; a
     deployment only becomes `succeeded` when the provider/CI report matches the exact commit and
     version/tag. Tests use a recording transport + ORCHID-like Gitea Actions/Watchtower fixture
     and never perform live deployments or network calls.
   - Direct checkout records eligible automatic alpha work in the same transaction as the
     confirmed sync. Idle and busy destinations share a FIFO. The first dispatch, reactivation
     and release after a terminal transition all wait for the relevant transaction to commit.
     The server locks and verifies the checkout, merge, review, project and destination before
      sending a request. A lock on the destination, binding, deployment or FIFO head
      defers that item without charging a provider attempt or stopping reconciliation
      of independent environments. Lost evidence precludes
     provider confirmation, live attribution, acceptance and rollback. Protected integration
     uses the separate push observer. Checkout-sync `needs_attention` stays visible in events
     and forces `deployed = false` in task summaries.
5. **Desktop Hub UI (`apps/desktop/src/modules/hub/EnvironmentsPanel.tsx`)**
   - "Environments / Prostředí" tab: environment list with URL, kind, status, policy, last
     deployment/current commit; create/edit/delete; deploy dialog with exact commit validation;
     provider config (secret reference only); deployment timeline; refresh/cancel/rollback;
     beta candidate picker from done tasks with impact explanation, test confirmation, freeze
     and promote; production panel with latest stable beta snapshot, current/previous deployment
     and manager/owner-only "Deploy to production" confirmation requiring reason + checkbox.
      Task detail shows honest deployment status and checkout-sync needs-attention warning.
   - Configuration changes check both revision preconditions against the locked environment.
     PATCH returns its own saved revision. The desktop validates nested provider settings,
     integer ranges and the DELETE receipt. An active deployment precludes a competing trigger
     or rollback. The same beta request can be recovered, and a distinct authorized human can
     continue a verified production vote. A changed vote or lost permission withdraws
     confirmation. A rejected request leaves editable input in the dialog; uncertain delivery
     requires an explicit refresh, including after switching tabs.
   - Live SSE updates via `RealtimeQueryBridge` invalidation of environment/task deployment
     queries; shared `@atrium/ui` primitives, semantic tokens only, EN/CS catalogs, keyboard
     labels/focus rings.
6. **Documentation**
   - `docs/runbooks/environments.md` operator/runbook guidance (configure, alpha auto, beta
     candidate, production approval, rollback, checkout sync troubleshooting, secret handling).
   - `docs/PLAN.md`, `docs/TESTING.md` updated.

## Acceptance mapping

- Core pure tests: `atrium-core::environments` (config/production never auto, state
  machine invalid transitions, alpha auto guards, idempotency key, beta candidate validation
  including server verification/review/duplicate merge commit, selective dependency checks,
  production approval guard, rollback, revisions/refs/URLs, secret config rejection).
- Contract tests: `atrium-contracts::environments`, `schema_export` and `updates.rs` SSH URL regression
  tests (SSH username/port accepted, passwords/tokens and HTTPS userinfo rejected).
- Server provider tests: `atrium-server::environments::provider` (fake mismatch/fail/
  pending, real-transport Gitea signed dispatch without persisted secrets, status poll matching
  exact commit/tag/image + authenticated cancel, generic webhook signed dispatch/status/cancel,
  transport/secret fail-closed, exact commit/tag/image confirmation, ORCHID Gitea+Watchtower
  fixture, registry isolating simulated fake provider, secret-reference validation, candidate
  provider fail-closed unverified/noncontiguous/missing/wrong-head regression, exact-target
  provider rollback + Watchtower supersede/rollback fixture regression).
- Real-PostgreSQL HTTP integration tests: `crates/atrium-server/tests/at_s16_environments_http.rs`
   and its `selection`, `delivery` and `alpha` modules (CRUD/audit/RBAC/PAT/worker-token denial/idempotency/concurrency/provider
  confirmation/mismatch/cancel, beta candidate validation/promotion/production-only human-session
  approval + PAT denial/rollback, alpha auto-deploy after confirmed checkout sync +
  needs-attention task deployment honesty + events, operational registry rejection of fake, and
  server-authoritative candidate/current-snapshot regressions covering missing prerequisites,
  unverified/review-rejected candidates, superseding beta/production deployments and
  production rollback/idempotent replay).
- Desktop UI tests: `apps/desktop/tests/at-s16-environments.test.tsx` (empty/
  add/deploy/refresh with operational provider fields, beta picker, production confirm-with-reason
  gating, rollback, viewer/member permissions, manager-PAT production denial, EN/CS, error
  state, task deployment honesty, SSE environment/checkout-sync query invalidation, API routes).
- Existing tests kept passing by extending the P1-04 capability matrix expectations, token scope
  catalog and event catalog/schema artifacts.

## Selection, approval and recovery

- The Hub submits the selected task revisions in request order and the displayed destination
  revision. Changes to a selection, destination or access invalidate the test confirmation.
  An uncertain response requires a successful status refresh before another submission.
- The server checks authorization and persisted inputs on both sides of provider composition.
  It holds no database locks during the remote build. Each new creation audit retains
  `manifest_sha256` and `destination_sha256`. These cover the entire manifest and provider
  configuration without storing the configuration in audit metadata. A metadata edit can
  advance revisions while the original frozen evidence stays unchanged.
- Reconstruct the selected tasks from `environment_candidate_tasks`, the merged runs, their
  latest reviews and the audit. Reject orphaned or superseded candidates. The prior manifest
  format remains readable with its original receipt and source checks. Replaying a request
  cannot rewrite that receipt.
- Approval uses the latest confirmed beta, its original provider dispatch, artifact and review.
  The server compares each durable vote with its timeline and audit, and verifies that previous
  voters still have approval rights before a pending request can advance. An operator can
  cancel a pending request and collect new votes. Rollback retains the original provenance.
- Before a provider success advances the live pointer, check the frozen request and evidence
  again. A mismatch records `deployment_evidence_mismatch`; the last confirmed deployment
  stays in place. A busy proof row returns a conflict to retry after the writer finishes.
- Each eligible direct alpha joins the pending queue in the checkout transaction.
  Delivery starts after commit. A busy review keeps its position; an invalid proof causes
  an audited discard. A manual action cannot overtake the queue. An unresolved provider
  claim or a pending checkout prevents deletion even with an empty deployment timeline.
- The Hub delivery test uses a local Git merge and a separate acceptance report. It loses
  the response to a committed promotion, reopens the environment, refreshes the state,
  approves production and verifies both releases after reload.

The [test inventory](../TESTING.md#environment-selection-and-delivery) links these checks to
the HTTP, database, contract and desktop suites. See the [runbook](../runbooks/environments.md)
for current procedures. The following sections are chronological records of earlier attempts.

## Local verification evidence (worktree, attempt 4)

Executed against an isolated local PostgreSQL 17.12 cluster initialized with UTF8 encoding (no
live deployment, no network calls, no real secrets):

```bash
cargo fmt --all -- --check
# passed

cargo clippy --workspace --all-targets -- -D warnings
# passed

DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http
# 4 passed (environment_crud_rbac_provider_confirmation_idempotency_cancel_and_audit,
# beta_candidate_production_approval_only_and_rollback,
# checkout_sync_confirmation_auto_deploys_alpha_once_and_failure_is_visible,
# operational_registry_rejects_simulated_fake_provider)

cargo test -p atrium-core environments
# 9 passed

cargo test -p atrium-contracts
# 54 lib + all contract integration suites passed (incl. SSH URL regression and event catalog)

cargo test -p atrium-server --lib environments
# 9 passed (provider adapters, fake isolation, signed requests, exact commit/tag confirmation)

DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server \
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db
# 9 + 3 + 2 passed (capability matrix and checkout sync/update regressions)

(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx)
# 7 passed (including SSE environment/checkout-sync query reconciliation)

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)
# passed

(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean (existing raw-color fixtures in unrelated p6_03_hub_theme.test.tsx remain)
```

The full workspace suite was also run in attempt 2 (179 suites passed) and the affected
server/core/contracts suites were re-run after the attempt 4 changes above. The full desktop
suite was run and only pre-existing unrelated timing-sensitive tests timed out under parallel
worker load; the focused AT-S16 suite passes reliably with an explicit 20s timeout for its
full beta/production/rollback journey.

## Attempt 5 independent review evidence

All checks below were re-run from scratch in this worktree against base commit `c4cb648`
(`git diff c4cb648..HEAD`), PostgreSQL 17.12 on `127.0.0.1:55432` (`TEST_DATABASE_URL` /
`DATABASE_URL` pointed at `postgres://atrium@127.0.0.1:55432/atrium_test`), and no live
deployments or external network calls.

### Targeted diff map

- **PostgreSQL migration** — `crates/atrium-server/migrations/0036_environments.sql:1-224`:
  additive/idempotent `environments`, `environment_candidates`,
  `environment_candidate_tasks`, `environment_deployments`, `environment_deployment_events`;
  project FKs, production/auto CHECK guards, confirmed-success CHECK, one-active-deployment
  partial unique index, idempotency unique key, immutable candidate columns and append-only
  mutation/truncate triggers.
- **Core rules** — `crates/atrium-core/src/environments.rs`:
  enums/state machine `:37-430`; `validate_environment_config` `:439-470`;
  `validate_deploy_ref` `:492-519`; `validate_deployment_transition` `:552-582`;
  revision/idempotency `:584-627`; alpha auto guard `:629-697`; beta immutable candidate
  validation/digest `:699-843`; production approval guard `:845-914`; rollback guard
  `:916-960`; provider secret/config validation `:962-1100`; unit tests `:1089-1648`.
- **Contracts + SSH URL fix** — `crates/atrium-contracts/src/environments.rs` DTOs/validation/
  tests (`:1-1567`); `crates/atrium-contracts/src/updates.rs:1694-1805`
  (`validate_remote_url` SSH username/port allowed, passwords/tokens/HTTPS userinfo rejected)
  and regression tests `:2983-3057`; additive event/scope/schema wiring in
  `events.rs`, `scopes.rs`, `schema.rs`, `lib.rs` and generated `docs/api/*.json`.
- **Server API/RBAC/audit/lifecycle** — `crates/atrium-server/src/environments/`:
  `mod.rs` + router `handlers.rs:46-610`; durable project-scoped service
  `service.rs:149-3143` (CRUD, trigger/idempotency/concurrency, candidate freeze/promote,
  provider refresh confirmation, cancel, rollback, production approval, production target,
  task deployment summary, alpha post-checkout-sync hook); provider interface/adapters
  `provider.rs:57-1609`; typed errors `error.rs`; capability grants
  `authz/mod.rs` and token scopes `tokens/policy.rs`; HTTP wiring `lib.rs`;
  checkout-sync integration `updates/sync_jobs.rs:500-900,1091,1240` and
  `updates/http.rs:529`; provider tests `provider.rs:1612-2114`; real-PostgreSQL/HTTP tests
  `tests/at_s16_environments_http.rs:157-1547`.
- **Desktop UI** — `apps/desktop/src/modules/hub/EnvironmentsPanel.tsx:190-1842`
  (list/status/add/edit/delete, exact-commit deploy, timeline, refresh/cancel/rollback,
  beta candidate picker, production confirmation, permission/empty/error states,
  keyboard/focus/ARIA); API/types `environments.ts`, `api.ts:188-1312`,
  `types.ts:1638-1720`; Hub routing/nav `HubModule.tsx:77,597-605,728-742`;
  task honesty `TaskDetail.tsx`; permissions `permissions.ts:21-148`; EN/CS catalogs
  `catalog.ts:591-1185,1774-2368`; SSE reconciliation `lib/events/reconcile.ts` +
  `lib/events/types.ts`; desktop tests `tests/at-s16-environments.test.tsx:167-674`
  and shared fakes `tests/p6_03_fakes.ts`.
- **Docs** — `docs/PLAN.md` AT-S16 checkbox, `docs/TESTING.md` AT-S16 row,
  `docs/runbooks/environments.md`, this task evidence.

### Unrelated worker changes explained

`git diff --stat c4cb648..HEAD -- crates/atrium-worker` lists 13 files, but
`git diff -w c4cb648..HEAD -- crates/atrium-worker` shows they are mechanical `cargo fmt`
reflows only, plus one `#[allow(clippy::too_many_lines)]` on `WorkerConfig::from_lookup`
in `crates/atrium-worker/src/config.rs:483`. Restoring `crates/atrium-worker` to `c4cb648`
and running `cargo fmt --all -- --check` fails on the current stable toolchain, so this is
required to keep the existing fmt gate green; no worker behavior, protocol, auth or tests were
changed.

## Attempt 7 review-feedback evidence

Review feedback addressed:

- **Server-authoritative selective candidate verification**
  - `atrium-core::environments`: `CandidateTaskInput` now carries server-observed `verified`
    and `review_approved` facts; `validate_beta_candidate` rejects unverified tasks
    (`CandidateTaskUnverified`), missing approved reviews (`CandidateReviewNotApproved`) and
    duplicate merge commits (`CandidateDuplicateMergeCommit`). New
    `validate_candidate_selection_contiguous` rejects gaps in persisted merge history
    (`CandidateSelectionGap`), e.g. selecting tasks A + C while merged task B is skipped.
  - `atrium-server::environments::service`: candidate freeze loads the latest merged run per done
    task, requires `run.status = succeeded`, `verify_exit_code = 0` and the latest review decision
    `approve` from persisted server tables (client `tests_passed=true` is never sufficient),
    validates contiguous merge history and stores `verification.authority = "server"`,
    `verified`, `selection_contiguous` plus per-task run/review evidence references in the frozen
    manifest. `promote_candidate` and beta `trigger_deployment` re-validate the frozen manifest
    against current persisted evidence/contiguity/head before dispatch (a later review rejection
    blocks promotion). Contract `CandidateManifestView` exposes additive `verified` and
    `selection_contiguous` read-model facts.
  - `atrium-server::environments::provider`: candidate-sourced `ProviderDeploymentRequest` carries
    `ProviderCandidateFacts`; every adapter fails closed before dispatch/poll/cancel/rollback with
    `candidate_verification_missing`, `candidate_unverified`,
    `candidate_selection_noncontiguous` or `candidate_head_mismatch`. Service snapshots include
    the verified manifest and rollback copies the candidate manifest lineage.
- **Accurate current-snapshot task visibility**
  - `task_deployment_summary` now resolves each environment's `current_deployment_id` and reports
    `deployed: true` only for the current confirmed snapshot containing the task; task inclusion
    follows direct `task_id`, candidate manifest/tasks, production `beta_deployment_id` and
    `rollback_of_deployment_id` lineage recursively. Superseded succeeded deployments no longer
    report deployed; rolled-back/failed/active relevant deployments are shown with
    `deployed: false`; additive `TaskDeploymentView.is_current` marks current-snapshot entries.
  - Production "latest stable beta" queries only consider beta deployments that are the beta
    environment's current confirmed deployment.
  - Rollback idempotent replay is checked before concurrency validation/current-state mutation,
    so replaying the same `Idempotency-Key` while in flight or after success returns the existing
    deployment without clearing `current_deployment_id` or marking the new current deployment
    `rolled_back`.
- **Regression cases added**
  - Core: `beta_candidate_selection_must_be_contiguous_in_merge_history` and beta manifest
    unverified/unreviewed/duplicate-commit assertions.
  - Isolated provider: `candidate_provider_requests_fail_closed_on_unverified_or_noncontiguous_selection`
    and `provider_rollback_dispatches_exact_target_and_watchtower_supersede_rollback_is_exact`.
  - Real PostgreSQL + explicit test provider:
    `selective_candidate_regressions_current_snapshot_supersede_and_rollback` covers noncontiguous
    A+C/B selection rejection, unverified/review-rejected candidates at freeze and promotion/direct
    trigger, superseding beta and production deployments dropping stale task visibility, current
    production rollback restoring visibility, and rollback idempotent replay preserving current
    state.

### Attempt 7 check output

Executed against isolated local PostgreSQL 17.12 (`TEST_DATABASE_URL`/`DATABASE_URL` =
`postgres://atrium@127.0.0.1:55432/atrium_test`), no live deployments and no network calls.

```bash
cargo fmt --all -- --check
# exit 0

cargo clippy --workspace --all-targets -- -D warnings
# exit 0 (Finished dev profile)

cargo test -p atrium-core environments
# 10 passed; 0 failed

cargo test -p atrium-contracts
# 54 lib + all contract integration suites passed (incl. schema freshness)

cargo test -p atrium-server --lib environments
# 11 passed; 0 failed (provider adapters + new candidate/rollback regressions)

DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http -- --nocapture
# 5 passed; 0 failed
# environment_crud_rbac_provider_confirmation_idempotency_cancel_and_audit
# beta_candidate_production_approval_only_and_rollback
# checkout_sync_confirmation_auto_deploys_alpha_once_and_failure_is_visible
# operational_registry_rejects_simulated_fake_provider
# selective_candidate_regressions_current_snapshot_supersede_and_rollback

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)
# exit 0

(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 1 file / 7 tests passed

(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)
# 46 passed test files / 3 failed; 382 passed tests / 4 failed (same pre-existing
# baseline failures as attempt 5, unrelated to AT-S16):
# - tests/board-attention.test.tsx: 2 (old "Switch project" label / Czech attention fixture)
# - tests/notifications-ui.test.tsx: 1 (old Settings button name)
# - tests/runtime-shell.test.tsx: 1 (old role=option project switcher expectation)
# The focused AT-S16 suite passes inside that full run.

(cd packages/tokens && npm test)
# 50 passed

(cd packages/annotations && npm test)
# 41 passed

(cd packages/ui && npm test)
# 7 files / 53 tests passed

(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw color literals only in unchanged
# tests/p6_03_hub_theme.test.tsx
```

Complete Rust workspace suite:

```bash
DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets
# exit 0; every test binary/test result ok, 0 failed
# (An earlier concurrent run hit two unrelated pre-existing timing flakes:
#  p2_01_events_completion_db recover_expired and p4_02_orchestrator
#  JoinHandle polled after completion; both passed isolated immediately and the
#  complete workspace rerun above exited 0.)
```

### Attempt 5 check output

```bash
cargo fmt --all -- --check
# exit 0

cargo clippy --workspace --all-targets -- -D warnings
# exit 0 (Finished dev profile)

cargo test -p atrium-core environments
# 9 passed; 0 failed (environments::tests::*)

cargo test -p atrium-contracts
# lib 54 passed; all contract integration suites passed
# (includes SSH URL regression tests in updates::tests)

cargo test -p atrium-server --lib environments
# 9 passed; 0 failed (provider adapters, fake isolation, signed requests, exact confirmation)

TEST_DATABASE_URL=... DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http -- --nocapture
# 4 passed; 0 failed; 0 ignored:
# environment_crud_rbac_provider_confirmation_idempotency_cancel_and_audit
# beta_candidate_production_approval_only_and_rollback
# operational_registry_rejects_simulated_fake_provider
# checkout_sync_confirmation_auto_deploys_alpha_once_and_failure_is_visible

TEST_DATABASE_URL=... DATABASE_URL=... cargo test -p atrium-server \
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db
# 9 passed; 3 passed; 2 passed; 0 failed

(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx \
  --reporter=verbose --testTimeout=20000)
# 7 passed; 0 failed

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)
# exit 0

(cd apps/desktop && npx vitest run --reporter=verbose --maxWorkers=4 --testTimeout=20000)
# Test Files 3 failed | 46 passed (49); Tests 4 failed | 382 passed (386)
# The 4 failures are pre-existing baseline failures reproduced identically by checking out
# c4cb648's apps/desktop/src + tests and running the same files:
# - board-attention.test.tsx: 2 tests (hardcoded old label/role expectations)
# - notifications-ui.test.tsx: 1 test (old Settings button name)
# - runtime-shell.test.tsx: 1 test (old project option expectation)
# With default maxWorkers the full suite also saw 4 additional 5s timeouts under load;
# the focused AT-S16 suite passes both ways.

(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw color literals only in
# tests/p6_03_hub_theme.test.tsx (unchanged baseline test fixtures)
```

## Attempt 8 review-feedback evidence

Review feedback addressed:

- **Secret isolation closed**
  - `atrium-core::environments`: `is_secret_like_key` rejects authorization/cookie/session/bearer/
    header/`*_key` fields; `looks_like_raw_secret` rejects URL userinfo, fragments and sensitive
    query assignments (`token=`, `api_key=`, `password=`, ...) so credentialed provider configs
    fail validation before persistence or API echo.
  - `atrium-server::environments::provider`: `validate_provider_config_shape` enforces a
    provider-specific key whitelist, HTTP(S) URL validation, safe repository/workflow/ref values
    and rejects protected `main`/`master` refs; called on environment create/update in addition to
    core secret validation. `EnvSecretResolver` only resolves namespaced
    `env://ATRIUM_SECRET_*` / `env://ATRIUM_REF_*`, `secret://` -> `ATRIUM_SECRET_*` and `ref://`
    -> `ATRIUM_REF_*` (arbitrary process variables such as `DATABASE_URL` or bootstrap passwords
    are never resolvable). Test registries built with `with_fake` are fully isolated (no HTTP
    transport, no environment secret resolution). Generic webhook handles no longer persist
    `secret_ref`; only the environment's non-secret provider config stores the reference.
- **Production approval thresholds**
  - Additive migration `0037_environment_production_approvals.sql` creates append-only
    `environment_production_approvals` with unique `(deployment_id, approver_id)`.
  - Pure core `evaluate_production_approval_threshold` (1–10 required approvals, duplicate
    approver rejection, awaiting/threshold-reached outcome) plus new typed rule errors.
  - `deploy_production`: `required_approvals > 1` creates a durable `queued` deployment without
    dispatching the provider; each distinct human manager/owner session approval is recorded and
    audited (`environment.production_approval_recorded`); repeating the same account returns
    `409 conflict`; the provider is dispatched only once the threshold is reached and then audited
    as `environment.production_approved`. PATs, agent tokens and members remain denied.
- **Rollback success-only supersede**
  - `rollback_deployment` no longer marks the current deployment `rolled_back` or clears
    `current_deployment_id` at request time; the live deployment and task visibility stay intact
    while the rollback is queued/building/deploying. `apply_provider_report_in_tx` only marks the
    superseded deployment `rolled_back` and switches the environment pointer after provider/CI
    confirms the exact restored commit. Failed/cancelled rollbacks leave the current deployment
    live and visible.
- **New real-PostgreSQL + isolated-provider regressions**
  - `production_approval_threshold_requires_distinct_human_approvers`: two required approvals,
    queued first approval with no provider dispatch, duplicate same-manager rejection, member/PAT
    denial, distinct second manager dispatch and audit counts.
  - `unsuccessful_rollback_preserves_live_snapshot_and_task_visibility`: failed provider rollback
    leaves the previous deployment `succeeded`/current, rollback `failed` with no confirmed
    commit, and task deployment summaries honest for both tasks.
  - `overlapping_alpha_checkout_syncs_dispatch_exactly_once`: two concurrent claimed checkout-sync
    completions for the same reviewed commit produce exactly one alpha deployment and one
    `provider_dispatched` timeline event.
  - `secret_isolation_rejects_credentialed_provider_configs_and_keeps_refs_only`: rejects
    sensitive-query URL, credentialed URL, header/unknown-key configs and verifies refs-only
    persistence with no raw secret or secret reference in snapshots/provider handles/errors/audit/
    events.
  - Provider unit regression `provider_config_shape_is_whitelisted_and_test_registry_never_resolves_secrets_or_network`
    plus env-resolver allowlist assertions.
- **Desktop webhook configuration path**
  - `EnvironmentsPanel.tsx` now exposes and round-trips `webhook_url`, optional `status_url`,
    optional `cancel_url` and `image_repository` for `generic_webhook`, validates HTTP(S) URLs and
    strict `secret|env|vault|ref://` references before submitting, and displays production
    required-approval count. EN/CS catalog keys added.
  - New desktop test creates and edits a generic webhook environment with all fields and verifies
    invalid raw-secret reference rejection. Updated stale shell-label expectations in
    `board-attention.test.tsx`, `notifications-ui.test.tsx` and `runtime-shell.test.tsx` to match
    the current accessible UI so the complete desktop suite passes.

### Attempt 8 check output

Executed against isolated local PostgreSQL 17.12 on `127.0.0.1:55432` (`TEST_DATABASE_URL` /
`DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), no live deployments and no
network calls.

```bash
cargo fmt --all -- --check
# exit 0

cargo clippy --workspace --all-targets -- -D warnings
# exit 0

TEST_DATABASE_URL=... DATABASE_URL=... cargo test --workspace --all-targets
# exit 0; all 179 test binaries / integration suites reported ok, 0 failed
# (includes atrium-contracts schema freshness, core environment tests,
#  provider 12 tests and at_s16_environments_http 9 tests)

TEST_DATABASE_URL=... DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http -- --nocapture
# 9 passed; 0 failed

cargo test -p atrium-server --lib environments
# 12 passed; 0 failed

cargo test -p atrium-core environments
# 11 passed; 0 failed

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)
# exit 0

(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 8 passed

(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)
# 49 test files passed; 387 tests passed; 0 failed

(cd packages/tokens && npm test)
# 50 passed

(cd packages/annotations && npm test)
# 41 passed

(cd packages/ui && npm test)
# 7 files / 53 tests passed

(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw color literals only in unchanged
# tests/p6_03_hub_theme.test.tsx
```

## Attempt 9 review-feedback evidence

Review feedback addressed:

- **Approval-pending refresh path closed**
  - `refresh_deployment` rejects any deployment whose immutable snapshot still has
    `approval_pending = true` with `409 conflict` before polling the provider or writing any
    deployment/environment state; it remains `queued` with an empty `provider_handle` and no
    `current_deployment_id` until the distinct human approval threshold is reached.
  - Cancelling a queued approval-pending production request skips the provider call entirely.
  - Regression in `production_approval_threshold_requires_distinct_human_approvers`: refresh after
    the first of two approvals returns conflict, deployment stays queued, provider handle stays
    `{}`, no `provider_dispatched` timeline event and production current pointer stays null.
- **Provider confirmation bound to the actual dispatch**
  - Every provider dispatch persists a handle bound to the exact provider, `deployment_id`,
    `environment_id`, commit sha/tag and `dispatched: true`; `refresh_deployment`,
    `confirm_provider_success`, provider `poll`/`cancel` and the dispatch persistence path reject
    un-dispatched `{}` or mismatched/tampered handles with `dispatch_handle_mismatch` /
    `dispatch_provider_mismatch` before any success transition.
  - Gitea Actions status polling follows the dispatched `run_id` and ignores older successful
    runs for the same commit; generic webhook polling applies the same run-id binding. Gitea
    `status_url` from a persisted handle must still equal the validated configured URL.
  - Regressions: provider unit test with a successful decoy run (id 8) and the actual dispatched
    run (id 42) still running; tampered handle/different deployment handle/fake `{}` handle
    rejected; HTTP integration test with a second deployment whose persisted handle
    `deployment_id` is tampered cannot confirm success and leaves `current_deployment_id` on the
    previously confirmed deployment.
- **Distinct alpha commits retained during active deployments**
  - Additive idempotent migration `0038_environment_pending_alpha_deployments.sql` stores distinct
    reviewed default-branch commits confirmed by checkout sync while an alpha deployment is
    already active (unique per environment/commit and environment/idempotency key).
  - `auto_deploy_alpha_after_checkout_sync_in_tx` enqueues (and audits
    `environment.alpha_auto_deploy_deferred`) instead of dropping commits that hit the active
    deployment concurrency guard; `drain_pending_alpha_deployments_in_tx` dispatches retained
    commits FIFO at most once after the active deployment reaches a terminal status
    (`succeeded`/`failed`/`cancelled`, including cancellation), never touching beta/production.
  - Regression `alpha_auto_deploy_retains_distinct_commits_during_active_deployment`: A active,
    confirmed syncs for distinct B and C retain two pending rows with only one active deployment,
    then refreshing A -> B, refreshing B -> C, all three succeed with three dispatches and an
    empty pending queue.
- **Provider-returned URLs sanitized**
  - `sanitize_provider_url` accepts only bounded `http(s)` URLs without embedded credentials,
    fragments, control/whitespace characters or secret-like query keys; applied in provider
    response parsing/fallbacks and again in service dispatch/status application before persistence,
    events, audit and API output. Unsafe provider URLs are dropped rather than echoed.
  - Regressions: provider URL sanitizer assertions (javascript, userinfo, secret query, fragment,
    newline, overlong), Gitea dispatch/poll responses with credentialed and token-bearing URLs
    never leak into API responses or DB snapshot/provider_handle/external_run_url/error/events/
    audit, and dispatch falls back to the validated Gitea URL.
- **Docs updated**: `docs/runbooks/environments.md`, `docs/TESTING.md` and `docs/PLAN.md` describe
  the pending-alpha queue, approval-pending refresh conflict, dispatch-handle binding and URL
  sanitization.

## Attempt 10 verification-fix evidence

Previous attempt 9 failed the workspace verifier because `cargo test -p atrium-server --lib
environments` failed one provider unit test after dispatch-handle binding was tightened, and
`cargo clippy --workspace --all-targets -- -D warnings` reported three lints introduced by the
same changes. No production behavior was weakened:

- `atrium-server::environments::provider` test
  `fake_provider_never_reports_mismatched_commit_as_success` now dispatches each fake outcome
  request separately and polls with that request's own bound dispatch handle (previously it
  reused one request's handle for mismatch/fail/pending requests, which the new cross-dispatch
  handle-binding guard correctly rejects).
- `response_run_url` takes `Option<&str>` and `select_run_from_status` uses `if let` instead of a
  single-pattern `match` (clippy `needless_pass_by_value`, `single_match_else`);
  `at_s16_environments_http.rs` uses `ok_or` instead of `ok_or_else` for a plain enum value
  (clippy `unnecessary_lazy_evaluations`).

Checks rerun in this worktree against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`TEST_DATABASE_URL`/`DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), with no
live deployments, no network calls in tests and no real secrets:

```bash
cargo fmt --all -- --check
# exit 0

cargo clippy --workspace --all-targets -- -D warnings
# exit 0 (Finished dev profile)

cargo test -p atrium-core environments
# 11 passed; 0 failed

cargo test -p atrium-contracts
# 54 lib tests + all contract integration suites passed

cargo test -p atrium-server --lib environments
# 14 passed; 0 failed (includes fixed fake_provider_never_reports_mismatched_commit_as_success)

TEST_DATABASE_URL=... DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http -- --nocapture
# 11 passed; 0 failed

TEST_DATABASE_URL=... DATABASE_URL=... cargo test -p atrium-server \
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db
# 9 + 3 + 2 passed; 0 failed

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)
# exit 0

(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 8 passed

(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)
# 49 test files passed; 387 tests passed; 0 failed

(cd packages/tokens && npm test)       # 50 passed
(cd packages/annotations && npm test)  # 41 passed
(cd packages/ui && npm test)           # 7 files / 53 tests passed

(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw color literals only in unchanged
# tests/p6_03_hub_theme.test.tsx
```

## Attempt 11 review-feedback evidence

Review feedback addressed:

- **Approval-pending refresh path closed durably**
  - `deployment_awaiting_approval_in_tx` now inspects durable
    `environment_production_approvals` rows in addition to `snapshot.approval_pending`; both
    `refresh_deployment` and `cancel_deployment` use it. A queued production request whose
    snapshot flag was stale/tampered to `false` still returns `409 conflict` on refresh (no
    provider poll, no state/current-pointer changes), and cancellation skips the provider.
  - Configuration changes during multi-approval production requests bump `environments.revision`;
    `deploy_production` verifies the pending snapshot's `environment_revision` and
    `required_approvals` before recording another approval. A stale pending request returns
    `409 conflict` without adding approval rows, dispatching the provider or changing the handle;
    the stale request can be cancelled without provider calls and a fresh approval under the new
    configuration proceeds normally with a new idempotency key.
  - Real-PostgreSQL regression:
    `approval_pending_refresh_tamper_and_config_changes_close_production_gate`.
- **Provider confirmation bound to the actual dispatched run**
  - Gitea Actions and generic webhook dispatch require a provider run identifier
    (`missing_run_correlation` fails closed on the dispatch response instead of persisting an
    uncorrelatable building deployment).
  - `select_run_from_status` requires the persisted handle `run_id`; list and single-status
    responses must echo that run id and the exact deployed commit. Older same-commit runs,
    same-run/wrong-commit payloads, payloads without run ids and uncorrelated lists are never
    selected/confirmed. Gitea status/cancel additionally verify handle base URL/repository/
    workflow/ref binding; generic webhook poll verifies the handle status URL matches configured
    provider config and generic cancel validates the dispatch handle; `validate_dispatch_handle`
    also binds `image_tag`.
  - Provider unit regression: `missing_run_correlation_fails_closed_and_never_confirms_another_run`.
- **Provider-returned URLs sanitized everywhere**
  - `validate_http_url` uses the same sanitizer as persisted provider URLs (rejecting
    credential/userinfo, fragment, control/whitespace, overlong and secret-query URLs).
    Generic webhook external-run fallback is sanitized instead of copied raw; Gitea cancel
    handle fallback is sanitized; provider URLs remain sanitized again in `parse_status_report`,
    `response_run_url`, dispatch persistence and status application.
- **Distinct alpha commits retained while active**
  - Existing pending-alpha queue/dispatch behavior is re-verified with repeat delivery of an
    already-pending commit via a separate merged task (idempotent, no duplicate pending row or
    second active deployment) in
    `alpha_auto_deploy_retains_distinct_commits_during_active_deployment`.
- **Recovery after dispatch persistence failure**
  - `dispatch_queued_deployment_in_tx` persists the provider dispatch result inside a savepoint.
    If persistence fails after the provider was triggered, it rolls back only that savepoint and
    durably records the deployment as `failed` with `provider_dispatch_persistence_failed`,
    `provider_status = dispatch_persistence_failed`, and the normal failed event/audit/timeline.
    Replaying the same `Idempotency-Key` returns the failed deployment without triggering the
    provider again; after persistence is healthy a new idempotency key dispatches and confirms.
  - Real-PostgreSQL regression:
    `dispatch_persistence_failure_records_failure_and_replay_never_duplicates_trigger` (injects a
    real PostgreSQL BEFORE UPDATE trigger failure on the `queued -> building` persistence, then
    drops it and completes a second deployment through the Gitea fixture).
- **Docs**: runbook, `docs/TESTING.md` and `docs/PLAN.md` updated for durable approval checks,
  stale pending invalidation, run correlation/URL sanitization and dispatch persistence recovery.

### Attempt 11 checks

Executed in this worktree against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), with no
live deployments, no network calls and no real secrets:

```bash
cargo fmt --all -- --check
# exit 0

cargo clippy --workspace --all-targets -- -D warnings
# exit 0 (also fixed a one-line pre-existing dev-sync lint in atrium-worker worktree/git.rs)

cargo test -p atrium-server --lib environments
# 15 passed; 0 failed

cargo test -p atrium-core environments
# 11 passed; 0 failed

cargo test -p atrium-contracts
# 54 lib tests + all contract integration suites passed

DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http -- --nocapture
# 13 passed; 0 failed (real PostgreSQL; includes the new approval/config-change and
# dispatch-persistence-failure regressions)

DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server \
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db
# 9 + 3 + 2 passed; 0 failed
```

Desktop tests were not re-run in this worktree because no Node/npm runtime or
`apps/desktop/node_modules` is installed here; no desktop source or test files were changed by
attempt 11.

## Attempt 12 review-feedback evidence

Review feedback addressed:

- **Task attribution bound to persisted merge evidence**
  - Manual task deployments (`trigger_deployment` with `task_id`) only bind when the requested
    commit sha equals the task's latest persisted merge commit from `runs`; mismatched attribution
    is rejected with `422 validation_failed` (no deployment created) and the snapshot records the
    verified `task_id`/`task_merge_commit`.
  - Checkout-sync alpha auto-deployments (`auto_deploy_alpha_after_checkout_sync_in_tx`) attribute
    a task only when its latest merged run is `succeeded` with `verify_exit_code = 0`, the latest
    review decision is `approve`, and the persisted merge commit equals the confirmed remote head;
    otherwise the commit still deploys without false task attribution. Pending-alpha rows/audits
    use only the validated task id.
  - `task_deployment_summary` loads the task's persisted successful merged commits from `runs` and
    only counts direct deployment `task_id`/snapshot task ids when the deployment commit matches;
    candidate tasks count only when the manifest/candidate-task merge commit matches the task's
    persisted merge commit. Tampered deployment task references cannot mark a task deployed.
  - Real-PostgreSQL regression:
    `task_attribution_is_bound_to_persisted_merge_evidence_and_events_carry_task_ids`.
- **Frozen production confirmation targets**
  - Production request snapshots freeze the exact beta target (`beta_deployment_id`,
    `beta_environment_id`, `beta_commit_sha`, `beta_version_tag`,
    `beta_confirmed_commit_sha`, `source_ref`, version tag, candidate digest/manifest).
  - Continuing a pending multi-approval request verifies all frozen target fields against the
    loaded beta deployment (`frozen_production_target_matches`); a tampered or retargeted pending
    request returns `409 conflict` without adding approval rows, dispatching the provider or
    mutating the handle. A newer stable beta cannot be substituted into the old pending request.
  - Desktop production confirmation dialog freezes the visible target (`beta_deployment_id`,
    exact commit sha, version tag) when opened and submits that frozen target id, displaying it in
    the dialog (`data-production-confirm-target`). EN/CS catalog key added.
- **Fresh approval requests after cancellation**
  - Production approval requests without an explicit `Idempotency-Key` no longer replay a
    cancelled (or failed/rolled-back) deployment for the same stable beta target; they allocate a
    fresh idempotency key and create a new queued approval request. Explicit `Idempotency-Key`
    callers retain strict replay/conflict semantics.
- **Task summaries reconcile from actual server events**
  - Environment deployment request/status events now include `task_id` (nullable) and `task_ids`
    (direct task plus immutable candidate manifest tasks) derived from the persisted deployment;
    production snapshots copy the beta manifest so production/rollback events carry affected task
    ids too.
  - Desktop `RealtimeQueryBridge` reads real `task_id`/`task_ids` payloads and also invalidates
    the `["task-deployments"]` prefix on environment/checkout-sync events, so task deployment
    summaries refetch after candidate/rollback/multi-task events.
  - Regressions: server event payload assertions in the attribution test and desktop SSE
    reconciliation test updated to the real `task_ids` payload shape plus prefix invalidation.
- **Review retry checks re-verified**: approval-pending refresh/cancel closed, provider
  confirmation bound to dispatch handle/run, pending distinct alpha commits retained/dispatched
  FIFO, and provider-returned URLs sanitized remain covered by existing provider/HTTP regressions.

### Attempt 12 checks

Executed in this worktree against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), with no
live deployments, no network calls in tests and no real secrets:

```bash
cargo fmt --all -- --check
# exit 0

cargo clippy --workspace --all-targets -- -D warnings
# exit 0 (Finished dev profile)

cargo test -p atrium-core --lib environments
# 11 passed; 0 failed

cargo test -p atrium-contracts
# 54 lib tests + all contract integration suites passed (incl. SSH URL and schema freshness)

cargo test -p atrium-server --lib environments
# 15 passed; 0 failed (provider adapters, dispatch binding, URL sanitization, candidate/rollback)

DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http -- --nocapture
# 15 passed; 0 failed (real PostgreSQL; includes the two new attempt-12 regressions)

DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server \
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db
# 9 + 3 + 2 passed; 0 failed

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)
# exit 0

(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 8 passed

(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)
# 49 test files passed / 400 tests passed

(cd packages/tokens && npm test)       # 50 passed
(cd packages/annotations && npm test)  # 41 passed
(cd packages/ui && npm test)           # 7 files / 53 tests passed

(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw color literals only in unchanged
# tests/p6_03_hub_theme.test.tsx

DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets
# exit 0; all 179 test result suites reported ok, 0 failed
```


## Attempt 13 review-feedback evidence

- **Approval-pending refresh path closed for every queued production deployment**
  - `deployment_awaiting_approval` now treats every `queued` production deployment as pre-dispatch
    (dispatch moves to `building`/`failed` atomically with threshold completion), independent of
    mutable snapshot `approval_pending`/`required_approvals` values. Refresh and cancel never
    contact the provider for these rows; the desktop deployment timeline hides **Refresh status**
    for queued production rows and displays **Awaiting approval** while keeping cancel available.
  - Real-PostgreSQL regression extends
    `approval_pending_refresh_tamper_and_config_changes_close_production_gate` by tampering both
    `approval_pending=false` and `required_approvals=1`, asserting `409 conflict` with no status
    change, dispatch event or provider poll. Desktop regression:
    `hides refresh for approval-pending production deployments while keeping cancel available`
    plus EN/CS `environments.awaitingApproval`.
- **Provider confirmation bound to the actual dispatch record**
  - `ProviderStatusReport` now carries the provider `run_id`; `persist_dispatch_building_in_tx`
    records `dispatch_run_id` in the append-only `provider_dispatched` timeline event. Refresh,
    cancel and success confirmation compare the persisted handle run id, the append-only dispatch
    run id and the status report run id, and re-check the exact commit-derived `image_tag`
    binding. Gitea/webhook status success also requires `image_tag` evidence when an image
    repository is configured (`missing_image_tag_confirmation`).
  - Regressions:
    `provider_confirmation_is_bound_to_dispatch_and_untrusted_urls_are_sanitized` now also
    rewrites `provider_handle.run_id` to an older run (fails with `dispatch_run_mismatch`, no poll)
    and rewrites `image_tag` (fails with `dispatch_handle_image_mismatch`, no poll), plus provider
    unit coverage for missing image confirmation.
- **Provider-returned URL sanitization**
  - `sanitize_provider_url` now inspects decoded query pairs (`Url::query_pairs`) and rejects
    sensitive keys after normalization (including percent-encoded `%74oken`, `api_key`, `sig`,
    `auth`, `key`) and secret-like values. Regressions added in provider unit tests; unsafe
    provider-returned URLs remain dropped across API/persistence/events/audit.
- **Distinct alpha commits during active deployments**
  - Existing pending-alpha queue semantics are retained unchanged (unique per
    environment/commit, FIFO drain after terminal status, repeated sync idempotency) and covered
    by `alpha_auto_deploy_retains_distinct_commits_during_active_deployment`.
- **Candidate membership bound to the actual deployed candidate head commit**
  - Task deployment summaries now require the deployment commit to equal the frozen candidate
    head commit and the snapshot manifest digest/head/task merge commit to match the stored
    candidate; tampering a deployment commit or candidate reference cannot mark tasks deployed.
    New real-PostgreSQL regression:
    `candidate_membership_is_bound_to_actual_confirmed_head_commit`.
- **Live vs latest deployment in the environment list**
  - `EnvironmentView` additively exposes `current_deployment` alongside `last_deployment`; the
    desktop environment card renders separate **Live version** and **Last deployment** rows so a
    newer failed deployment never hides or contradicts the confirmed live version. Desktop
    regression: `distinguishes live deployment state from a newer failed deployment in the
    environment list`.
- **Failed/cancelled rollback retry**
  - `rollback_deployment` allocates a fresh idempotency key for a failed/cancelled/rolled-back
    rollback attempt when no explicit `Idempotency-Key` is supplied, while active/succeeded
    replays remain idempotent. The failed-rollback real-PostgreSQL regression now also retries the
    same target after fixing the provider (succeeds and supersedes the live deployment) and after
    cancelling a rollback attempt.
- **Docs**: runbook, `docs/TESTING.md` and `docs/PLAN.md` updated.

### Attempt 13 checks

Executed in this worktree (no live deployments, no network/provider calls, no real secrets):

```bash
cargo fmt --all -- --check            # exit 0
cargo clippy --workspace --all-targets -- -D warnings   # exit 0
cargo check --workspace --all-targets # exit 0 (all test targets compile)
cargo test -p atrium-core environments
cargo test -p atrium-contracts
cargo test -p atrium-server --lib environments
```

Real-PostgreSQL `at_s16_environments_http` and desktop Vitest runs were not executable in this
worktree because no local PostgreSQL server/binary and no Node/npm runtime are installed; the new
SQL/UI regressions are included in the committed test suites and compile (`cargo check
--workspace --all-targets`).

## Attempt 15 review-feedback evidence

- **Candidate selection cannot silently include unselected predecessors**
  - `atrium-core::environments::validate_candidate_selection_contiguous` now requires the selected
    tasks to be a contiguous prefix of persisted merge history (`first == 0` and no gaps), not
    merely contiguous between the first and last selected task. Selecting a later task (for
    example B or C alone, or B + C while A is already merged) fails with
    `CandidateSelectionGap` ("... include all merged predecessors ...").
  - Server candidate freeze already runs `validate_candidate_selection_contiguous` against all
    persisted merged history; promotion and direct candidate trigger re-run it inside
    `verify_frozen_candidate_in_tx` after loading the frozen manifest, so a tampered/legacy
    manifest that omits a merged predecessor is rejected before any deployment row/dispatch.
  - Core regressions: updated
    `beta_candidate_selection_must_be_contiguous_in_merge_history` (A/B/C prefix rules, B alone,
    B+C, C alone, A+C gap all rejected) plus new
    `beta_candidate_selection_rejects_unselected_predecessor_after_candidate_head_shifts`.
  - Real-PostgreSQL promotion regressions in
    `selective_candidate_regressions_current_snapshot_supersede_and_rollback`:
    freeze rejects only-C and B+C selections with `409 conflict` citing contiguous predecessors;
    a frozen A+B+C candidate tampered to drop A from its manifest fails promotion with
    `409 conflict` and direct candidate trigger also fails, leaving zero deployment rows for that
    candidate. Existing candidate flows now select contiguous prefixes (A, A+B, A+B+C+D) and the
    production supersede assertion reflects that a prefix candidate includes its predecessors.
  - Fixed the attempt-13 `candidate_membership_is_bound_to_actual_confirmed_head_commit`
    regression SQL tamper to update both `commit_sha` and `confirmed_commit_sha` so it satisfies
    the confirmed-success CHECK constraint while still testing mismatch against the frozen
    candidate head.

### Attempt 15 checks

Executed in this worktree against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), with no
live deployments, no network calls in tests and no real secrets:

```bash
cargo fmt --all -- --check
# exit 0

cargo clippy --workspace --all-targets -- -D warnings
# exit 0 (Finished dev profile)

cargo test -p atrium-core --lib environments
# 12 passed; 0 failed

cargo test -p atrium-contracts
# 54 lib tests + all contract integration suites passed

cargo test -p atrium-server --lib environments
# 15 passed; 0 failed (provider adapters, dispatch binding, URL sanitization, candidate/rollback)

DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http
# 16 passed; 0 failed (real PostgreSQL; 0 ignored/skipped)

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)
# exit 0

(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 1 file / 10 tests passed

(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)
# 49 test files / 402 tests passed

(cd packages/tokens && npm test)       # 50 passed
(cd packages/annotations && npm test)  # 41 passed
(cd packages/ui && npm test)           # 7 files / 53 tests passed

(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw color literals only in unchanged
# tests/p6_03_hub_theme.test.tsx

DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets
# exit 0; all workspace test suites passed, 0 failed
```

## Attempt 16 review-feedback evidence

- **Reclassified custom environments cannot establish production eligibility**
  - Every deployment snapshot now binds the environment kind that actually requested it
    (`snapshot.environment_kind`, written authoritatively in `insert_deployment_request_in_tx`).
    Both production eligibility queries (`deploy_production` latest-stable-beta lookup and
    `production_target`) require `d.snapshot->>'environment_kind' = 'beta'` in addition to the
    environment currently being `beta` and the deployment being its confirmed current snapshot.
    Reclassifying a previously deployed custom environment to `beta` leaves its older custom
    deployment ineligible (`latest_stable_beta: null`, production approval rejected with `409
    conflict`).
  - Real-PostgreSQL regression:
    `reclassifying_deployed_custom_environment_cannot_become_stable_beta_for_production`.
- **Candidates containing new changes remain possible after 200 merges**
  - `MAX_CANDIDATE_TASKS` raised from 200 to 1000 and additive migration
    `0039_environment_manifest_capacity.sql` widens `environment_candidates.manifest` and
    `environment_deployments.snapshot` check limits to 4 MiB so contiguous prefix manifests
    containing more than 200 merged tasks and their server verification evidence can be frozen,
    promoted and snapshotted.
  - Real-PostgreSQL regression:
    `beta_candidate_can_include_new_changes_after_two_hundred_merges` freezes a 200-task prefix and
    then freezes a 201-task candidate including the new 201st merge, asserting the manifest head
    and stored server verification entry count.
- **Desktop beta selection beyond the first 100 tasks**
  - The beta candidate picker now follows board `next_cursor` pages until the done lane is fully
    loaded (bounded loop with cursor cycle protection) instead of stopping at the first 100 tasks.
  - Desktop regression: `paginates done tasks so beta selection works beyond the first 100 tasks`
    serves two pages (100 + 1), selects the 101st task and verifies it is submitted in
    `task_ids`.
- **Review retry checks retained**: approval-pending refresh/cancel closure, dispatch-bound
  provider confirmation, pending distinct alpha commits, provider URL sanitization, real-PG SSH
  URL regressions and candidate-selection regressions remain covered by the existing provider,
  core/contract and real-PostgreSQL suites.
- **Docs**: runbook, `docs/PLAN.md` and `docs/TESTING.md` updated for snapshot environment-kind
  eligibility, candidate capacity and paginated picker behavior.

### Attempt 16 checks

Executed in this worktree (no Node/npm runtime or local PostgreSQL binary is installed in this
sandbox, so desktop Vitest and real-PostgreSQL execution could not run here; the new tests are
compiled and the real-PostgreSQL test binary compiles):

```bash
cargo fmt --all -- --check                                   # exit 0
cargo check -p atrium-core -p atrium-contracts -p atrium-server --all-targets  # exit 0
cargo clippy --workspace --all-targets -- -D warnings        # exit 0
cargo test -p atrium-core --lib environments                 # 12 passed
cargo test -p atrium-contracts                               # 54 lib + all integration suites passed
cargo test -p atrium-server --lib environments               # 15 passed
cargo test -p atrium-server --test at_s16_environments_http  # compiles; 18 tests skip cleanly without TEST_DATABASE_URL
```

## Attempt 17 review-feedback evidence

- **Rollback provenance gap closed**
  - `rollback_deployment` snapshots now carry the target deployment's original
    `environment_kind` provenance (explicit `null` when legacy rows have none) plus its
    manifest/candidate-digest/beta provenance fields; `snapshot_with_environment_kind` only fills
    an absent key. Rolling back on an environment reclassified from `custom`/`alpha` to `beta`
    therefore cannot launder the restored custom/alpha snapshot into a production-eligible stable
    beta snapshot, and legacy rows without provenance stay fail-closed.
  - Extended the real-PostgreSQL regression
    `reclassifying_deployed_custom_environment_cannot_become_stable_beta_for_production`: two
    custom deployments are confirmed, the pre-deployment revision is rejected as stale
    (`409 revision_conflict`), reclassification uses the fetched current revision, production
    projection/approval of the reclassified current deployment is rejected, and rolling back to
    the earlier custom deployment preserves `snapshot.environment_kind = "custom"` while the
    production target stays `null` and approval remains a `409 conflict`.
- **Stale-revision regression corrected**
  - The regression no longer sends the pre-deployment revision after confirmed deployments bumped
    the environment revision; it explicitly asserts the stale revision is rejected and then uses
    the fresh revision. `environment_crud_rbac_provider_confirmation_idempotency_cancel_and_audit`
    still verifies revision 1 -> 2 update semantics on an untouched environment.
- **Desktop TypeScript check fixed**
  - The beta-picker pagination regression now narrows the 101st card before building the mocked
    board response (`items: [lastDoneCard]`, `task_ids: [lastDoneCard.id]`), fixing the
    `noUncheckedIndexedAccess` TS2322 error in `apps/desktop/tests/at-s16-environments.test.tsx`
    so `tsc -p tsconfig.json --noEmit` passes.
- **Review retry checks retained**: approval-pending refresh/cancel closure, dispatch-bound
  provider confirmation, pending distinct alpha commits FIFO drain, provider-returned URL
  sanitization, candidate selection/attribution/rollback regressions and SSH URL validation remain
  covered by the core/contract/provider/real-PostgreSQL suites and all passed below.

### Attempt 17 checks

Executed in this worktree against isolated local PostgreSQL 17.12 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`) with the
explicitly injected isolated fake/Gitea-fixture providers, and Node v24.15.0 for desktop checks
(no live deployments, no network calls in tests, no real secrets):

```bash
cargo fmt --all -- --check                                   # exit 0
cargo clippy --workspace --all-targets -- -D warnings        # exit 0 (Finished dev profile)
cargo test -p atrium-core --lib environments                 # 12 passed; 0 failed
cargo test -p atrium-contracts                               # 54 lib + all integration suites passed (0 failed)
cargo test -p atrium-server --lib environments               # 15 passed; 0 failed
DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http           # 18 passed; 0 failed (real PostgreSQL + fake provider)
DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server \
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db
# 9 + 3 + 2 passed; 0 failed

(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)       # exit 0
(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 1 file / 11 tests passed
(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)
# 49 test files / 403 tests passed; 0 failed
(cd packages/tokens && npm test)                             # 50 passed; 0 failed
(cd packages/annotations && npm test)                        # 41 passed; 0 failed
(cd packages/ui && npm test)                                 # 7 files / 53 tests passed; 0 failed
(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw color literals only in unchanged
# tests/p6_03_hub_theme.test.tsx

DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets
# exit 0; 179 test result suites all ok, 0 failed
```

## Attempt 18 review-feedback evidence

- **Production reclassification authorization gap closed**
  - `update_environment` refuses changing an environment to `kind = production` when it already
    has any deployment history (`409 conflict`), so a beta/custom/alpha environment with a live or
    historical deployment can never silently become the production environment/current deployment
    without the explicit `deploy_production` human approval flow on a dedicated production
    environment.
  - Defense in depth: `production_target` only projects a production-provenance current deployment
    and previous succeeded rollback candidate (`snapshot.environment_kind = "production"`),
    `rollback_deployment` on production rejects targets without production provenance, and task
    deployment summaries do not present non-production-provenance deployments as deployed on a
    production environment.
  - Real-PostgreSQL regression:
    `reclassifying_deployed_environment_into_production_is_rejected` confirms a beta candidate
    deployment and a custom deployment, then verifies both reclassification PATCH attempts fail
    with conflict, the environments keep their original kind/current deployment, the beta snapshot
    provenance stays `beta`, and production has zero deployments.
- **Concurrent rollback authorization gap closed**
  - `rollback_deployment` now re-authorizes capability, PAT scope/read-only/allowlist and
    human-session requirements inside the transaction after locking the environment row, instead
    of trusting the HTTP handler's pre-check that read the environment kind before the lock. A
    concurrent reclassification to production therefore cannot let a member/PAT rollback bypass
    `environment:approve` + human-session requirements.
  - Real-PostgreSQL regression:
    `concurrent_reclassification_to_production_rejects_member_rollback` holds an uncommitted
    production reclassification row lock while a member rollback request passes the HTTP pre-check
    and blocks on the environment row; after the reclassification commits the rollback returns
    `403 forbidden`, creates no deployment and leaves both succeeded deployments/current pointer
    untouched.
- **Provider credential destination isolation closed**
  - Gitea poll/cancel validate the persisted dispatch handle destination (base URL, repository,
    workflow, ref, status URL) against the current provider config before resolving or sending the
    runtime token; generic webhook poll/cancel validate handle webhook/status/cancel URLs against
    the configured destinations before sending signed status/cancel requests. Reconfigured
    destinations or tampered handles fail closed (`dispatch_handle_mismatch` /
    `invalid_config: status_url`) with no extra request. `HttpRequestTemplate` Debug output
    redacts credential headers.
  - Isolated provider regression:
    `provider_credentials_never_follow_reconfigured_or_tampered_destinations` covers Gitea and
    generic webhook after dispatch/config reconfiguration and handle tampering, asserting only the
    original dispatch request was ever sent and Debug output contains no secret.
- **Approval-pending refresh closure and alpha pending FIFO retained/hardened**
  - Every persisted `queued` deployment is treated as pre-dispatch awaiting approval for refresh
    (409 conflict) and cancel (no provider call), independent of snapshot flags or environment
    kind; the existing approval regression additionally reclassifies the pending environment and
    tampers the snapshot flag before asserting 409/no dispatch.
  - `auto_deploy_alpha_after_checkout_sync_in_tx` drains older pending alpha commits before
    evaluating a newly confirmed sync, so a newer sync cannot jump ahead of a pending older commit
    when the environment is idle; new real-PostgreSQL regression
    `pending_alpha_commits_drain_before_newer_sync_and_keep_fifo_order` verifies FIFO ordering.
  - Checkout-sync completion wraps the alpha auto-deploy hook in a savepoint so a hook error cannot
    poison the confirmed sync transaction.
- **Verification executed in this worktree** (isolated local PostgreSQL 17.12 on
  `127.0.0.1:55432`, injected isolated fake/Gitea-fixture providers; Node v24.24.0 for desktop;
  no live deployments/network/secrets):

```bash
cargo fmt --all -- --check                                   # exit 0
cargo clippy --workspace --all-targets -- -D warnings        # exit 0
cargo test -p atrium-core --lib environments                 # 12 passed; 0 failed
cargo test -p atrium-contracts                               # 54 lib + all contract suites passed
cargo test -p atrium-server --lib environments               # 16 passed; 0 failed
DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http           # 21 passed; 0 failed (real PostgreSQL)
DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server \
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db
# 9 + 3 + 2 passed; 0 failed
(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)       # exit 0
(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 1 file / 11 tests passed
(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)
# 49 test files / 403 tests passed; 0 failed
(cd apps/desktop && npm run lint:colors)
# AT-S16 files clean; 17 pre-existing raw literals only in unchanged p6_03_hub_theme.test.tsx
(cd packages/tokens && npm test)                             # 50 passed; 0 failed
(cd packages/annotations && npm test)                        # 41 passed; 0 failed
(cd packages/ui && npm test)                                 # 7 files / 53 tests passed; 0 failed
```


## Attempt 20 review-feedback evidence

Review feedback addressed with fresh real-PostgreSQL, provider, desktop, fmt, clippy and
workspace verification:

- **Approval-pending refresh path closed durably**
  - `deployment_awaiting_approval_in_tx` treats any `queued` deployment, any
    `snapshot.approval_pending = true` deployment, and any approval-scoped deployment whose durable
    `environment_production_approvals` count is below the frozen `required_approvals` threshold as
    pre-dispatch (returns `409 conflict` on refresh, skips provider on cancel). Rollback
    deployments are excluded because they carry their own human-session approval path and copy
    beta lineage for task visibility only.
  - `apply_provider_report_in_tx` also refuses provider success confirmation when durable
    production approvals are below the frozen threshold (`production_approvals_missing`).
  - New regression in `approval_pending_refresh_tamper_and_config_changes_close_production_gate`:
    a pending request whose status is tampered to `building` with `approval_pending=false` but only
    one durable approval of two still returns `409 conflict` with no dispatch/state advance.
  - Desktop `isProductionApprovalPending` now hides refresh for any `queued` deployment or
    `snapshot.approval_pending=true` regardless of current/reclassified environment kind; new
    desktop regression `hides refresh for queued deployments even after environment kind changes`.
- **Provider confirmation bound to immutable dispatch identity**
  - `persist_dispatch_building_in_tx` writes `dispatch_identity` (version 1: provider, deployment
    id, environment id, exact commit, version tag, image tag, run id) into the append-only
    `provider_dispatched` event alongside `dispatch_run_id`.
  - `dispatch_identity_error` compares the persisted handle and deployment against that immutable
    identity (failing closed with `dispatch_identity_missing` for legacy unbound events); refresh,
    cancel and `confirm_provider_success` use it. `ProviderStatusReport` now carries the reported
    `image_tag`, and confirmation requires it to match the dispatched image tag even if provider
    config later removes `image_repository`.
  - New real-PostgreSQL regression
    `provider_confirmation_binds_immutable_dispatch_identity_when_config_changes` verifies the
    persisted identity fields, removes `image_repository` after dispatch, serves a success status
    without image tag, and asserts the deployment fails with `missing_image_tag_confirmation`,
    stays unconfirmed, never updates `current_deployment_id`, strips an AWS-key URL and leaks no
    secret.
- **Distinct alpha commits retained during active deployments**
  - Pending-alpha insertion and FIFO drain skip a commit that already has a deployment in the same
    environment (even with a different idempotency key/version tag), so distinct commits are kept
    while a duplicate active manual deployment is never queued again.
  - Extended `alpha_auto_deploy_retains_distinct_commits_during_active_deployment` with a manual
    D deployment active while checkout sync confirms D: zero pending rows, one D deployment before
    and after confirmation.
- **Provider-returned URLs sanitized**
  - `sanitize_provider_url` rejects backslashes and unsafe schemes, inspects decoded query keys in
    compact form (catching case/separator/percent variants of token/secret/password/credential/
    signature/auth/session/JWT/access-key/secret-key/private-key/cookie), and returns the
    parser-normalized URL instead of the raw provider string. Core `looks_like_raw_secret` adds
    the same compact query-key detection and AWS/JWT/slack-like token prefixes.
  - Provider unit sanitizer regressions cover `AWSAccessKeyId`, `key`, `accessKey`, `secret_key`,
    `x-amz-signature`, `AKIA...`, `eyJ...`, backslash/@, `ftp:`, `data:` and fragments; PG identity
    regression verifies an AWS-key URL is never echoed/persisted.

### Attempt 20 checks

Executed in this worktree against isolated local PostgreSQL 17.12 on `127.0.0.1:55434`
(`TEST_DATABASE_URL`/`DATABASE_URL` = `postgres://atrium@127.0.0.1:55434/postgres`), isolated
fake/Gitea-fixture providers, Node v24.15.0 for desktop, no live deployments/network/secrets:

```bash
cargo fmt --all -- --check                                   # exit 0
cargo clippy --workspace --all-targets -- -D warnings        # exit 0
cargo test -p atrium-core --lib environments                 # 12 passed; 0 failed
cargo test -p atrium-contracts                               # 54 lib + all contract suites passed
cargo test -p atrium-server --lib environments               # 16 passed; 0 failed
DATABASE_URL=... TEST_DATABASE_URL=... cargo test \
  -p atrium-server --test at_s16_environments_http           # 22 passed; 0 failed
(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)       # exit 0
(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)
# 1 file / 12 tests passed; 0 failed
DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets
# exit 0; all workspace test suites passed; 0 failed
```

## Attempt 21 review-feedback hardenings

- **Approval-pending refresh closure**
  - Added `deployment_approval_requirement_in_tx`: approval-scoped detection also includes durable
    `environment_production_approvals` rows; effective threshold is the maximum of the frozen
    snapshot threshold, append-only `approval_recorded` event evidence, and (when no
    `provider_dispatched` event exists) the live environment threshold. Refresh, cancel and
    provider-success confirmation all use this durable requirement.
  - Extended the real-PostgreSQL `approval_pending_refresh_tamper_and_config_changes_close_production_gate`
    regression with tampered `building` status + lowered snapshot threshold (`required_approvals=1`
    while live/recorded is 2) and snapshot approval keys stripped entirely; both return `409
    conflict` with no provider dispatch or state advance.
  - Desktop `isProductionApprovalPending` additionally treats `required_approvals > 1` with
    missing/insufficient `approval_count` as pending; regression
    `hides refresh when the frozen approval threshold is still unmet after flag tamper`.
- **Dispatch-confirmation binding**
  - Fixed `dispatch_identity_error` so a recorded dispatch event with a missing `run_id` no longer
    returns `None` through early `?`; missing run id or non-v1/legacy identity fails closed with
    `dispatch_identity_missing`. New service unit regression
    `dispatch_identity_fails_closed_when_recorded_run_or_version_is_missing`.
- **Distinct alpha commits**
  - `update_environment` now drains retained `environment_pending_alpha_deployments` inside the
    update transaction when an alpha auto environment becomes active/eligible, so retained commits
    are not stranded after disable/re-enable. Extended the real-PostgreSQL FIFO regression to
    assert the older commit dispatches immediately on re-enable and the newer sync is retained
    behind it.
- **Provider URL sanitization**
  - `sanitize_provider_url` now percent-decodes and validates path segments (rejecting secret-like
    segments/tokens, sensitive path keys, matrix params and embedded-credential patterns) and
    query values (protocol-relative/embedded-credential URLs, decoded secret patterns), plus
    `pass`/`pwd` query keys. Provider unit sanitizer regressions extended accordingly.
  - Desktop uses `safeExternalLink` so non-http(s) or credential-bearing provider/environment URLs
    render as inert text (`data-unsafe-provider-url`/`data-unsafe-environment-url`) instead of
    anchors; desktop regression `does not render unsafe provider or environment URLs as links`.

### Attempt 21 checks

Executed in this worktree against isolated local PostgreSQL 17.12 on `127.0.0.1:55434`
(`TEST_DATABASE_URL`/`DATABASE_URL` = `postgres://atrium@127.0.0.1:55434/postgres`), isolated
fake/Gitea-fixture providers, Node v24.24.0 for desktop, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo test -p atrium-server --lib environments::` — 17 passed (16 provider + 1 service unit).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http`
  — 22 passed.
- `(cd apps/desktop && npm test -- tests/at-s16-environments.test.tsx)` — 14 passed.
- `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test --workspace --all-targets` (real PostgreSQL 17.12) — all suites passed, 0 failed.
- `(cd apps/desktop && npm test -- --testTimeout=20000)` — 49 files / 406 tests passed.
- `cargo test -p atrium-core --lib environments` — 12 passed; `cargo test -p atrium-contracts` — all passed.
- `lint:colors` still reports only the 17 pre-existing raw literals in unchanged
  `tests/p6_03_hub_theme.test.tsx`; `tests/at-s16-environments.test.tsx` has 0 findings.


## Attempt 22 review-feedback hardenings

- **Approval-pending refresh closure**
  - `deployment_approval_requirement_in_tx` now treats non-rollback production provenance
    (`environments.kind = 'production'` or `snapshot.environment_kind = 'production'`) as
    approval-scoped even when every snapshot approval key was stripped and zero durable approval
    rows exist; it falls back to the live environment threshold whenever frozen/recorded threshold
    evidence is absent.
  - Extended the real-PostgreSQL `approval_pending_refresh_tamper_and_config_changes_close_production_gate`
    regression with a production deployment row whose snapshot is `{}` and which has zero durable
    approval rows: refresh returns `409 conflict`, leaves status `building` and emits no
    `provider_dispatched` event.
  - Desktop `isProductionApprovalPending` hides refresh for production-provenance deployments whose
    snapshot lost every approval key, while excluding production rollbacks (which carry their own
    human-session approval path). New desktop regressions cover both the stripped-snapshot hide
    and the rollback refresh availability.
- **Provider confirmation bound to the actual dispatch**
  - `persist_dispatch_building_in_tx` stores the complete immutable `handle` snapshot in
    `dispatch_identity`, and `dispatch_identity_error` requires the current mutable
    `provider_handle` to equal that snapshot (legacy identity without the snapshot fails closed
    with `dispatch_identity_missing`). Rewriting destination URLs/repository/workflow even when
    `provider_config` is rewritten to match now fails with `dispatch_handle_mismatch` before any
    authenticated poll/cancel request.
  - New real-PostgreSQL regression
    `provider_confirmation_rejects_rewritten_destination_even_when_config_matches` rewrites both
    `environments.provider_config.base_url` and the mutable handle base/status URLs, asserts no
    extra provider request is sent, deployment fails `dispatch_handle_mismatch`, stays unconfirmed
    and never updates `current_deployment_id`. Service unit regression covers missing handle
    snapshot and destination rewrite.
- **Distinct alpha commits retained during active deployments**
  - Added additive migration `0040_environment_pending_alpha_sequence.sql` with a monotonic
    identity `queue_seq` on `environment_pending_alpha_deployments`; FIFO draining orders by
    `queue_seq, created_at, id` so commits retained in the same clock tick keep exact arrival
    order.
  - Extended `alpha_auto_deploy_retains_distinct_commits_during_active_deployment` to assert the
    two retained commits dispatch deterministically as MERGE_B then MERGE_C while active.
- **Provider-returned URLs sanitized**
  - `sanitize_provider_url` now iteratively decodes percent-encoded components (catching
    double-encoded tokens, query keys and embedded-credential redirects), rejects secret-like
    query keys (including raw token prefixes) and broader sensitive path segments such as
    `authorization`/`secret_key`/`cookie`.
  - Desktop `safeExternalLink` also rejects control/whitespace/backslash characters, fragments and
    oversized URLs; new desktop regression verifies fragment-bearing provider URLs render inert.

### Attempt 22 checks

Executed in this worktree against isolated local PostgreSQL 17.12 on `127.0.0.1:55434`
(`TEST_DATABASE_URL`/`DATABASE_URL` = `postgres://atrium@127.0.0.1:55434/postgres`), isolated
fake/Gitea-fixture providers, Node v24.15.0 for desktop, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo test -p atrium-server --lib environments::` — 17 passed (16 provider + 1 service unit).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http`
  — 23 passed.
- `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)` —
  17 passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets` — all suites passed,
  0 failed.
- `(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=20000)` — 49 files / 409 tests
  passed.
- `npm run lint:colors` still reports only the 17 pre-existing raw literals in unchanged
  `tests/p6_03_hub_theme.test.tsx`; AT-S16 files have 0 findings.


## Attempt 23 review-feedback hardenings

- **Production reclassification path fully closed**
  - `update_environment` now rejects every kind change that enters or leaves `production`
    (`409 conflict`), regardless of whether deployment history exists. Dedicated production
    environments remain the only way to reach the production lane, and a production environment
    cannot be downgraded to another lane to bypass approval or rollback protections.
  - Core/contracts unchanged production guards remain; the desktop edit form disables selecting
    another kind for a production environment and disables selecting `production` for an existing
    non-production environment.
- **Unsupported approval policies explicitly disallowed**
  - `atrium-core::environments::validate_environment_config` adds
    `ApprovalOnlyForProduction`: `deploy_policy = approval` is accepted only for production
    (the only implemented approval gate). Alpha/beta/custom reject it in contracts validation
    (`422 validation_failed /deploy_policy` on create) and service validation
    (`409 conflict` on update) instead of silently behaving like manual deployment.
  - Additive migration `0041_environment_policy_lane_guards.sql` enforces the same invariant in
    PostgreSQL (`kind = 'production' OR deploy_policy <> 'approval'`).
  - Desktop environment form disables unsupported policy options (approval outside production,
    automatic outside alpha, non-approval on production); regression assertions added to the
    existing create-environment UI test.
- **Alpha automatic dispatch bound to the actual synchronized branch**
  - `auto_deploy_alpha_after_checkout_sync_in_tx` now receives the confirmed checkout-sync
    `target_branch` and `remote_ref`, requires `remote_ref == refs/heads/<branch>`, requires that
    branch to equal the project's current non-protected `default_branch`, and requires an alpha
    environment's configured `target_branch` (when set) to equal that same synchronized branch.
    Only then is the deployment snapshot/audit written with `source_ref = <synced branch>`,
    `synchronized_branch` and `synchronized_ref`.
  - Deferred pending alpha rows carry the synchronized branch in `snapshot.source_ref` and the
    queue column; `drain_pending_alpha_deployments_in_tx` re-validates both against the current
    project default branch and the environment target branch. A row retained for another branch
    (including after the environment target branch changes) is discarded with audit action
    `environment.alpha_auto_deploy_discarded` and no provider dispatch.
- **New real-PostgreSQL HTTP regressions**
  - `production_lane_reclassification_and_unsupported_approval_policies_are_rejected_over_http`:
    HTTP create with approval policy on alpha/beta/custom returns `422 validation_failed` with no
    environment row; HTTP PATCH beta to approval returns `409 conflict`; clean custom→production
    and production→custom PATCH return `409 conflict`; persisted kind/policy/protected/revision
    stay unchanged and there are zero deployments, zero `provider_dispatched` events, zero
    deploy-trigger audits and zero `environment.updated` events.
  - `alpha_auto_deploy_is_bound_to_actual_synchronized_branch_over_http`: worker-token HTTP
    checkout-sync claim/result flow confirms a default-branch sync dispatches only the alpha
    environment targeted at that branch (asserted snapshot branch/ref) and never the environment
    targeted at another branch; a sync job whose actual synchronized branch is `feature` (not the
    project default branch) succeeds as a sync but creates zero deployments/pending rows/provider
    dispatch events; a pending default-branch commit is discarded without dispatch after the
    environment target branch changes (audit + persisted state asserted).
- **Desktop metadata**
  - `apps/desktop/src/modules/hub/EnvironmentsPanel.tsx` keeps lane kind immutable across the
    production boundary in the edit form and disables unsupported policy choices.

### Attempt 23 checks

Executed in this worktree against the existing isolated local PostgreSQL 17 server on
`127.0.0.1:55434` (`TEST_DATABASE_URL`/`DATABASE_URL` =
`postgres://atrium@127.0.0.1:55434/postgres`), isolated fake provider registry only, Node
v24.15.0 (project-local `/var/lib/atrium-worker/tmp/node`), no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo test -p atrium-core --lib environments` — 12 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib environments` — 17 passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http`
  — 25 passed (includes both new real-PostgreSQL HTTP regressions).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test p3_09_http --test p3_09_sync_db --test p3_09_update_db`
  — 3 + 3 + 2 passed.
- `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=20000)` —
  17 passed (including unsupported-policy option assertions).
- `(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=30000)` — 49 test files /
  409 tests passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw literals in unchanged
  `tests/p6_03_hub_theme.test.tsx`; AT-S16 files have 0 findings.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets` — all workspace
  suites passed, 0 failed (real PostgreSQL; no live deployments/network/secrets).


## Attempt 24 review-feedback hardenings

- **Alpha auto-deploy requires approved review evidence (immediate and deferred)**
  - `auto_deploy_alpha_after_checkout_sync_in_tx` now receives the sync job's exact `run_id` and
    fails closed unless `verified_reviewed_merge_in_tx` confirms the exact task/run is a done task,
    succeeded merge run with `verify_exit_code = 0`, recorded `merge_commit` equal to the synced
    head, and latest review decision `approve`. Missing review rows, rejected/request-changes
    reviews, unverified runs or mismatched attribution return without creating a deployment or a
    pending row.
  - Alpha auto snapshots now persist `run_id`; `drain_pending_alpha_deployments_in_tx` re-validates
    the exact task/run review evidence before dispatching a retained pending commit. Rows whose
    review is later rejected or missing are deleted with audit action
    `environment.alpha_auto_deploy_discarded` reason `review_evidence_missing` and no provider
    dispatch.
  - New real-PostgreSQL HTTP regression
    `alpha_auto_deploy_requires_approved_review_evidence_for_immediate_and_deferred_dispatch_over_http`
    walks worker-token checkout-sync claim/result over HTTP: missing and rejected review tasks
    persist succeeded syncs with zero deployments, zero pending rows, zero provider-dispatched
    events, zero trigger audits and task summary `deployed=false`; after a valid reviewed run
    becomes active, two pending commits (one later rejected, one review removed) are discarded on
    drain with audit reason `review_evidence_missing`, zero deployments/provider dispatch and the
    environment's current deployment remains the valid run.
- **Beta promotion after more than 1,000 merges**
  - `MAX_CANDIDATE_TASKS` raised from 1000 to 5000 in core/contracts (validated by new core and
    contract unit regressions with 1001 tasks). SSE event `task_ids` attribution is bounded to 200
    ids in candidate/deployment events so large manifests stay under the 65 KiB event payload
    ceiling while full manifests and deployment snapshots remain durable.
  - New real-PostgreSQL HTTP regression
    `beta_candidate_can_promote_new_change_after_more_than_one_thousand_merges` seeds 1001 merged
    done tasks with approved review evidence, asserts selecting only the new change or omitting an
    intervening predecessor is rejected (`409 conflict`, no candidate/deployment/provider dispatch/
    candidate event persisted), freezes the complete 1001-task contiguous manifest (persisted
    manifest and `environment_candidate_tasks` rows = 1001), promotes it to beta, confirms provider
    success, and verifies the deployment snapshot manifest length 1001, current deployment pointer
    and task deployment summary `deployed=true`.
- **Docs**
  - Updated `docs/runbooks/environments.md` (alpha review-evidence gate + discarded reasons,
    candidate capacity >1000 merges), `docs/PLAN.md`, `docs/TESTING.md` (core 13, HTTP 27) and this
    task file.

### Attempt 24 checks

Executed in this worktree against the existing isolated local PostgreSQL 17 server on
`127.0.0.1:55434` (`TEST_DATABASE_URL`/`DATABASE_URL` =
`postgres://atrium@127.0.0.1:55434/postgres`), isolated fake/Gitea-fixture providers only, Node
v24.15.0 (project-local `/var/lib/atrium-worker/tmp/node`), no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 13 passed (includes 1001-task candidate test).
- `cargo test -p atrium-contracts --lib environments` — 4 passed (includes 1001-task request).
- `cargo test -p atrium-server --lib environments::` — 17 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http`
  — 27 passed (includes new alpha review-evidence and 1001-merge beta promotion HTTP regressions).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test p3_09_http --test p3_09_sync_db --test p3_09_update_db`
  — 3 + 3 + 2 passed.
- `(cd apps/desktop && tsc -p tsconfig.json --noEmit)` — passed (after building local
  `@atrium/tokens`, `@atrium/annotations`, `@atrium/ui`).
- `(cd apps/desktop && vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 17
  passed.
- `(cd apps/desktop && vitest run --maxWorkers=4 --testTimeout=30000)` — 49 files / 409 tests
  passed.
- Full workspace verify (`cargo test --workspace --all-targets`) is left to the supervisor per
  policy.

## Attempt 25 review-feedback hardenings

- **Production reclassification closed at every layer**
  - New pure core guard `validate_environment_reclassification` rejects any kind change into or out
    of `production` (unit tested in both directions plus allowed non-production transitions); the
    service uses it inside the lock-holding update transaction.
  - Additive migration `0042_environment_production_immutability_and_dispatch_claims.sql` adds a
    `BEFORE UPDATE OF kind` trigger on `environments` that rejects raw persistence-layer
    reclassification to/from production; requests still return `409 conflict` and the persisted
    row remains unchanged.
  - Existing approval-gate and rollback-auth regressions updated to assert the persistence trigger
    rejects raw tampering and that a member rollback against a real production environment returns
    `403 forbidden` with zero deployments/provider dispatch.
- **Unsupported approval policies enforced/explicitly disallowed**
  - Contracts now validate an explicit PATCH `(kind, deploy_policy, protected)` pair in addition to
    create validation; service explicitly validates `required_approvals` range instead of clamping;
    migration 0041 DB constraint and migration 0042 production-kind trigger close bypasses.
  - Real-PostgreSQL HTTP guard test now uses an isolated recording Gitea transport and asserts zero
    transport requests, zero deployments, zero `provider_dispatched` events, zero deploy-trigger
    audits and zero `environment.updated` events for all rejected policy/reclassification cases
    (create approval on alpha/beta/custom, PATCH beta to approval, clean custom→production,
    production→custom).
- **Alpha dispatch bound to the actual synchronized branch**
  - Immediate and deferred alpha dispatch remain gated on the checkout-sync job's exact
    `target_branch`/`remote_ref` matching the project non-protected default branch and the alpha
    environment target branch; pending rows with mismatched snapshot/column branch are discarded
    with audit.
  - Real-PostgreSQL HTTP branch-binding test now configures the mismatched alpha environment with a
    recording Gitea provider transport (empty responses); valid dev sync dispatches only the
    matching alpha env, non-default `feature` sync succeeds with no deployment/pending row, pending
    target-branch change discards without dispatch, and the Gitea transport records zero requests.
- **Provider dispatch durable and replay-safe across transaction/commit failures**
  - New additive table `environment_dispatch_claims` keyed by
    `(environment_id, idempotency_key)` records non-secret dispatch identity in an autonomously
    committed pool insert immediately before `provider.trigger`. A replay after a caller
    transaction/commit failure observes the claim and records `status=failed`,
    `error=provider_dispatch_outcome_unknown` without invoking the provider again; mismatched
    claim metadata returns `idempotency_conflict`.
  - New real-PostgreSQL HTTP regression
    `commit_failure_after_provider_dispatch_never_replays_the_provider_trigger` installs a
    deferrable constraint trigger that fails commit after the external dispatch, asserts the
    deployment row/events roll back while the durable claim persists, replays the same idempotency
    key with zero additional transport requests and durable failed state, then verifies a fresh
    explicit key dispatches once and confirms.
- **No lifetime beta-history ceiling**
  - Removed the candidate task-count upper bound from core validation and contracts request
    validation (`MAX_CANDIDATE_TASKS` retained as a compatibility alias only); contiguous-prefix
    predecessor validation is unchanged. Core/contract unit tests validate 5,001-task manifests.
- **Docs**
  - Updated `docs/runbooks/environments.md`, `docs/PLAN.md`, `docs/TESTING.md` and this task file
    for migration 0042, DB production immutability, dispatch claims/outcome-unknown handling and
    unbounded contiguous candidate history.

### Attempt 25 checks

Executed in this worktree against the existing isolated local PostgreSQL 17 server on
`127.0.0.1:55434` (`TEST_DATABASE_URL`/`DATABASE_URL` =
`postgres://atrium@127.0.0.1:55434/postgres`), isolated fake/Gitea-fixture providers only, Node
v24.15.0 (project-local `/var/lib/atrium-worker/tmp/node`), no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 15 passed (includes production reclassification
  guard and 5,001-task unbounded candidate validation).
- `cargo test -p atrium-contracts --lib environments` — 4 passed (includes 5,001-task request and
  update kind/policy validation).
- `cargo test -p atrium-contracts --test schema_export` — 7 passed.
- `cargo test -p atrium-server --lib environments` — 17 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=2`
  — 28 passed (includes new commit-failure dispatch-claim regression and updated persistence
  reclassification/rollback-auth regressions).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test p1_01_migrations --test p3_09_http --test p3_09_sync_db --test p3_09_update_db -- --test-threads=2`
  — 11 + 3 + 3 + 2 passed.
- `(cd packages/tokens && npm run build)`, `(cd packages/annotations && npm run build)`,
  `(cd packages/ui && npm run build)` — passed.
- `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` —
  17 passed.
- `(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=30000)` — 49 files / 409 tests
  passed.


## Attempt 27 migration compatibility

- Restored the already-released `dev` migrations `0052_ready_wait_incidents.sql`,
  `0053_ready_wait_incident_revision.sql`, `0054_ready_wait_pickup_tasks.sql` and
  `0055_ready_wait_attribution_time.sql` byte-for-byte (same versions and checksums).
- Renumbered only the additive AT-S16 environment migrations to follow the highest dev version:
  `0036_environments.sql`, `0037_environment_production_approvals.sql`,
  `0038_environment_pending_alpha_deployments.sql`, `0039_environment_manifest_capacity.sql`,
  `0040_environment_pending_alpha_sequence.sql`, `0041_environment_policy_lane_guards.sql` and
  `0042_environment_production_immutability_and_dispatch_claims.sql`; updated all references in
  docs, runbook and tests.
- Added `crates/atrium-server/tests/at_s16_environments_migration.rs` using real PostgreSQL:
  - `fresh_install_applies_environment_migrations_after_dev_migrations` applies the full embedded
    migration set, asserts versions `0036`–`0042` succeeded, checks the environment tables,
    approval constraint and production-reclassification trigger, and proves a re-run is a no-op.
  - `upgrade_from_dev_0035_preserves_checksums_and_applies_environment_migrations` applies the
    exact dev migration set (`0001`–`0035`) through SQLx, records every applied version/checksum,
    then runs the embedded migrator and asserts all 34 dev versions/checksums are unchanged while
    only `0036`–`0042` are added and the resulting schema is complete; a second run is a no-op.

## Attempt 28 rerun and policy guard evidence

- Extended `production_lane_reclassification_and_unsupported_approval_policies_are_rejected_over_http`
  with HTTP create rejections for production with `manual` and `auto` policies and for unprotected
  production with `approval`, asserting `422 validation_failed` at `/deploy_policy`, no persisted
  environment row, zero deployments/provider-dispatched events, zero deploy-trigger audits, zero
  `environment.updated` events and zero requests on the isolated recording Gitea transport.
- Re-ran against an isolated local PostgreSQL 17.12 cluster (no live deployments/network/secrets):
  - `cargo fmt --all -- --check` — passed.
  - `cargo test --workspace --all-targets` with `DATABASE_URL`/`TEST_DATABASE_URL` — exit 0, all
    suites passed, 0 failed (including `at_s16_environments_http` 28 tests and
    `at_s16_environments_migration` 2 tests).
  - `cargo test -p atrium-core --lib environments` (15), `atrium-contracts --lib environments`
    (4), `atrium-server --lib environments::` (17), and the updated real-PostgreSQL HTTP guard
    regression — passed.
  - `(cd packages/tokens && npm test)` — 50 passed; `(cd packages/ui && npm test)` — 7 files /
    53 tests passed; packages `tokens`, `annotations`, `ui` builds passed.
  - `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
  - `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` —
    17 passed; `(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=30000)` — 50 files
    / 419 tests passed.
  - `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw literals in unchanged
    `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.


## Attempt 29 review-feedback evidence

Review feedback addressed:

- **Provider secrets bound to owner-authorized projects and destinations**
  - Additive migration `crates/atrium-server/migrations/0043_environment_secret_bindings.sql`
    creates `environment_secret_bindings (id, project_id, provider, secret_ref, destination,
    authorized_by, ...)` with unique `(project_id, provider, secret_ref, destination)` and DB
    checks restricting non-secret refs and http(s) destinations without credentials/query/fragment.
  - New additive contracts DTOs (`EnvironmentSecretBindingView`,
    `EnvironmentSecretBindingListResponse`, `CreateEnvironmentSecretBindingRequest`) and audited
    project-scoped HTTP routes `GET|POST /api/v1/projects/{project_id}/environment-secret-bindings`
    and `DELETE .../{binding_id}`. Mutations are restricted to active global owner/admin actors
    (project managers/members/viewers and agent/worker tokens denied; owner/admin PATs still
    require `environment:manage`), and each create/delete writes an audit event containing only
    provider/secret_ref/destination.
  - Service validates every configured secret destination at environment create/update against
    active owner/admin-authorized bindings (`422 validation_failed`,
    `secret_binding_required`). Destinations are normalized as `<base_url>/<repository>` for Gitea
    and every configured webhook/status/cancel URL for generic webhooks. Dispatch, refresh and
    cancel re-check active bindings inside the locked transaction before any provider call;
    missing/revoked/mismatched bindings fail closed (`provider_secret_binding_denied` /
    `secret_binding_denied`) with no transport request and no secret value persisted/emitted.
  - Provider adapters receive only non-secret owner-authorized bindings in
    `ProviderDeploymentRequest.secret_bindings` and refuse to resolve a secret unless every
    requirement matches the exact `(project_id, provider, secret_ref, destination)` tuple before
    touching the transport.
  - Regressions:
    - Provider unit `provider_secret_bindings_are_scoped_to_authorized_project_and_destination`
      verifies wrong project, wrong destination and missing binding fail `secret_binding_denied`
      before the isolated recording transport sees any request (Gitea + generic webhook).
    - Real-PostgreSQL HTTP
      `provider_secret_bindings_are_owner_authorized_and_project_destination_scoped` verifies
      manager binding creation denied, raw/credentialed binding inputs rejected, duplicate binding
      conflict, agent token denied, unbound destination/cross-project/attacker-host create and
      PATCH rejected with persisted state unchanged and zero transport requests, authorized
      create/dispatch succeeds only to the bound destination with no secret leak, and owner
      revocation makes refresh fail `secret_binding_denied` with no extra provider request and no
      current deployment pointer update; audit/persistence contain no secret value.
- **Selective beta deployment for independent later tasks with conflict rejection before dispatch**
  - Pure core `validate_candidate_selection_dependencies` resolves persisted run `base_commit`
    prerequisites (transitively) from ordered merge history. A selected task requires every merged
    predecessor its branch builds on, while an independent later task whose base is unrelated may
    be selected alone. Legacy/unknown bases fail closed by requiring all earlier merged tasks.
    Core unit regression
    `selective_beta_candidate_allows_independent_later_task_but_rejects_missing_prerequisites`
    covers independent selection, prerequisite gaps, transitive dependency and unknown-base
    fail-closed behavior.
  - Candidate freeze, frozen-candidate promotion/direct-trigger verification now use the
    dependency-aware selection validation against persisted `runs.base_commit`/`head_commit`
    values; conflicting (`conflicts` markers), duplicate or missing-prerequisite selections fail
    with zero candidate/deployment/provider dispatch.
  - Real-PostgreSQL HTTP regression
    `selective_beta_deploys_independent_later_task_without_predecessor_and_rejects_conflicts_before_dispatch`
    seeds earlier task A, independent later task B and B-dependent task C: C alone, A+C without B
    and conflicting selection markers are rejected with zero candidates/deployments/transport
    requests; B alone freezes with a one-task manifest and promotes through the isolated recording
    Gitea transport with exact `MERGE_B`, confirms success, and task summaries report only B
    deployed (A and C `deployed = false`).
- **Docs**: updated `docs/runbooks/environments.md`, `docs/PLAN.md`, `docs/TESTING.md` and
  migration compatibility expectations (`0036`–`0043`, 42 embedded migrations).

### Attempt 29 checks

Executed in this worktree against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`TEST_DATABASE_URL`/`DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), isolated
fake/recording Gitea-fixture providers only, Node v24.15.0 (project-local
`/var/lib/atrium-worker/tmp/node`), no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 16 passed.
- `cargo test -p atrium-contracts` — all lib/integration suites passed (including schema export
  and SSH URL regressions).
- `cargo test -p atrium-server --lib environments` — 18 passed (17 provider + service unit).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_http -- --test-threads=2` — 30 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test p1_01_migrations
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db -- --test-threads=2` —
  11 + 9 + 3 + 2 passed.
- `(cd packages/tokens && npm run build)`, `(cd packages/annotations && npm run build)`,
  `(cd packages/ui && npm run build)` — passed; `(cd packages/ui && npm test)` — 7 files / 53
  tests passed.
- `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` —
  17 passed.
- `(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=30000)` — 50 files / 419 tests
  passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw literals in unchanged
  `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
  project instructions.

## Attempt 30 review-feedback evidence

Latest review feedback addressed:

- **Actual selected candidate tree composition and tests before freeze/dispatch**
  - Added pure core `CandidateCompositionRequest`/`CandidateCompositionTask`/
    `CandidateCompositionReport` validation (`validate_candidate_composition_report`,
    `candidate_composition_request_digest`, `is_immutable_artifact_digest`) rejecting composition
    conflicts, failed composed-candidate tests/builds, missing composed commit/tree/artifact
    identity, duplicate/missing base/head evidence and included source commits that differ from
    the exact selected task branch heads (core test
    `candidate_composition_report_requires_exact_identity_tests_and_sources`).
  - Server `create_candidate` now builds a composition plan from persisted run
    `base_commit`/`head_commit`/`merge_commit` in merge-history order (base = earliest selected
    task base), computes a deterministic request digest for idempotency, asks the beta
    environment's configured provider/CI adapter (`compose_candidate`) to build and test that
    actual composed tree before any persistence, then re-validates persisted task
    evidence/prerequisites and provider report before freezing. Composition conflicts/tests
    failed/source mismatch/missing identity/provider failures persist no candidate, deployment,
    audit/event or deployment dispatch.
  - Provider adapters: deterministic test-only fake composition (configurable
    `fake_candidate_outcome` = `succeed|conflict|tests_failed|fail|mismatch_sources|missing_identity`),
    signed Gitea Actions candidate workflow dispatch (`candidate_workflow`, default
    `candidate.yml`) with bounded status polling, and signed generic webhook `candidate.compose`
    synchronous report. Both operational adapters require owner-authorized project/destination
    secret bindings before resolving credentials; tests assert zero requests on denied/mismatched
    bindings and no secret values in requests/Debug/persistence (provider test
    `candidate_composition_builds_and_tests_selected_tree_with_isolated_bindings`).
  - Additive migration `0044_environment_candidate_composition.sql` adds candidate
    `request_digest`, `composed_commit_sha`, `composition_tree_sha`, `artifact_digest` and
    `composition_provider` columns plus a unique project/environment/request-digest index.
  - Frozen manifest stores composed commit as `head_commit` plus `tree_sha`,
    `artifact_digest`, `request_digest`, base commit, per-task base/head/merge commits and
    `verification.composition_verified = true` with exact `source_commits`. Candidate
    promotion/trigger re-verify persisted columns against manifest/identity and dispatch the
    composed commit SHA, never an individual task merge commit.
  - Production approval validates the beta snapshot/candidate composed identity
    (`candidate_identity`, tree, artifact, request digest) and copies it into production/rollback
    snapshots; provider requests carry candidate facts including tree/artifact/source commits and
    fail closed (`candidate_identity_missing`) if absent; task deployment summaries require the
    confirmed deployment commit to match the frozen composed identity and report only selected
    candidate tasks' contents.
- **Real-PostgreSQL HTTP regression evidence**
  - New
    `candidate_composition_failures_are_rejected_without_candidate_or_dispatch`: provider
    composition outcomes `tests_failed`, `mismatch_sources`, `missing_identity` and `fail` are
    rejected over HTTP with zero candidates, deployments, provider-dispatched events and
    candidate/deployment-request audits persisted.
  - New
    `candidate_composition_conflicts_and_identity_gate_beta_production_and_task_contents`:
    isolated Gitea recording transport returns a composition conflict then a success report;
    asserts conflict persists zero candidates/deployments/provider-dispatched/audit/events and
    sends only the signed composition request; asserts persisted candidate columns/manifest
    identity/request digest/provider and exact manifest fields; tampers the persisted artifact
    digest and asserts promotion is rejected with zero deployment/provider request; restores it
    and asserts beta promotion dispatches the exact composed commit, refresh confirms it, task
    summary reports only selected task B (unselected independent A is not deployed on beta), and
    production approval/refresh/snapshot/task summaries all use the same composed commit/tree/
    artifact identity while auditing identity without leaking secrets.
  - Updated existing candidate/selective/Gitea-fixture HTTP tests to use composed identities and
    added exact Gitea compose dispatch request assertions (candidate.yml workflow, base/source
    task commits, signed request, no deployment dispatch for rejected selections).
- **Docs/runbook**
  - Updated `docs/runbooks/environments.md`, `docs/PLAN.md` and `docs/TESTING.md` for candidate
    composition, identity binding, provider adapters and migration `0044` (43 embedded
    migrations).

### Attempt 30 checks

Executed in this worktree against isolated local PostgreSQL 17.12 on `127.0.0.1:55432`
(`TEST_DATABASE_URL`/`DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording Gitea-fixture providers only, Node v24.15.0 (project-local
`/var/lib/atrium-worker/tmp/node`), no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 17 passed.
- `cargo test -p atrium-contracts` — all lib/integration suites passed (including schema export
  and SSH URL regressions).
- `cargo test -p atrium-server --lib environments` — 19 passed (18 provider + service unit).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_http -- --test-threads=4` — 32 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test p1_01_migrations
  --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db -- --test-threads=2` —
  11 + 9 + 3 + 2 passed.
- `(cd packages/tokens && npm test)` — 50 passed; `(cd packages/annotations && npm test)` —
  41 passed; `(cd packages/ui && npm test)` — 7 files / 53 tests passed.
- `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` —
  17 passed.
- `(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=30000)` — 50 files /
  419 tests passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw literals in unchanged
  `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
  project instructions.

## Attempt 31 review-feedback evidence

Latest review feedback addressed:

- **Environment membership bound to verified commit ancestry**
  - Pure core `verified_commit_ancestors` / `commit_is_verified_ancestor` derive exact commit
    ancestry only from persisted merged-task run evidence (`merge_commit` has `base_commit` and
    `head_commit` parents; task head has its recorded base). Core regression
    `verified_commit_ancestry_tracks_persisted_merge_edges` covers transitive inclusion,
    independent sibling non-inclusion and unknown commits carrying no fabricated ancestry.
  - `task_deployment_summary` loads project merged history from persisted runs and attributes a
    task only when its recorded merge commit is the confirmed non-candidate deployment commit or a
    verified ancestor of it. Candidate deployments are attributed exclusively through the frozen
    manifest and its provider-verified ancestor list persisted at freeze (never through the direct
    commit path); removing or tampering ancestry evidence fails closed to not deployed.
  - Real-PostgreSQL HTTP regression
    `environment_membership_is_bound_to_verified_commit_ancestry_over_http` deploys dependent task
    B and verifies task A is reported deployed via persisted merge ancestry while independent task
    C is not; breaking B's persisted ancestry edge removes A from membership while B remains
    deployed; candidate membership reports A deployed only with provider-verified ancestors and
    drops it when the persisted deployment manifest ancestry is tampered.

- **Selective candidate composition against a proven baseline**
  - Core `resolve_candidate_composition_baseline` requires the persisted project baseline (the
    earliest merged task's recorded base) and validates every selected task base is that proven
    baseline or a selected predecessor's merge/head commit; an explicit unlinked base fails closed
    (`CandidateBaselineUnverified`) without blocking unrelated unselected history entries. Legacy
    missing evidence still fails closed.
  - Provider/CI composition reports now include `base_commit` and `verified_ancestors`; core
    `validate_candidate_composition_report` requires the exact proven request baseline and an
    ancestor list containing that baseline plus every selected task head commit. Fake provider,
    signed Gitea candidate workflow and generic webhook composition paths emit/parse these fields;
    fake outcomes add `wrong_base`, `missing_base` and `unverified_ancestry`; missing or wrong
    baseline/ancestry fails before candidate/deployment persistence or deployment dispatch.
  - Candidate API projection exposes additive manifest `base_commit` and `verified_ancestors`;
    frozen manifest/verification and beta/production/rollback `candidate_identity` snapshots bind
    them, and promotion/production identity checks revalidate the manifest baseline against
    persisted history and require selected heads in the persisted ancestor list.
  - Real-PostgreSQL HTTP regressions:
    - `unproven_candidate_baseline_is_rejected_before_provider_dispatch_over_http` rejects task B
      selected alone or with A when B's branch base is unlinked, asserting zero persisted
      candidates/deployments/candidate events/dispatch events/candidate-or-deploy audits and zero
      requests on the isolated recording Gitea transport.
    - `selective_beta_deploys_independent_later_task_without_predecessor_and_rejects_conflicts_before_dispatch`
      and `candidate_composition_conflicts_and_identity_gate_beta_production_and_task_contents`
      now use the proven shared project baseline, assert persisted manifest base/verified ancestors
      and exact Gitea compose request base.
    - `candidate_composition_failures_are_rejected_without_candidate_or_dispatch` covers fake
      `wrong_base`, `missing_base` and `unverified_ancestry` over HTTP with zero persisted state and
      dispatch.
  - Production reclassification path, approval-policy rejection and alpha synchronized-branch
    binding regressions remain green over real PostgreSQL HTTP (including persisted state and zero
    provider transport request assertions).

- **Docs**: updated `docs/runbooks/environments.md`, `docs/PLAN.md`, `docs/TESTING.md` and this
  evidence record.

### Attempt 31 checks

Executed in this worktree against isolated local PostgreSQL 17.12 on `127.0.0.1:55432`
(`TEST_DATABASE_URL`/`DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording Gitea-fixture providers only, Node v24.15.0 (project-local
`/var/lib/atrium-worker/tmp/node`), no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 18 passed (incl. new ancestry test).
- `cargo test -p atrium-core` and `cargo test -p atrium-contracts` — all suites passed.
- `cargo test -p atrium-server --lib environments` — 19 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4`
  — 34 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2`
  — 2 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test p1_01_migrations --test p1_04_authz --test p3_09_sync_db --test p3_09_update_db -- --test-threads=2`
  — 11 + 9 + 3 + 2 passed.
- `(cd packages/tokens && npm run build && npm test)` — 50 passed; `(cd packages/annotations && npm run build && npm test)` — 41 passed; `(cd packages/ui && npm run build && npm test)` — 7 files / 53 tests passed.
- `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 17 passed.
- `(cd apps/desktop && npx vitest run --maxWorkers=4 --testTimeout=30000)` — 50 files / 419 tests passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw literals in unchanged `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 32 review-feedback evidence

Latest review feedback addressed:

- **Production reclassification path closed**
  - Production lane kind remains immutable in both service (`validate_environment_reclassification`)
    and PostgreSQL trigger (`0042`); production PATCH with `deploy_policy: manual|auto` or
    `protected: false` (even with `kind` omitted) is rejected with conflict and persisted state
    unchanged, and unsupported `approval` policy on alpha/beta/custom is rejected at create/PATCH
    and by the `0041` PostgreSQL constraint.
  - Existing real-PostgreSQL HTTP regression
    `production_lane_reclassification_and_unsupported_approval_policies_are_rejected_over_http`
    now additionally covers kind-omitted production policy/manual/protected relax attempts and
    custom `deploy_policy: approval` PATCH, asserting persisted kind/policy/protected/revision
    unchanged plus zero deployments, dispatch events, deploy audits, `environment.updated` events
    and zero isolated Gitea transport requests.

- **Approval policies enforced / unsupported lanes explicitly disallowed**
  - `approval` policy is accepted only for production with `protected = true`; production
    unprotected PATCH is rejected rather than silently coerced, while `auto` remains alpha-only and
    non-production `approval` remains rejected at contracts, service and PostgreSQL CHECK layers.

- **Alpha dispatch bound to actual synchronized branch**
  - `alpha_provider_ref_matches` requires a Gitea Actions provider `ref` override (when set) to
    equal the synchronized branch (or `refs/heads/<branch>`); immediate alpha auto-deploy skips
    mismatched provider refs and deferred pending rows are discarded with audit reason
    `provider_ref_mismatch`, so CI never builds a different ref than checkout sync confirmed.
  - Real-PostgreSQL HTTP regression
    `alpha_auto_deploy_is_bound_to_actual_synchronized_branch_over_http` now also creates an alpha
    auto environment whose target branch is `dev` but whose Gitea provider config pins `ref:
    staging`; the confirmed default-branch sync produces zero deployments, zero pending rows, zero
    provider-dispatched events, unchanged environment revision/current pointer and zero requests on
    the isolated Gitea transport.

- **Current deployment evidence bound to configured destination across edits + complete config audit**
  - `provider_handle_matches_configuration` verifies the persisted dispatch handle still targets
    the environment's configured destination (`base_url`/`repository`/`workflow`/`ref` for Gitea
    Actions or webhook/status/cancel URLs for generic webhooks); environment views, task
    deployment summaries and production stable-beta/current target projections require the
    immutable dispatch identity AND configured destination match.
  - Environment PATCH that changes provider configuration invalidates the previous destination's
    `current_deployment_id` durably in the same transaction (deployment history remains
    succeeded), and `changed_fields`/audit metadata now record every mutable field plus safe
    before/after `changes` and `invalidated_current_deployment_id`.
  - New real-PostgreSQL HTTP regression
    `environment_edits_bind_current_deployment_to_configured_destination_and_audit_all_fields`
    deploys/confirms a Gitea destination, edits to another owner-authorized repository destination
    and asserts persisted `current_deployment_id = NULL`, environment/task summary no longer report
    deployed, no extra provider request, complete `environment.updated` audit metadata and safe
    non-secret before/after values for all mutable configuration fields.

- **Docs**: updated `docs/runbooks/environments.md`, `docs/PLAN.md`, `docs/TESTING.md` and this
  evidence record.

### Attempt 32 checks

Executed in this worktree against isolated local PostgreSQL 17 (`TEST_DATABASE_URL`/`DATABASE_URL`
= `postgres://atrium@127.0.0.1:55432/postgres`), isolated fake/recording Gitea-fixture providers
only, no live deployments/network/secrets (full command outputs recorded in this run):

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 18 passed.
- `cargo test -p atrium-contracts` — all suites passed.
- `cargo test -p atrium-server --lib environments` — 19 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_http -- --test-threads=4` — 35 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `(cd packages/tokens && npm ci && npm run build)`, `(cd packages/annotations && npm ci &&
  npm run build)`, `(cd packages/ui && npm ci && npm run build)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx
  --testTimeout=30000)` — 17 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` —
  50 files / 419 tests passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
  project instructions.

## Attempt 33 review-feedback evidence

Latest review feedback addressed:

- **Destination-scoped rollback choices and direct rollback rejection**
  - `production_target` now filters `previous_succeeded_deployment` to deployments bound to the
    environment's currently configured provider destination and immutable dispatch identity, so a
    succeeded deployment confirmed for destination A is absent from rollback choices after the
    environment's provider configuration is changed to destination B.
  - `rollback_deployment` rejects any target whose dispatch identity/handle does not match the
    currently configured provider destination (`409 conflict`, `RollbackTargetMismatch`) before
    creating a deployment, mutating current state, or making any provider request. Rollback
    behavior for deployments on the matching destination is unchanged.
  - New real-PostgreSQL HTTP regression
    `production_rollback_is_bound_to_configured_destination_over_http` confirms a production
    deployment on destination A through an isolated recording Gitea fixture, edits configuration
    to destination B, asserts persisted `current_deployment_id = NULL` and
    `previous_succeeded_deployment = null`, rejects a direct rollback to A with `409` and zero
    additional provider requests/deployment rows/status mutations/current pointer, then confirms
    two deployments on matching destination B and successfully rolls back B2 → B1 through B only
    (all post-edit provider requests target repository B; destination A deployment remains
    historical `succeeded` but is not current or selectable).
- **Production reclassification/approval-policy/alpha branch regressions preserved**
  - Re-ran the real-PostgreSQL HTTP regressions for production lane reclassification/unsupported
    approval policies and alpha synchronized-branch/provider-ref binding: green with persisted
    state and zero provider dispatch assertions.
- **Dev-sync migration renumbering**
  - The synced dev branch introduced `0056_project_loop_configuration_pause.sql`, colliding with
    the previous environment migration version `0036`. Environment migrations were additively
    renumbered to `0037`–`0045`; all dev migrations through `0036` keep their versions/checksums.
  - `at_s16_environments_migration.rs` now includes dev migration `0036` in the preserved baseline
    and verifies fresh install (44 embedded migrations) and upgrade from dev `0036` to environment
    migrations `0037`–`0045` idempotently against real PostgreSQL.

### Attempt 33 checks

Executed in this worktree against isolated local PostgreSQL 17 (`DATABASE_URL`/`TEST_DATABASE_URL`
= `postgres://atrium@127.0.0.1:55432/postgres`), isolated fake/recording Gitea-fixture providers
only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 18 passed.
- `cargo test -p atrium-contracts` — all lib/integration/doc suites passed.
- `cargo test -p atrium-server --lib environments` — 19 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 36 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test p1_01_migrations --test p3_09_sync_db --test p3_09_update_db -- --test-threads=2` — 11 + 3 + 2 passed.
- `(cd packages/tokens && npm test)` — 50 passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 17 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` — 50 files / 422 tests passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw literals in unchanged `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 34 review-feedback evidence

Latest review feedback addressed:

- **Production replay identity bound to the exact beta snapshot**
  - The deterministic production idempotency key now hashes `environment_id`, the immutable
    `beta_deployment_id`, the exact commit sha and the version tag, so two distinct beta
    deployments sharing a commit/version tag never conflict with or replay each other's
    production deployment.
  - Replay matching (`production_replay_matches`) requires production provenance, exact commit,
    version tag and frozen `beta_deployment_id`; reusing a key for any different target returns
    `409 idempotency_conflict`.
- **Replay/retry checked before provisional guards**
  - Explicit production replay is resolved before pending/active/stale-target guards, returning
    the durable deployment with `x-atrium-idempotent-replay: true` while active, after success,
    and after a newer beta snapshot supersedes the target. A brand-new key targeting a stale beta
    still fails with `409 conflict`.
  - Additive migration `0066_environment_production_approval_replay.sql` adds nullable
    `environment_production_approvals.idempotency_key` with a per-environment/approver unique
    index. First-approver explicit retries replay a queued request; second-approver explicit
    retries replay after threshold dispatch/completion without duplicate approval rows, audits
    or provider dispatches.
  - Without an explicit key, a failed/cancelled/rolled-back production request creates a fresh
    deployment on retry; cancelled pending requests can start a fresh no-key approval.
- **Desktop destination revision freeze**
  - Production confirmation freezes the destination environment revision when the dialog opens,
    displays it (`data-production-confirm-revision` + EN/CS copy) and submits that frozen
    `expected_revision`; a concurrent destination edit/refetch surfaces the localized
    `revision_conflict` error instead of silently deploying under unconfirmed configuration.
  - Rollback confirmation similarly freezes and submits the environment revision captured on open.
- **Regressions added**
  - Real-PostgreSQL HTTP:
    `production_replay_identity_and_retry_handling_over_http` (active/succeeded replay, distinct
    same-commit/tag beta snapshots deploying separately, stale-beta new-key rejection, failed
    implicit-key retry fresh deployment) and
    `production_multi_approval_explicit_key_replay_over_http` (first/second approver explicit-key
    replay while queued/active/succeeded with exact approval/audit/dispatch counts).
  - Desktop: `freezes the destination revision in the production confirmation and rejects a stale
    edit` (`at-s16-environments.test.tsx`, now 18 tests), plus fake API `revision_conflict`
    parity; rollback call asserts frozen `expected_revision`.

### Attempt 34 checks

Executed against isolated local PostgreSQL 17 (`postgres://atrium@127.0.0.1:55432/postgres`),
fake provider only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo check -p atrium-server --tests` — passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http production_ -- --test-threads=2` — 11 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 38 passed (see final summary for rerun output).
- Desktop TypeScript/Vitest not runnable in this worktree (no Node/npm or `apps/desktop/node_modules` present); source/test changes limited to the frozen confirmation revision display/submission, fake `revision_conflict` parity and the new Vitest regression. Supervisor workspace verify covers the Rust workspace.

## Attempt 35 review-feedback evidence

Latest review feedback addressed:

- **Production replays honor the original frozen destination revision after success**
  - `deploy_production` now resolves replay before the destination `expected_revision` check.
    A successful deployment increments the environment revision (`current_deployment_id` update),
    so replaying the exact original confirmation request (carrying the frozen pre-success
    `expected_revision`) previously failed with `409 revision_conflict`. Both production replay
    paths now return the durable deployment with `x-atrium-idempotent-replay: true`:
    1. the deployment-row key path (explicit `Idempotency-Key` or deterministic no-key production
       key), and
    2. the per-approver `environment_production_approvals.idempotency_key` path used by a second
       distinct multi-approver.
  - A non-replay request still enforces the frozen destination revision before pending/new
    deployment handling (a stale-revision new key still fails with `revision_conflict`).
- **Implicit-key fresh retry lineage**
  - Implicit deterministic production requests now look up the latest deployment in the base-key
    retry lineage (`<base>` or `<base>:fresh:*`), ordered deterministically by the append-only
    `deployment_requested` timeline event identity because tests freeze the application clock.
  - Failed/cancelled/rolled-back original or retry attempts still create a fresh retry; but once
    any retry is active or succeeded, repeated no-key requests replay that retry instead of
    creating another deployment from the original failed row. This works for both single-approval
    and multi-approval implicit-key production flows (e.g. the second approver joins the fresh
    pending retry and later repeated requests replay it without duplicate approvals/dispatch).
- **Real-PostgreSQL regressions added**
  - `production_replay_identity_and_retry_handling_over_http` now sends the frozen
    `expected_revision` on every production request, replays after success despite the bumped
    environment revision, and after a failed implicit attempt + successful fresh retry repeats
    both the frozen-revision retry request and a no-revision request asserting the retry
    deployment is replayed with no additional deployment rows.
  - `production_multi_approval_explicit_key_replay_over_http` now supplies the frozen destination
    revision on both approvers' requests and asserts both explicit replay paths (deployment-row
    key and per-approver approval-row key) replay after success despite the bumped revision.
  - New `production_multi_approval_implicit_retry_replays_successful_retry_over_http` covers a
    failed two-approver implicit production request, provider fix + fresh retry, active replay,
    success, and repeated no-key requests from both approvers (with original frozen revision and
    without revision), asserting exactly two production deployments (failed + retry), two
    approval rows and two provider dispatches.
- **Desktop verification actually executed**
  - Built the local workspace packages (`@atrium/tokens`, `@atrium/annotations`, `@atrium/ui`)
    with the project-local Node runtime and ran `npx tsc -p tsconfig.json --noEmit` plus the
    complete Vitest suite in `apps/desktop`; no desktop source changes were needed for the server
    replay fixes and all 50 test files / 423 tests passed, including the 18 AT-S16 tests
    (production destination revision freeze and rollback frozen revision).
- **Docs**: updated `docs/runbooks/environments.md`, `docs/PLAN.md`, `docs/TESTING.md` and this
  evidence record.

### Attempt 35 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets, Node
v24.15.0 from `/var/lib/atrium-worker/tmp/node`:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 18 passed.
- `cargo test -p atrium-contracts` — all lib/integration/doc suites passed.
- `cargo test -p atrium-server --lib environments` — 19 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 39 passed (includes the two new/updated real-PostgreSQL replay regressions).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets` — passed (185 test result suites ok, 0 failed).
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 18 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` — 50 test files / 423 tests passed.

## Attempt 36 review-feedback evidence

Latest review feedback addressed:

- **Rollback replay honors the frozen destination revision and retry lineage**
  - `rollback_deployment` now resolves idempotent replay before the destination
    `expected_revision`, environment status, destination-binding and concurrency checks, and
    before any current-pointer/status mutation. A successful rollback bumps the environment
    revision and moves `current_deployment_id`, so replaying the original confirmation with its
    pre-success `expected_revision` previously failed with `409 revision_conflict` or created a
    second rollback.
  - Explicit `Idempotency-Key` replay returns the exact existing rollback deployment. Implicit
    rollback replay now reconstructs the original confirmation identity by walking one
    `superseded_deployment_id` step back from the current rollback deployment and looks up the
    deterministic base key plus its `:fresh:` retry lineage; repeated implicit requests during
    and after a successful retry following failure or cancellation replay the latest retry
    attempt instead of creating another deployment, while a new rollback after a later deployment
    or provider destination edit still behaves as a fresh action/conflict.
  - A brand-new implicit retry (after a failed/cancelled/rolled-back attempt) still enforces the
    frozen destination revision and destination binding before creating the fresh deployment.
- **Production cancellation retry replay**
  - `production_replay_identity_and_retry_handling_over_http` now also replays the implicit
    retry while active and asserts the unchanged current production pointer and dispatch count.
  - New `production_implicit_cancel_retry_replays_during_and_after_success_over_http` covers a
    cancelled production attempt, fresh implicit retry, active replay, success, and post-success
    replays with the original frozen destination revision and without a revision, asserting the
    same deployment id, replay header, unchanged current pointer and exactly one dispatch per
    intended attempt.
- **Desktop rollback destination revision freeze**
  - Rollback confirmation now displays the frozen target commit and destination revision
    (`data-rollback-confirm-target`/`data-rollback-confirm-revision`, EN/CS copy) and submits the
    revision captured when the dialog opened. The fake Hub API enforces `expected_revision` for
    rollback like production; the new desktop regression edits the environment while the dialog
    is open, verifies the displayed/submitted frozen revision stays `1`, and asserts the localized
    revision-conflict error with no silent rollback.
- **Real-PostgreSQL and desktop regressions**
  - `rollback_explicit_and_implicit_replays_honor_frozen_revision_over_http` covers explicit
    rollback replay with the original expected revision while active and after success plus
    implicit rollback replay after success (with and without the frozen revision), asserting the
    same deployment id, replay header, unchanged current pointer and exactly one provider
    dispatch per intended attempt.
  - `rollback_implicit_retry_replays_during_and_after_success_over_http` covers implicit retry
    following both failure and cancellation, replay while the retry is active and after success
    (including replay of the original failed/cancelled request body), asserting deployment ids,
    replay headers, current pointers, total deployment rows and exactly one dispatch per intended
    attempt.
  - Desktop suite now has 19 AT-S16 tests including the rollback revision-freeze stale-edit
    regression.
- **Docs**: updated `docs/runbooks/environments.md`, `docs/TESTING.md` and this evidence record.

### Attempt 36 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets, Node v24.15.0 from
`/var/lib/atrium-worker/tmp/node`:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 42 passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 19 passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw literals in unchanged `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 37 review-feedback evidence

Latest review feedback addressed:

- **Beta promotion replay identity and fresh retry lineage**
  - `promote_candidate` now resolves idempotent replay before the frozen destination revision,
    environment/candidate lifecycle, active-deployment and re-validation guards, so repeating a
    promotion while the beta deployment is active or after success (which bumps the environment
    revision and marks the candidate promoted) returns the durable deployment with
    `x-atrium-idempotent-replay: true` and zero duplicate provider dispatch.
  - Explicit `Idempotency-Key` replay matches the exact candidate id, source ref, version tag and
    beta provenance; reusing the key for a different candidate or version tag returns
    `409 idempotency_conflict` before any deployment/dispatch. The generic deployment insert/
    trigger matcher also includes `candidate_id` and `version_tag`.
  - Implicit promotion keys now cover a `:fresh:<uuid>` retry lineage; failed/cancelled retries
    create one fresh deployment while repeated requests during/after an active or succeeded retry
    replay the latest attempt. Explicit-key retries remain strict replays.
- **Real-PostgreSQL HTTP regressions added**
  - `beta_promotion_active_replay_and_fresh_retries_over_http` covers active and post-success
    replay with the original frozen revision, cancelled-attempt fresh retry, failed-attempt fresh
    retry, active retry replay, and exact deployment/dispatch counts.
  - `beta_promotion_explicit_key_replays_exactly_and_rejects_conflicts_over_http` covers explicit
    active/post-success replay and conflicting same-key reuse with another version tag or another
    candidate (asserting `409 idempotency_conflict`, unchanged deployment/dispatch counts and the
    other candidate remaining frozen).
- **Desktop candidate retry regression**
  - Promoted candidates now expose **Retry promotion** (EN/CS) instead of hiding the action; the
    fake Hub API models replay for active/succeeded promoted deployments and a fresh dispatch for
    failed/cancelled ones with `providerDispatches` accounting.
  - New desktop regression seeds a promoted candidate whose deployment failed, retries the same
    candidate, asserts exactly one new deployment/provider dispatch, and clicks again while active
    to prove replay causes no second dispatch. AT-S16 desktop suite is now 20 tests.

### Attempt 37 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), isolated
fake provider only, no live deployments/network/secrets, Node v24.15.0 from
`/var/lib/atrium-worker/tmp/node`:

- `cargo fmt --all -- --check` — passed.
- `cargo check -p atrium-server --tests` — passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http beta_promotion_ -- --test-threads=2` — 2 passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 20 passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 38 review-feedback evidence

Latest review feedback addressed:

- **Terminal provider conclusion mapping**
  - Gitea/CI status parsing (`provider.rs::parse_status_report`) now maps every terminal
    non-success conclusion to a durable terminal deployment state instead of leaving the
    deployment stuck `building`: `cancelled`/`canceled` → `cancelled`, and
    `failure`/`timed_out`/`startup_failure`/`skipped`/`neutral`/`action_required`/`stale` →
    `failed`. A `completed` run without a success conclusion fails closed
    (`provider_conclusion_not_success`) instead of staying active indefinitely and blocking
    subsequent dispatches.
  - Candidate composition status parsing applies the same terminal conclusion mapping so a
    non-success completed workflow can never be treated as a succeeded composition.
- **Implicit beta promotion keys valid for every accepted tag (including fresh retries)**
  - `PromoteCandidateRequest`/`TriggerDeploymentRequest` validate optional `version_tag` as a
    safe tag ref bounded to 256 characters (the same bound as branch/tag refs); 257-char tags are
    rejected with `422 validation_failed` before any candidate/deployment/provider dispatch.
  - Implicit promotion idempotency keys now use the new pure
    `atrium_core::environments::candidate_promotion_idempotency_key` (SHA-256 fixed-length
    `cand:v1:<64 hex>`), so every accepted tag length produces a key within the 300-char
    persisted bound including the `:fresh:<uuid>` retry suffix. Explicit `Idempotency-Key`
    headers are unchanged and replay strictly.
- **Regressions added**
  - Provider unit tests: `terminal_provider_conclusions_map_to_terminal_failed_or_cancelled`
    (failure/timed_out/startup_failure/skipped/neutral/action_required/stale, cancelled,
    completed-without-conclusion and candidate composition cancelled).
  - Core test: `candidate_promotion_idempotency_key_is_fixed_length_for_every_accepted_tag`
    (short vs 256-char tag key length identical and fresh suffix within 300).
  - Contract tests: 256-char tag accepted, 257-char tag and unsafe tag rejected on trigger and
    promotion requests (`/version_tag`).
  - Real-PostgreSQL HTTP:
    `terminal_provider_conclusions_persist_and_allow_subsequent_dispatch_over_http` drives a
    Gitea fixture transport through every terminal conclusion, asserting persisted terminal
    status + `finished_at`, no live deployment pointer, zero active deployments, and a
    successful subsequent dispatch each time; and
    `beta_promotion_implicit_keys_support_max_tag_and_fresh_retries_over_http` promotes/fails/
    retries a 256-char tag (fresh key lineage `<= 300` chars), replays the succeeded retry and
    asserts a 257-char tag is rejected with zero additional deployments/dispatches.

### Attempt 38 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib environments` — 20 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 46 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- Production/rollback replay regression filters — 13 + 5 passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets` — passed (all workspace targets, isolated PostgreSQL/fake fixtures only).
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 20 passed.

## Attempt 39 review-feedback evidence

Latest review feedback addressed:

- **Candidate composition envelope/composition fail-closed regressions**
  - `parse_candidate_composition_body` now treats pending/queued/running/waiting/in-progress
    envelopes as non-final (`None`, so async adapters poll and webhook adapters fail closed),
    lets an outer failed/conflict/pending envelope override a nested success-looking
    `composition` object, and requires an explicit `tests_passed: true` before a final success
    report is accepted. A missing test confirmation surfaces as `TestsFailed`
    (`candidate_tests_not_confirmed`) and is rejected before any candidate freeze or deployment
    dispatch.
  - Provider compose summaries/errors/conflict text are secret-redacted at the adapter boundary,
    and `create_candidate` additionally redacts/bounds the validated provider test summary before
    it enters the immutable manifest, API responses, events or deployment snapshots.
  - Generic webhook missing/non-final composition reports now return `Failed` instead of a
    success-shaped report.
  - Added provider unit test
    `candidate_composition_pending_missing_confirmation_and_failed_envelope_fail_closed` and
    real-PostgreSQL HTTP test
    `composition_pending_missing_confirmation_failed_envelope_and_credential_summary_over_http`
    covering pending, missing-test-confirmation and failed-envelope composition responses
    (asserting zero candidates/deployments/provider dispatches), plus a credential-bearing
    provider summary asserting no secret appears in the persisted manifest or candidate API
    responses.
- **Production replay identity and explicit retry handling**
  - Added real-PostgreSQL HTTP regression
    `production_explicit_replay_identity_and_explicit_retry_handling_over_http`: an explicit
    production replay key is bound to the immutable beta deployment id (reusing it for a
    different same-commit/tag beta snapshot returns `409 idempotency_conflict` with zero new
    deployment/dispatch), replaying the original request with its pre-success frozen destination
    revision returns the same durable deployment, explicit-key retries of failed deployments are
    strict replays without duplicate dispatch, and a fresh explicit key deploys after the
    provider is fixed.
- **Desktop frozen production confirmation regression**
  - Added desktop regression `keeps the frozen production target and destination revision when
    newer beta and edit arrive`: while the production confirmation dialog is open, a newer
    stable beta snapshot appears and the destination environment revision changes; the dialog
    retains and submits the originally frozen beta deployment id and `expected_revision`, fails
    with the localized revision conflict without persisting/deploying, and a repeated submission
    sends the same frozen request rather than refetching a newer target or revision. AT-S16
    desktop suite is now 21 tests.
- **Docs**: updated `docs/TESTING.md` and `docs/runbooks/environments.md` with the composition
  envelope/test-confirmation/summary-redaction rules and explicit production replay-key binding.

### Attempt 39 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets, Node v24.15.0 from
`/var/lib/atrium-worker/tmp/node`:

- `cargo fmt --all -- --check` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib environments` — 21 passed (includes new provider envelope/redaction test).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 48 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 21 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` — 50 files / 426 tests passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 40 review-feedback evidence

Latest review feedback addressed:

- **Provider cancellation is never terminal until confirmed**
  - `atrium-server::environments::provider::parse_cancel_confirmation` now parses Gitea Actions
    and generic webhook cancel responses fail-closed: explicit confirmation (`cancelled: true`,
    `cancelled`/`canceled` status/conclusion, or an empty 2xx/204 acknowledgement) returns
    `ProviderReportedStatus::Cancelled`; pending/queued/running/acknowledged-only responses return
    a pending report (`cancellation_pending`); negative responses (`error`, `cancelled: false`,
    `failed`/`rejected` statuses, unknown non-empty payloads) return
    `ProviderError::Rejected("provider_cancel_rejected")`.
  - `cancel_deployment` checks the provider report before any mutation: non-`Cancelled` reports
    return `409 conflict`, mismatched confirmation commits return `409 conflict`, and provider
    errors propagate fail-closed (`503 dependency_unavailable`). No deployment status/error/audit/
    event mutation, no pending-alpha drain and no subsequent alpha dispatch occurs until a
    confirmed cancellation report is applied.
  - Added provider unit tests
    `gitea_cancel_requires_confirmation_and_never_terminates_on_pending_or_negative` and
    `generic_webhook_cancel_requires_confirmation_and_never_terminates_on_pending_or_negative`
    covering pending status, failed status, negative `{cancelled: false, error: ...}`, and
    confirmed/`204 No Content` responses.
  - Added real-PostgreSQL HTTP regression
    `provider_cancel_pending_or_negative_keeps_deployment_active_and_alpha_pending_undispatched`:
    an active Gitea alpha deployment with a retained pending alpha commit receives pending and
    negative cancel responses (deployment remains `building`, retained pending commit remains
    queued, zero additional deployment/provider dispatch/requests beyond the cancel calls), then
    a confirmed cancellation transitions to `cancelled` and drains the pending alpha commit
    exactly once through the provider.
- **Replay identity/retry and desktop frozen destination confirmation re-verified**
  - Existing production replay identity/retry regressions (explicit key bound to immutable beta
    deployment id, implicit fresh-retry lineage and frozen destination revision replay) and the
    desktop production/rollback confirmation frozen destination revision regressions were re-run
    and remain green after the cancellation changes; no production replay or desktop source
    changes were required.
- **Docs**: updated `docs/runbooks/environments.md`, `docs/TESTING.md` and `docs/PLAN.md` with
  confirmed-only cancellation semantics.

### Attempt 40 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib environments` — 23 passed (22 provider + 1 service,
  includes both new cancellation confirmation unit tests).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 49 passed (includes new cancellation HTTP regression and all replay/retry regressions).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 21 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` — 50 files / 426 tests passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw color literals in unchanged `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 41 review-feedback evidence

Latest review feedback addressed:

- **Cancellation contradiction and provider-identity fail-closed**
  - `parse_cancel_confirmation` now aggregates every status/state/conclusion/boolean/error signal
    instead of returning on the first field. Contradictory payloads (e.g. `cancelled: true` with
    `status: running`, `status: cancelled` with `cancelled: false`, or `cancelled: true` with a
    failed/succeeded conclusion) are rejected as `provider_cancel_rejected`; a Gitea-style
    `status: completed, conclusion: cancelled` pair remains confirmable, while `completed` alone
    never confirms.
  - Added `validate_cancel_response_identity` before Gitea Actions and generic webhook cancel
    parsing: a response echoing a mismatched run/workflow id, deployment/environment/project id,
    commit sha, version/tag, image tag or provider fails closed as
    `provider_cancel_identity_mismatch` without accepting confirmation.
  - `cancel_deployment` independently verifies the cancellation report's run id, exact commit,
    version tag and image tag against the immutable dispatch handle before any status mutation,
    pending-alpha drain or audit/event write.
  - Extended both provider adapter tests with contradictory field and mismatched identity response
    cases that must never return `Cancelled`, before the final confirmed response.
  - Extended real-PostgreSQL HTTP regression
    `provider_cancel_pending_or_negative_keeps_deployment_active_and_alpha_pending_undispatched`
    with contradictory-field, mismatched-run-id and mismatched-commit responses, asserting each
    leaves the active deployment `building`, keeps the retained pending alpha commit queued,
    makes zero extra provider dispatch requests, and only the later confirmed cancellation drains
    the pending alpha commit once.
- **Production replay identity and mixed retry handling**
  - Implicit production replay lookup now also resolves an existing production deployment for
    the same immutable beta deployment id even when the original request used an explicit key
    (multi-approval first approver explicit key, later approver no key). Retrying the no-key
    approval while active or after success replays the same durable deployment without creating a
    duplicate deployment/approval or provider dispatch.
  - Added real-PostgreSQL HTTP regression
    `production_multi_approval_mixed_explicit_and_implicit_retry_replays_over_http` covering
    explicit-first/no-key-second approval completion, active replay, post-success replay with and
    without the original frozen destination revision, explicit replay, and asserting one
    deployment, two durable approvals and one provider dispatch.
- **Desktop frozen destination confirmation re-verified**
  - Existing desktop regressions freeze both the production target beta snapshot and destination
    revision (`keeps the frozen production target and destination revision when newer beta and
    edit arrive`) and the rollback target/destination revision; re-run green with 21 AT-S16 tests.
- **Docs**: updated `docs/PLAN.md`, `docs/TESTING.md`, `docs/runbooks/environments.md` with
  cancellation contradiction/identity rules and mixed multi-approval replay semantics.

### Attempt 41 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/atrium_test`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib` — 52 passed (includes both extended cancellation adapter tests).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 50 passed (includes extended cancellation regression and new mixed explicit/implicit multi-approval replay regression).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx --testTimeout=30000)` — 21 passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 42 review-feedback evidence

Latest review feedback addressed:

- **Production replay identity excludes rollback action collisions**
  - The implicit production-approval replay lookup now excludes rollback deployments
    (`rollback_of_deployment_id` empty in both row and snapshot) and requires the immutable
    production `approval` snapshot record. Rollback deployments copy the target's
    `beta_deployment_id`/`environment_kind = production` provenance, so previously a successful
    rollback could be returned as an idempotent replay of a production approval or hide the
    original/retried approval attempt behind the rollback's `succeeded` status.
  - `production_replay_matches` independently rejects rollback/non-approval snapshots, so reusing
    a rollback deployment's explicit `Idempotency-Key` for a production approval returns
    `409 idempotency_conflict` without mutation or dispatch instead of replaying the rollback.
- **Retry handling across explicit -> implicit identities**
  - A failed explicit-key production approval retried without a key now resolves as a fresh
    implicit attempt (not a replay of the failed explicit row or a rollback), and active/successful
    no-key repeats replay that fresh retry with the original frozen destination revision.
- **Real-PostgreSQL regression added**
  - `production_replay_identity_excludes_rollbacks_and_retries_failed_explicit_approvals_over_http`
    creates two stable beta snapshots/production approvals, rolls back with an explicit key whose
    rollback snapshot copies the target beta deployment id, and proves: implicit replay of the
    original approval returns the original approval deployment (not the rollback), explicit key
    reuse for production approval yields `409 idempotency_conflict` with zero mutation/dispatch,
    and a failed explicit-key approval + no-key retry creates a distinct fresh deployment whose
    active and successful repeats replay that retry without duplicate deployments/dispatch.
- **Desktop destination revision confirmation regression added**
  - `captures the current destination revision when a production confirmation dialog is reopened`
    keeps the open dialog frozen at revision 1 across a concurrent destination edit, then proves
    a freshly opened confirmation captures revision 2 (display and submitted `expected_revision:
    2`) and completes the deployment instead of reusing stale state. AT-S16 desktop suite is now
    22 tests.
- **Docs**: updated `docs/runbooks/environments.md` and `docs/TESTING.md` with rollback replay
  exclusion and explicit/implicit retry semantics.

### Attempt 42 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib environments` — 23 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 51 passed (includes the new rollback replay identity/retry regression).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- Desktop TypeScript/Vitest could not be executed locally in this fresh worktree because
  `apps/desktop/node_modules` and shared package builds are absent (no installed workspace Node
  dependencies); the new regression follows the existing Vitest/fake-Hub API patterns and the
  desktop source itself required no product changes (the destination revision was already frozen
  per dialog open).
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 43 verification evidence (desktop dependencies installed and full suite run)

Addresses the attempt 42 review feedback by installing the repository-local Node dependencies,
building all required shared packages and running desktop typecheck plus the full desktop Vitest
suite on the reviewed revision:

- Installed local dependencies with `npm ci --no-audit --no-fund` in `apps/desktop`,
  `packages/tokens`, `packages/annotations` and `packages/ui` (Node v24.15.0 / npm 11.12.1 from the
  worker's local toolchain), then built shared packages in order with `npm run build` in
  `packages/tokens`, `packages/annotations` and `packages/ui`.
- Running the AT-S16 desktop suite exposed one fixture bug in the newly added
  `captures the current destination revision when a production confirmation dialog is reopened`
  regression: it supplied the stable beta snapshot only in `productionTargets`, not in
  `environmentDeployments`, so the fake Hub API's `deployProduction` returned `404 not_found`
  and the correctly behaving dialog stayed open. The test fixture now seeds
  `environmentDeployments: { [BETA_ID]: [betaDeployment] }`; no product source change was needed.
- `(cd apps/desktop && npm run typecheck)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx
  --testTimeout=30000)` — 22 passed (including the new reopened-confirmation destination revision
  regression and the frozen-target/revision regressions).
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` — full
  desktop suite: 50 files / 427 tests passed.
- `(cd apps/desktop && npm run lint:colors)` — only the 17 pre-existing raw color literals in
  unchanged `tests/p6_03_hub_theme.test.tsx`; AT-S16 files clean.
- `cargo fmt --all -- --check` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib environments` — 23 passed.
- `DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres
  TEST_DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres cargo test -p atrium-server --test
  at_s16_environments_http -- --test-threads=4` — 51 passed (all production replay identity/retry,
  rollback exclusion, beta promotion replay/retry and frozen-confirmation HTTP regressions).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_migration -- --test-threads=2` — 2 passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project
  instructions.


## Attempt 44 review-feedback evidence

Latest review feedback addressed:

- **Conflicting URL aliases with owner-bound secrets fail closed**
  - Provider configuration URL alias resolution (`base_url`/`gitea_url` for Gitea Actions and
    `webhook_url`/`url` for generic webhook) now uses one canonical alias validator that rejects
    disagreeing aliases with `InvalidConfig("conflicting_url_aliases")` at config-shape validation,
    secret-binding requirement derivation, dispatch request building, candidate composition and
    handle destination validation. Identical aliases (after trimming a trailing slash) still
    resolve normally.
  - Endpoints reject conflicting alias configs on environment create/PATCH with `422
    validation_failed` before persistence, secret-binding authorization or provider dispatch.
  - Added isolated provider regression
    `conflicting_url_aliases_with_owner_bound_secret_never_dispatch`: an owner binding for the
    authorized alias destination is present, both alias orders are tested for Gitea trigger/build
    and generic webhook trigger/cancel/compose, and the isolated recording transports assert zero
    outbound requests. Extended the real-PostgreSQL HTTP secret-binding regression with
    conflicting-alias create and PATCH attempts asserting persisted state unchanged and zero Gitea
    transport requests.
- **Candidate artifact digest confirmation for beta, production and rollback**
  - `ProviderStatusReport` now carries the provider-reported `artifact_digest`; provider status
    parsing requires candidate-scoped requests (candidate facts present for beta candidates,
    production approvals and candidate rollbacks) to echo the exact immutable frozen digest before
    returning success. Missing digests return a terminal failed report
    (`missing_artifact_digest_confirmation`), mismatched digests return `artifact_digest_mismatch`.
  - `confirm_provider_success` independently verifies the reported digest against candidate-scoped
    deployment snapshots (candidate, production and rollback) before any succeeded transition, and
    FakeProvider reports the digest from candidate facts.
  - Added isolated provider regression
    `candidate_artifact_digest_missing_or_mismatched_fails_beta_production_and_rollback`: for each
    lane (beta candidate, production approval, rollback) matching digest succeeds, missing and
    mismatched digests fail via `parse_status`, and the Gitea polling path over an isolated
    recording transport returns failed for missing/mismatched statuses and succeeds only for the
    matching digest. Updated Gitea candidate/production/rollback HTTP fixtures with matching
    digests.
- **Docs**: updated `docs/TESTING.md` and `docs/runbooks/environments.md` with conflicting alias
  rejection and candidate artifact digest confirmation rules.

### Attempt 44 checks

Executed against isolated local PostgreSQL 17.12 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib` — 54 passed (includes the two new provider regressions;
  `environments` module 25 tests).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_http -- --test-threads=4` — 51 passed (includes extended conflicting-URL-alias HTTP regression and candidate digest fixtures).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test at_s16_environments_migration -- --test-threads=2` — 2 passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per project instructions.

## Attempt 45 review-feedback evidence

Retry guidance addressed:

- **Conflicting URL aliases with an owner-bound secret never dispatch**
  - Extended the isolated provider regression
    `conflicting_url_aliases_with_owner_bound_secret_never_dispatch` to cover both Gitea and
    generic webhook aliases (`base_url`/`gitea_url`, `webhook_url`/`url`) across trigger,
    dispatch build, poll, cancel and candidate composition after an authorized dispatch. Every
    conflicting-alias operation fails closed with `conflicting_url_aliases`; recorded transport
    request counts remain at the single authorized dispatch and every recorded request URL is
    asserted to target only `authorized.example.invalid` (never the `unauthorized` alias host).
  - Added real-PostgreSQL HTTP regression
    `conflicting_webhook_url_aliases_with_owner_bound_secret_never_dispatch_over_http` creating
    and PATCHing generic-webhook environments with conflicting aliases while an owner binding for
    the authorized destination exists: create/PATCH reject with `422 validation_failed`
    (`conflicting_url_aliases`), no environment is persisted, persisted config is unchanged and
    the isolated transport records zero requests; a later identical-alias (trailing slash)
    environment dispatches only to the owner-authorized destination without leaking the secret.
    The existing Gitea secret-binding HTTP regression continues to assert zero provider transport
    requests across both conflicting alias orders for create and PATCH.
- **Candidate artifact digest gate for beta, production and rollback**
  - Extended `candidate_artifact_digest_missing_or_mismatched_fails_beta_production_and_rollback`
    to exercise both operational providers (Gitea Actions and generic webhook) over isolated
    recording transports for beta candidate, production approval and rollback lanes: matching
    digest succeeds, while missing digest reports `missing_artifact_digest_confirmation` and a
    different digest reports `artifact_digest_mismatch`, never `Succeeded`.
  - Added service unit regression
    `candidate_artifact_digest_gate_rejects_missing_and_mismatched_for_every_candidate_lane`
    proving `confirm_provider_success` rejects missing/mismatched digests for beta candidate,
    production and rollback snapshots before any succeeded transition, accepts only the exact
    frozen digest, and fails closed for a candidate snapshot with its digest stripped/tampered
    (`missing_candidate_artifact_digest`).
  - Added test-only fake-provider `missing_digest`/`mismatch_digest` outcomes (whitelisted and
    documented) and real-PostgreSQL HTTP regression
    `missing_or_mismatched_candidate_artifact_digest_never_produces_successful_beta_production_or_rollback_over_http`:
    beta promotion, production approval and production rollback with missing or mismatched
    candidate digests persist `failed` deployments with the exact error codes and null confirmed
    commit, never move `current_deployment_id`, never supersede the live production deployment,
    and matching digests subsequently succeed for all three lanes.
- **Docs**: updated `docs/TESTING.md` and `docs/runbooks/environments.md` for full-path alias
  rejection, both-adapter/serviced digest confirmation, and fake provider digest outcomes.

### Attempt 45 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib` — 55 passed (environments module 26: 24 provider + 2
  service).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_http -- --test-threads=4` — 53 passed (includes both new HTTP regressions).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_migration -- --test-threads=2` — 2 passed.
- Desktop source/tests unchanged in this attempt; `apps/desktop/node_modules` is absent in this
  fresh worktree (no desktop code was modified).
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
  project instructions.

## Attempt 46 review-feedback evidence

Latest review feedback addressed:

- **Desktop edit preserves provider options and alias destinations**
  - `EnvironmentsPanel` now loads alias-based provider destinations (`base_url`/`gitea_url` for
    Gitea Actions and `webhook_url`/`url` for generic webhooks) into the edit form and merges
    edits onto the existing provider configuration when the provider lane is unchanged. Unknown
    provider options such as a non-default `candidate_workflow` and unchanged alias keys are
    persisted verbatim; editing the destination itself removes stale alias keys before writing the
    canonical key so conflicting aliases cannot be introduced from the UI.
  - Added two desktop regressions in `apps/desktop/tests/at-s16-environments.test.tsx`:
    `keeps candidate_workflow and aliased Gitea destinations when only the name is edited` and
    `keeps aliased generic webhook URLs when only the name is edited`. Each seeds an existing
    environment, edits only its name, saves, and asserts both the `updateEnvironment` request and
    the persisted fake-API state retain the exact original `provider_config` (including
    `candidate_workflow` and `gitea_url`/`url` destinations). AT-S16 desktop suite is now 24
    tests.
- **Docs**: updated `docs/TESTING.md` and `docs/runbooks/environments.md` with desktop edit
  preservation semantics.

### Attempt 46 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets, Node v24.15.0 from
`/var/lib/atrium-worker/tmp/node`:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx
  --testTimeout=30000)` — 24 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` —
  full desktop suite: 50 files / 429 tests passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_migration --test at_s16_environments_http -- --test-threads=4` — 53 HTTP
  + 2 migration tests passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
  project instructions.

## Attempt 47 review-feedback evidence

Latest review feedback addressed:

- **Production refresh/cancel restricted to authorized production operators**
  - Server: refresh and cancel now share `authorize_deployment_lane_operation` with rollback;
    production environments require `EnvironmentApprove` + `environment:approve` capability held
    by a human manager/owner session, while PATs (deploy-only or approve-scoped) and member
    sessions are denied before the provider is touched. Non-production lanes still require the
    member `environment:deploy` capability.
  - Desktop: `EnvironmentsPanel` derives production refresh/cancel visibility and action guards
    from `canApproveEnvironment` (human manager/owner session) instead of `canDeployEnvironment`;
    member and manager-PAT production controls are absent while non-production member refresh/
    cancel remains available.
  - Added real-PostgreSQL HTTP regression
    `production_refresh_and_cancel_require_human_approval_operator_over_http`: seeds a real
    production deployment over a recording Gitea fixture, verifies member session, member
    deploy-only PAT, manager deploy-only PAT and manager approve PAT are denied with unchanged
    `building` status, unchanged current pointer, unchanged audit count, one dispatch event and
    exactly one provider request (zero additional calls), then verifies manager session refresh
    and owner session cancel succeed plus non-production member refresh/cancel. HTTP suite is now
    54 tests.
  - Added desktop regression `restricts production refresh and cancel controls to authorized
    human operators`: manager session can refresh/cancel production; member sees no production
    refresh/cancel but retains alpha refresh/cancel; manager deploy-only and approve PATs see no
    production refresh/cancel controls. Desktop AT-S16 suite is now 25 tests.
- **Retry-guidance regressions retained and re-run**
  - Conflicting URL aliases with an owner-bound secret continue to be covered by the isolated
    provider regression `conflicting_url_aliases_with_owner_bound_secret_never_dispatch`
    (recorded transport URLs asserted authorized-only across trigger/poll/cancel/compose for both
    adapters) and real-PostgreSQL HTTP regressions for both Gitea and generic webhook create/PATCH
    with zero transport requests.
  - Missing/mismatched candidate artifact digests continue to be covered by isolated provider
    tests for Gitea and generic webhook across beta/production/rollback, the service digest gate
    unit test, and the real-PostgreSQL HTTP regression asserting failed deployments, null
    confirmed commit, unchanged live pointer and no supersede.
- **Docs**: updated `docs/TESTING.md` and `docs/runbooks/environments.md` with production
  refresh/cancel authorization and test counts.

### Attempt 47 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets, Node v24.15.0 from
`/var/lib/atrium-worker/tmp/node`:

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_http --test at_s16_environments_migration -- --test-threads=4` — 54 HTTP +
  2 migration tests passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test --workspace --all-targets` — passed (all
  workspace test targets, 185 test result blocks ok, zero failures).
- `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx
  --testTimeout=30000)` — 25 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` —
  full desktop suite: 50 files / 430 tests passed.

## Attempt 48 review-feedback evidence

Latest review feedback addressed:

- **Operational provider dispatches bound to the immutable approved artifact**
  - `validate_provider_request` now fails closed with `candidate_identity_missing` before any
    secret resolution or transport call for candidate-scoped requests that lack server-verified
    candidate facts: source type `candidate`, production-lane requests, or any request carrying
    candidate facts. Missing/invalid `artifact_digest`, `tree_sha`, head commit or source commits
    still reject with `candidate_identity_missing`; candidate source without facts keeps
    `candidate_verification_missing`. Non-candidate alpha/custom direct deployments and
    non-candidate rollbacks on reclassified beta environments remain allowed.
  - Gitea Actions `workflow_dispatch` inputs and generic webhook bodies/handles now carry the
    immutable approved `artifact_digest`, `tree_sha` and `source_commits` (derived from the
    frozen candidate manifest via the service's `provider_request_for`, which also reads snapshot
    `candidate_identity`/`artifact_digest` fallbacks and marks production-lane requests
    candidate-scoped). Secrets remain only in outbound headers and are never present in payloads
    or persisted handles.
  - Added isolated provider regression
    `operational_dispatch_payloads_bind_immutable_artifact_and_reject_missing_identity` over
    recording transports for both Gitea Actions and generic webhook across beta candidate,
    production and rollback lanes: exact outbound payload fields and handle digest asserted,
    resolved secret absent from payloads, missing candidate facts and missing digest rejected
    with zero recorded requests, and status echo with a different digest never succeeds.
  - Extended the real-PostgreSQL HTTP composition Gitea regression to assert the beta dispatch
    request body carries the approved `artifact_digest`, `tree_sha` and `source_commits` and
    never leaks the provider token.
- **Deployment state exposed on board task cards**
  - `BoardView` now queries `getTaskDeployments` (shared query-key/SSE invalidation) for top-level
    and child task cards and renders deployment badges: `Deployed` with the current environment
    name(s), `Not deployed`, or warning-styled `Not deployed` plus EN/CS checkout-sync
    needs-attention text when `checkout_sync_needs_attention` is true. Data attributes
    `data-board-deployment`, `data-board-deployment-environments` and
    `data-board-deployment-attention` expose the state for accessibility/tests. Added
    `board.deployment.needsAttention` EN/CS catalog keys.
  - Added desktop regression `renders deployed environment and checkout-sync attention honestly
    on board cards` (deployed done card shows `Deployed` + `Alpha`; attention card shows
    `Not deployed` + `Checkout sync needs attention` and never `Deployed`). AT-S16 desktop suite is
    now 26 tests.
- **Retry-guidance regressions retained and re-run**
  - Conflicting URL alias (`base_url`/`gitea_url`, `webhook_url`/`url`) owner-bound-secret
    regressions continue to assert authorized-only recorded transport URLs and zero unauthorized
    outbound requests for trigger/poll/cancel/compose across both adapters, plus HTTP create/PATCH
    zero-transport rejection.
  - Missing/mismatched candidate artifact digest regressions continue to cover isolated provider
    parse + Gitea/webhook isolated poll paths for beta/production/rollback, the service digest
    gate and real-PostgreSQL HTTP failures with unchanged live pointers/no supersede.
- **Docs**: updated `docs/TESTING.md` and `docs/runbooks/environments.md` with outbound artifact
  binding and board-card deployment visibility/tests.

### Attempt 48 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets:

- `cargo fmt --all -- --check` — passed (re-run below).
- `cargo test -p atrium-server --lib environments` — 27 passed (new outbound payload/identity
  regression included).
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_http --test at_s16_environments_migration -- --test-threads=4` — 54 HTTP
  + 2 migration tests passed (after fixing the production fake-lane payload assertion placement and
  keeping reclassified-beta custom rollback compatible with candidate-scoped validation).
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `cargo test -p atrium-server --lib` — 56 passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- Desktop: `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed;
  `./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx tests/p6_03_hub_board.test.tsx
  tests/board-attention.test.tsx --testTimeout=30000 --maxWorkers=4` — 3 files / 35 tests passed;
  full desktop suite `./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000` —
  50 files / 431 tests passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
  project instructions.

## Attempt 49 review-feedback evidence

Latest review feedback addressed:

- **Candidate composition evidence fails closed across nested and outer reports**
  - `parse_candidate_composition_body` now validates every report level (outer envelope plus
    arbitrarily nested `composition` objects, bounded depth): failure/error/conflict/test-failure
    evidence at any level dominates, tests must be explicitly true across all levels that state
    them, malformed/non-object nested reports fail closed (`composition_report_invalid`), and
    scalar/array identity evidence (head/tree/artifact/base/source commits/verified ancestors)
    must agree across levels or fail as `composition_evidence_mismatch`; final success also
    requires an explicit success status.
  - Persisted candidate manifest consistency now also cross-checks nested `verification`
    identity/source commits against outer manifest fields and snapshot `candidate_identity`
    (including snapshot `candidate_digest`/`artifact_digest`/`composition_tree_sha`) before beta
    promotion, production approval or rollback dispatch; candidate digest must match manifest
    digest.
  - Added isolated provider regression
    `candidate_composition_nested_and_outer_reports_fail_closed` covering outer tests-false,
    conflicts, error-without-status, success-false, artifact/head/source/base/ancestor mismatches,
    non-object nested reports, inner-false/outer-true, and webhook adapter nested digest mismatch.
  - Added real-PostgreSQL HTTP regression
    `nested_and_outer_composition_evidence_fails_closed_over_http`: six contradictory nested/outer
    composition responses reject with `409 conflict` and zero persisted candidate/deployment/
    dispatch, a valid agreeing nested report freezes one candidate, and tampering either the outer
    manifest identity or nested `verification` identity fails promotion closed with zero provider
    dispatch.
- **Every operational webhook has a working confirmation path**
  - `generic_webhook` now requires a valid `status_url` in provider config validation, secret
    binding requirements, handle destination validation and dispatch: configs without it are
    rejected (`422 validation_failed`, `status_url`/`secret_binding_required`), `trigger` fails
    before resolving secrets or touching the transport, and poll never returns an unconfirmable
    pending deployment for a missing status URL. Desktop form validation and EN/CS labels require
    the status URL (no longer marked optional) and the edit flow preserves/round-trips it.
  - Added isolated provider regression
    `generic_webhook_requires_status_url_confirmation_path` (shape/requirements rejection, zero
    transport requests on missing status URL/dispatch, handle destination mismatch with zero
    extra transport calls) and real-PostgreSQL HTTP regression
    `generic_webhook_requires_working_status_confirmation_path_over_http` (missing status rejected
    with zero requests, unbound status destination rejected, bound status dispatch + poll confirms
    exact commit and persists the current deployment pointer).
  - Added desktop regression `requires a status URL confirmation path before saving a generic
    webhook`; AT-S16 desktop suite is now 27 tests.
- **Gitea polling independent of the latest-run window**
  - Gitea dispatch handles now persist the run-specific status URL
    `/api/v1/repos/{repository}/actions/runs/{run_id}` (no `?limit=` list window); deployment
    polling and candidate composition polling both GET that exact run endpoint, validate the
    handle's status URL against the exact run URL, and still require returned run id + exact
    commit/tag/image/artifact confirmation.
  - Added isolated provider regression
    `gitea_polling_uses_run_specific_endpoint_independent_of_latest_window` (deployment poll and
    candidate compose poll both assert direct run URL and no list/limit query) and
    real-PostgreSQL HTTP regression `gitea_polling_uses_run_specific_endpoints_over_http`
    (deployment refresh succeeds from a run-specific response and persisted handle URL asserts
    the direct endpoint; candidate composition poll uses the direct run endpoint over HTTP).
- **Retry-guidance regressions retained and re-run**
  - Conflicting URL aliases with an owner-bound secret remain covered with authorized-only
    recorded URLs and zero unauthorized outbound requests; missing/mismatched candidate artifact
    digests remain covered across beta/production/rollback isolated provider + service + HTTP
    regressions.

### Attempt 49 checks

Executed against isolated local PostgreSQL 17 on `127.0.0.1:55432`
(`DATABASE_URL`/`TEST_DATABASE_URL` = `postgres://atrium@127.0.0.1:55432/postgres`), isolated
fake/recording provider fixtures only, no live deployments/network/secrets, Node v24.15.0 from
`/var/lib/atrium-worker/tmp/node` (offline npm cache; packages tokens/ui/annotations built):

- `cargo fmt --all -- --check` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo test -p atrium-server --lib environments` — 30 passed (28 provider + 2 service).
- `cargo test -p atrium-server --lib` — 59 passed.
- `cargo test -p atrium-core --lib environments` — 19 passed.
- `cargo test -p atrium-contracts --lib environments` — 4 passed.
- `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
  at_s16_environments_http --test at_s16_environments_migration -- --test-threads=4` — 57 HTTP +
  2 migration tests passed.
- Desktop `(cd apps/desktop && ./node_modules/.bin/tsc -p tsconfig.json --noEmit)` — passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run tests/at-s16-environments.test.tsx
  --testTimeout=30000)` — 27 passed.
- `(cd apps/desktop && ./node_modules/.bin/vitest run --maxWorkers=4 --testTimeout=30000)` —
  50 files / 432 tests passed.
- Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
  project instructions.

## Attempt 50 review-feedback evidence

Latest review feedback addressed:

- **Operational provider transport hardened**
  - `ReqwestHttpTransport::send` now validates every outbound request (method allowlist, bounded
    canonical HTTP(S) URL via the same credential/secret-query/fragment sanitizer used for
    persisted URLs, and header name/value injection checks) before building/sending; redirects
    and proxies remain disabled. Config shape now rejects non-canonical key case variants
    (`unknown_key`), and URL alias resolution scans every supplied alias key case-insensitively
    and rejects disagreement (`conflicting_url_aliases`) across secret-binding requirements,
    dispatch/compose/poll/cancel/handle validation and both Gitea and generic webhook adapters.
  - Isolated regressions: `outbound_transport_request_validation_rejects_unsafe_urls_and_headers`
    and extended `conflicting_url_aliases_with_owner_bound_secret_never_dispatch` with mixed-case
    `Gitea_Url`/`URL`/`STATUS_URL` alias conflicts asserting zero recorded transport requests and
    authorized-only destinations; HTTP create/PATCH regressions reject mixed-case alias keys with
    `422 validation_failed` and zero provider transport requests.
- **All supplied deployment identity aliases validated consistently**
  - Provider status parsing now uses a strict alias validator: every supplied commit alias
    (`head_sha`/`commit_sha`/`head_commit`/`sha`), tag alias (`version_tag`/`tag`), image tag and
    artifact digest alias (`artifact_digest`/`bundle_digest`) must be a valid string and agree,
    and every run-id alias (`id`/`run_id`/`workflow_run_id`/`runId`) must agree across dispatch,
    status selection and polling. Malformed or conflicting aliases fail closed
    (`invalid_identity_alias`, `conflicting_identity_aliases`, `invalid_run_correlation`,
    `conflicting_run_correlation`) rather than preferring one alias.
  - Service snapshot identity reads (`candidate_identity`, manifest, nested verification and
    top-level `artifact_digest`/`composition_tree_sha`/`commit_sha`/source commits) now require
    all supplied aliases to agree; conflicts fail closed in provider request facts,
    `candidate_identity_from_snapshot` and the pre-success artifact digest gate with
    `conflicting_candidate_identity_aliases`.
  - Isolated provider regressions:
    `candidate_artifact_digest_missing_or_mismatched_fails_beta_production_and_rollback` now
    also drives conflicting `artifact_digest`/`bundle_digest` status payloads through Gitea and
    generic webhook polling for beta, production and rollback lanes (never `Succeeded`) while an
    alias-only matching digest still confirms; new
    `conflicting_deployment_identity_aliases_fail_closed_across_status_and_poll` covers
    commit/tag/malformed-digest/run-id alias conflicts. Service digest gate unit test now also
    covers conflicting manifest, `candidate_identity` and nested verification digest aliases for
    every candidate lane.
- **Docs**: updated `docs/TESTING.md`, `docs/runbooks/environments.md` and this task file with
  the mixed-case/tampered alias regression coverage and candidate artifact digest fail-closed
  matrix.
- **Checks re-run against isolated local PostgreSQL 17**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo test -p atrium-core --lib environments` — 19 passed.
  - `cargo test -p atrium-contracts --lib environments` — 4 passed.
  - `cargo test -p atrium-server --lib environments` — 32 passed (30 provider + 2 service).
  - `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
    at_s16_environments_http -- --test-threads=4` — 57 passed (real PostgreSQL, isolated
    fake/recording providers only, no live deployments).
  - `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --lib --test
    at_s16_environments_migration -- --test-threads=4` — 61 lib tests + 2 migration tests passed.
  - Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
    project instructions.

## Attempt 51 review-feedback evidence

Latest review feedback addressed:

- **Conflicting URL aliases with an owner-bound secret: zero unauthorized outbound requests**
  - Extended `conflicting_url_aliases_with_owner_bound_secret_never_dispatch` so every supplied
    Gitea/generic-webhook alias key (including mixed-case `Gitea_Url`, `BASE_URL`, `URL`,
    `STATUS_URL`, `CANCEL_URL` and `cancel_url`) is rejected across trigger/build, poll, cancel
    and candidate-compose before secret resolution or transport access for both adapters, with
    recorded outbound URLs asserted authorized-only and request counts unchanged.
  - Added real-PostgreSQL HTTP regression
    `tampered_conflicting_url_aliases_with_owner_bound_secret_fail_closed_without_unauthorized_requests_over_http`:
    after one authorized Gitea dispatch, the persisted `provider_config` is tampered with
    conflicting canonical and mixed-case URL aliases; cancel returns `409 conflict`, refresh and
    new triggers fail closed without provider dispatch, the transport still holds only the
    original authorized request (never targeting the unauthorized host), and no secret is
    persisted. Extended the Gitea and generic-webhook HTTP alias regressions with mixed-case
    `PATCH` rejections that keep the stored provider config unchanged and make zero provider
    requests; extended the webhook tampered-config regression to cover unauthorized `url` alias
    fail-closed cancel/refresh with authorized-only recorded URLs.
- **Isolated provider regression: missing/mismatched candidate artifact digests can never
  produce successful beta, production or rollback deployments**
  - Added
    `candidate_artifact_digest_missing_mismatched_malformed_or_conflicting_never_confirms_any_lane`:
    for beta, production and rollback lanes across both Gitea Actions and generic webhook, a
    missing/empty/malformed/non-immutable candidate artifact digest is rejected before trigger or
    rollback dispatch with zero outbound requests; isolated provider poll responses with missing,
    malformed, mismatched, empty-alias or conflicting `artifact_digest`/`bundle_digest` values
    never return `Succeeded` (they fail closed as `Failed` with
    `missing_artifact_digest_confirmation`/`artifact_digest_mismatch` or error with
    `invalid_identity_alias`/`conflicting_identity_aliases`).
- **Checks re-run against isolated local PostgreSQL 17**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo test -p atrium-core --lib environments` — 19 passed.
  - `cargo test -p atrium-contracts --lib` — 54 passed (includes SSH URL regressions in
    `updates` and environments contracts).
  - `cargo test -p atrium-server --lib environments` — 33 passed (31 provider + 2 service).
  - `cargo test --workspace --lib` — passed (contracts 54, core 71, renderer 10, server 62,
    worker 48).
  - `DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres
    TEST_DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres cargo test -p atrium-server
    --test at_s16_environments_http -- --test-threads=4` — 58 passed (real PostgreSQL, isolated
    fake/recording providers only, no live deployments).
  - `DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres
    TEST_DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres cargo test -p atrium-server
    --test at_s16_environments_migration -- --test-threads=4` — 2 passed.
  - Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
    project instructions.

## Attempt 52 review-feedback evidence

Latest review feedback addressed:

- **Two automatic alpha environments: second idempotency conflict isolated from first dispatch**
  - Refactored automatic alpha deployment processing so each environment runs inside its own
    PostgreSQL savepoint. A failure in one alpha environment (for example an idempotency conflict
    after an earlier environment already dispatched its provider) is caught and rolled back only
    for that environment; earlier environments' deployments, provider handles, timeline events
    and audit rows remain persisted, and checkout sync still commits `succeeded`.
  - Failure visibility: the failing environment receives a durable failed deployment
    (`provider_dispatch_idempotency_conflict`, provider status `idempotency_conflict`, no
    `provider_dispatched` event), a failed status timeline/event and an
    `environment.alpha_auto_deploy_failed` audit row (with safe error metadata and no secrets).
    An already-existing conflicting deployment row is never overwritten; its id is linked from
    the failure audit.
  - Replay idempotency: replaying the same checkout-sync completion or a second confirmed sync
    for the same reviewed merge commit (new run, same task/commit) reuses the stored
    deployments/claims without a duplicate provider transport request, duplicate pending row or
    duplicate audit/failure rows.
  - Added real-PostgreSQL HTTP regression
    `two_alpha_auto_envs_isolate_second_idempotency_conflict_and_replay_once` using two auto
    alpha environments and an isolated Gitea fixture transport: seeds a conflicting durable
    `environment_dispatch_claims` row for the second environment at its deterministic
    idempotency key/different commit, verifies exactly one outbound dispatch to the authorized
    destination, first deployment/provider handle (`run_id`, image tag, status URL, exact
    commit/deployment/environment ids) and trigger audit remain persisted, checkout sync is
    `succeeded`, second environment failed deployment/timeline/API view/failure audit are visible,
    no secret is persisted, and both completion replay and a second confirmed sync never dispatch
    again (claims/deployments/pending/audit stable).
- **Docs**: updated `docs/TESTING.md` (59 HTTP tests + new regression summary),
  `docs/runbooks/environments.md` (per-environment savepoint isolation, visible
  `provider_dispatch_idempotency_conflict`/`environment.alpha_auto_deploy_failed`, replay and
  troubleshooting guidance) and `docs/PLAN.md` AT-S16 checkbox evidence.
- **Checks re-run against isolated local PostgreSQL 17 on `127.0.0.1:55432` (isolated
  fixture provider transport only, no live deployments/network/secrets)**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo test -p atrium-server --test at_s16_environments_http
    two_alpha_auto_envs_isolate_second_idempotency_conflict_and_replay_once` — passed.
  - `DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres
    TEST_DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres cargo test -p atrium-server
    --test at_s16_environments_http --test at_s16_environments_migration -- --test-threads=4` —
    59 HTTP + 2 migration tests passed.
  - `cargo test --workspace --lib` — passed (contracts 54, core 71, renderer 10, server 62,
    worker 48).
  - Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
    project instructions.

## Attempt 53 review-feedback evidence

Latest review feedback addressed:

- **Conflicting deferred claim during terminal refresh (real PostgreSQL + HTTP)**
  - `drain_pending_alpha_deployments_in_tx` now isolates each pending commit in its own
    PostgreSQL savepoint. A conflicting durable dispatch claim (or recoverable SQL error) while
    draining after a confirmed terminal refresh no longer rolls back the confirmed deployment
    state, provider handle, timeline events or trigger audit. The failed pending commit is
    recorded as a durable failed deployment (`provider_dispatch_idempotency_conflict`, provider
    status `idempotency_conflict`), a failed timeline event and an
    `environment.alpha_auto_deploy_failed` audit row (`deferred: true`, exact `commit_sha` and
    `deployment_id`); the existing conflicting claim is never overwritten and subsequent pending
    commits continue to dispatch in FIFO order. Replaying the terminal refresh and the original
    sync completions never duplicates provider dispatch, claims, deployments or failure audits.
  - Added real-PostgreSQL HTTP regression
    `deferred_alpha_conflicting_claim_during_terminal_refresh_is_isolated_and_progresses_over_http`.
- **Recoverable SQL failure on the second automatic alpha environment (real PostgreSQL + HTTP)**
  - The per-environment automatic alpha savepoint handler no longer returns `Database` errors to
    roll back the whole checkout sync. After rolling back only the failing environment's
    savepoint it records the failure in its own savepoint (failed deployment + timeline + audit
    with `commit_sha`/`environment_id`/`deployment_id`), preserving earlier environments'
    deployments, provider handles, timeline, audit and the succeeded sync. If failure recording
    itself fails, the confirmed sync and earlier environment state still remain intact.
  - Added real-PostgreSQL HTTP regression
    `recoverable_sql_failure_on_second_alpha_env_preserves_first_and_reports_failed_commit_over_http`
    using a one-shot SQL trigger, asserting first environment handle/timeline/audit survival,
    second environment failed commit visibility with zero provider dispatch, and non-duplicating
    replay.
- **Retry guidance regressions re-verified**: conflicting URL aliases with an owner-bound secret
  (isolated provider + real-PostgreSQL HTTP) assert zero outbound requests to unauthorized
  destinations; isolated provider tests cover missing/mismatched/malformed/conflicting candidate
  artifact digests across beta, production and rollback lanes for both Gitea Actions and generic
  webhook adapters.
- **Docs**: updated `docs/PLAN.md`, `docs/TESTING.md` (61 HTTP tests) and
  `docs/runbooks/environments.md` with deferred-commit isolation, recoverable SQL failure
  behavior and troubleshooting.
- **Checks re-run against isolated local PostgreSQL 17 on `127.0.0.1:55432` (isolated fixture
  provider transport only, no live deployments/network/secrets)**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo test -p atrium-server --lib environments` — 33 passed (31 provider + 2 service).
  - `DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres
    TEST_DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres cargo test -p atrium-server
    --test at_s16_environments_http --test at_s16_environments_migration -- --test-threads=4` —
    61 HTTP + 2 migration tests passed.
  - `cargo test --workspace --lib` — passed.
  - Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
    project instructions.


## Attempt 54 review-feedback evidence

Latest review feedback addressed:

- **Automatic alpha reconciliation (unattended progression)**
  - Added `environments::reconcile` background sweep (`spawn_reconciliation_loop`,
    `spawn_reconciliation_loop_with_interval`, `reconcile_once`,
    `ATRIUM_ENVIRONMENT_RECONCILE_INTERVAL_MS` default 15000 ms, `0` disables) spawned from
    `atrium-server` `main.rs` alongside the existing background tasks.
  - `reconcile_environment_deployments_once` polls every active dispatched deployment
    (`building`/`deploying`) using the configured isolated/operational provider adapter, applies
    only provider/CI-confirmed outcomes through the existing exact-identity/approval/conflict
    guards, and automatically drains `environment_pending_alpha_deployments` FIFO once an
    automatic alpha environment becomes idle (both inline after a terminal confirmation and for
    idle environments with retained pending commits). Each deployment/environment sweep runs in
    its own transaction with failures isolated and reported (`failed_environments`) so one
    blocker cannot stop other environments. Queued pre-dispatch production approval requests are
    never polled or dispatched by reconciliation.
- **Transient status-observation failures separated from confirmed terminal outcomes**
  - `ProviderError::is_transient_observation_failure` / `transient_observation_code` classify
    transport/network/timeout `Unavailable`, HTTP `408`, `429` and `5xx` as transient status
    observations, while `400`/`404`, identity/config/tamper rejections and `InvalidConfig` remain
    terminal/fail-closed outcomes.
  - `refresh_deployment` and the reconciliation sweep now share
    `observe_provider_status_in_tx`: a transient observation failure leaves the deployment active
    in its current status (no `failed` transition, no `finished_at`, no current-pointer change,
    no pending-alpha discard) and records an append-only `status_observation_failed` timeline
    event (`transient: true`, stable `error_code`) plus
    `environment.deployment_status_observation_failed` audit row, deduplicating consecutive
    identical outages. Manual refresh during an outage returns HTTP 200 with the unchanged active
    deployment. Later successful polls apply the real confirmed outcome and drain deferred alpha
    commits. Confirmed provider failures/cancellations/mismatches and config/secret/dispatch
    identity rejections keep their existing terminal fail-closed behavior.
- **Real-PostgreSQL regressions with isolated providers**
  - `automatic_alpha_reconciliation_progresses_deferred_queue_unattended_over_http`: real
    PostgreSQL + isolated deterministic fake provider + the spawned background reconciliation
    loop (10 ms interval, no manual refresh): confirms A, automatically dispatches deferred B
    FIFO, confirms B, advances `current_deployment_id` to B, keeps exactly two dispatches/
    deployments, empty pending queue, and honest task deployment summaries.
  - `transient_polling_outages_keep_alpha_active_and_retry_until_confirmed_over_http`: real
    PostgreSQL + isolated Gitea Actions fixture transport: transport `Unavailable` and HTTP
    `503` polling outages (reconcile and manual HTTP refresh) leave A `building` with no failure
    event/error/finished_at/current pointer, preserve deferred B, deduplicate consecutive
    identical outages, record transient timeline/audit entries without leaking the secret; then
    provider recovery confirms exact commit A, drains and dispatches B, and the next sweep
    confirms exact commit B with exactly two dispatches/deployments and no secret leakage.
  - Provider unit test `status_observation_failure_classification_separates_transient_outages_from_terminal_errors`
    covers the transient/terminal error-classification matrix.
- **Docs**: updated `docs/runbooks/environments.md` (automatic reconciliation interval,
  transient observation semantics, troubleshooting), `docs/TESTING.md` (63 HTTP tests, provider
  count 32), `docs/PLAN.md` and this task file.
- **Checks re-run against isolated local PostgreSQL 17 on `127.0.0.1:55432` (isolated fixture
  provider transport only, no live deployments/network/secrets)**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo test -p atrium-server --lib environments` — 34 passed prior to the final provider unit
    test; the new classification test passed separately (`environments::provider::tests::status_observation_failure_classification_separates_transient_outages_from_terminal_errors`).
  - `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
    at_s16_environments_http -- --test-threads=4` — 63 passed (including both new regressions).
  - `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
    at_s16_environments_migration -- --test-threads=4` — 2 passed.
  - `cargo test -p atrium-core environments` — 19 passed.
  - `cargo test -p atrium-contracts --lib` — 54 passed.
  - Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
    project instructions.

## Attempt 55 review-feedback evidence

Latest review feedback addressed:

- **Provider success validation fails closed on contradictory evidence**
  - `parse_status_report` now validates every supplied status/conclusion token, boolean flag
    (`cancelled`/`canceled`, `failed`/`failure`, `success`/`succeeded`/`ok`), non-empty `error`
    field and field type, classifying success/pending/failure/cancelled evidence before any
    success path. Any multi-class contradiction, contradictory boolean, malformed status field or
    error-with-success combination returns a terminal failed report with
    `contradictory_provider_evidence`; success can never override failure/cancel/pending evidence
    (and vice versa).
  - `confirm_provider_success` rejects a success report carrying a non-empty error message with
    `contradictory_provider_evidence` before any succeeded transition/current-pointer change.
  - Provider unit regression `contradictory_provider_status_evidence_fails_closed_before_success`
    covers nine contradictory payload shapes plus consistent running/success payloads.
  - Real-PostgreSQL + isolated Gitea fixture HTTP regression
    `contradictory_provider_success_evidence_fails_closed_over_http`: two contradictory dispatches
    fail closed with no succeeded event and null current pointer, then consistent exact
    confirmation succeeds with no secret leak in events.
- **Authoritative beta confirmation ordering**
  - Latest stable beta selection (both `deploy_production` target validation and
    `production_target` projection) now orders eligible current succeeded beta deployments by the
    append-only `environment_deployment_events` success confirmation event identity
    (`status_changed` → `succeeded` max event id) before any mutable timestamp/id fallback.
  - Real-PostgreSQL + isolated fake-provider HTTP regression
    `production_uses_authoritative_beta_confirmation_order_over_http`: confirms two beta
    environments in order, tampers mutable `finished_at`/`updated_at` so the older confirmation
    looks newer, asserts production target still selects the later-confirmed beta, rejects an
    approval targeting the older beta with `409 conflict`, and approves the authoritative beta.
- **Automatic alpha reconciliation + transient observation outages retained**
  - Re-verified existing real-PostgreSQL isolated-provider regressions
    `automatic_alpha_reconciliation_progresses_deferred_queue_unattended_over_http` and
    `transient_polling_outages_keep_alpha_active_and_retry_until_confirmed_over_http`.
- **Docs**: updated `docs/PLAN.md`, `docs/TESTING.md` (65 HTTP tests, 33 provider tests),
  `docs/runbooks/environments.md` and this task file.
- **Checks re-run against isolated local PostgreSQL 17 on `127.0.0.1:55432` (isolated fixture
  provider transport only, no live deployments/network/secrets)**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo test -p atrium-server --lib environments -- --test-threads=4` — 36 passed.
  - `DATABASE_URL=... TEST_DATABASE_URL=... cargo test -p atrium-server --test
    at_s16_environments_http --test at_s16_environments_migration -- --test-threads=4` — 65 HTTP
    + 2 migration tests passed.
  - Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
    project instructions; no desktop source changed and `apps/desktop/node_modules` is absent in
    this fresh worktree.

## Attempt 56 review-feedback evidence

Latest review feedback addressed:

- **Unattended alpha queue progression across a temporary polling outage**
  - Added real-PostgreSQL + isolated Gitea fixture HTTP regression
    `reconcile_loop_retries_transient_gitea_outages_and_advances_deferred_alpha_unattended_over_http`:
    the spawned background reconciliation loop observes a temporary provider status outage
    (deduped `status_observation_failed` timeline event, deployment remains `building` with no
    `failed` status/finished_at/current pointer and deferred commit retained), then after the
    isolated fixture recovers confirms A, automatically dispatches deferred B FIFO and confirms B
    with exactly two dispatches/deployments, empty pending queue and no secret leak, all without
    any manual refresh call.
- **Provider success classification**
  - `parse_status_report` now treats a completed status carrying the generic boolean
    `success: true` as confirmed success (using `success_signal` rather than requiring a Gitea
    `conclusion` string) while continuing to reject contradictory combinations; extended unit
    regression asserts the completed+boolean-success path.
- **Desktop timeline ordering and transient error handling regressions**
  - `EnvironmentsPanel` sorts deployment timeline events oldest-first by append-only event id and
    renders `status_observation_failed` with localized EN/CS temporary-retrying badge, explanatory
    text and `error_code` (and `provider_confirmation_rejected` localized), while leaving the
    deployment status/row unchanged as active.
  - Added desktop regression
    `orders the deployment timeline oldest-first and renders transient observation outages honestly`
    covering out-of-order API events, building deployment row, EN and CS transient notices, error
    code display and absence of any failed deployment row.
- **Docs**: updated `docs/PLAN.md`, `docs/TESTING.md` (66 HTTP tests, 28 desktop tests) and
  `docs/runbooks/environments.md`.
- **Checks re-run**
  - `cargo test -p atrium-server --lib environments -- --test-threads=4` — 36 passed.
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` — passed.
  - `cargo test --workspace --lib` — passed.
  - `cargo fmt --all -- --check` — passed.
  - Desktop tests could not be executed in this worktree because `apps/desktop/node_modules` and a
    Node runtime are absent; TypeScript changes were kept type-consistent with existing catalog
    and component patterns.

## Attempt 57 review-feedback evidence

Latest review feedback addressed:

- **Bounded timeline window keeps recent events visible**
  - `list_deployment_events` now selects the newest 500 deployment timeline events by
    append-only id (descending inner window) and returns them oldest-first ascending, instead of
    pinning the limit to the oldest 500 entries and hiding all recent activity after 500 events.
  - Added real-PostgreSQL HTTP regression
    `deployment_timeline_returns_most_recent_events_when_more_than_500_exist_over_http`:
    seeds a deployment plus 505 additional append-only events (507 total), calls
    `GET /api/v1/projects/{project}/environments/{id}/events`, and asserts the response is
    bounded to 500 items, remains ascending by id, includes the newest event id and excludes the
    oldest event beyond the window.
  - Existing desktop timeline regression continues to assert oldest-first rendering of the
    returned window; runbook/PLAN/TESTING updated with the bounded-window semantics.
- **Automatic alpha reconciliation and transient status-observation handling retained**
  - Re-verified the existing background reconciliation loop, real-PostgreSQL isolated-provider
    unattended queue progression regressions
    (`automatic_alpha_reconciliation_progresses_deferred_queue_unattended_over_http`,
    `reconcile_loop_retries_transient_gitea_outages_and_advances_deferred_alpha_unattended_over_http`)
    and transient outage leave-active/dedupe/recovery regressions
    (`transient_polling_outages_keep_alpha_active_and_retry_until_confirmed_over_http`).
- **Checks re-run in this worktree**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed (workspace-wide).
  - `cargo test -p atrium-server --lib environments -- --test-threads=4` — 36 passed.
  - `cargo test -p atrium-server --test at_s16_environments_http
    deployment_timeline_returns_most_recent_events_when_more_than_500_exist_over_http` — test
    target compiled and passed locally (skipped database body because this worktree has no
    PostgreSQL/`TEST_DATABASE_URL`; real-PostgreSQL suites remain for an environment with PG).
  - `cargo test --workspace --lib -- --test-threads=4` — passed.
  - Desktop Vitest/typecheck could not run here because `apps/desktop/node_modules` and a Node
    runtime are absent; no desktop source changed in this attempt and existing desktop tests were
    left type-consistent.

## Attempt 58 review-feedback evidence

Latest review feedback addressed:

- **Automatic alpha reconciliation and transient observation classification hardened**
  - Operational Gitea Actions and generic webhook adapters now validate every injected/transport
    HTTP response status (`ensure_provider_http_success`) before parsing trigger/poll/cancel/
    candidate-compose bodies. Non-2xx poll responses (`408`/`429`/`5xx` transient, `4xx` terminal)
    surface as `ProviderError::Rejected("http_status_<code>")`, so the reconciliation refresh path
    classifies them through the shared transient observation rules instead of treating an error
    body as a pending/failed terminal provider outcome.
  - Added provider unit regression
    `non_success_http_status_poll_responses_are_transient_observation_failures` covering Gitea
    `503`/`429` (transient) and `404` (terminal) plus generic webhook `502` (transient) and `400`
    (terminal).
  - Real-PostgreSQL isolated Gitea-fixture outage regression
    `transient_polling_outages_keep_alpha_active_and_retry_until_confirmed_over_http` now also
    injects a non-2xx (HTTP 503) status response object during a sweep, asserting it is counted as
    a transient failure without updating/failing the active deployment, preserves the pending FIFO
    alpha commit, and dedupes against the existing `http_status_503` observation before provider
    recovery confirms A and drains B unattended.
  - Reconciliation only increments `alpha_environments_drained` for environments that actually
    dispatched a pending commit.
- **Timeline and candidate error states with cs/en regression coverage**
  - Desktop `EnvironmentsPanel` now renders a localized `role="alert"` error state with a working
    **Retry** action when deployment timeline events fail to load (never showing the empty
    timeline message), and the beta candidate section renders a localized `role="alert"` error
    state with **Retry** when frozen candidates fail to load (never showing the "no candidates"
    empty state); done-task loading errors also get a localized retry action.
  - Added desktop regression `renders localized timeline and candidate query error states with
    retry in EN and CS` covering English/Czech messages, retry invocations, and absence of empty
    states under query errors.
- **Docs**: updated `docs/PLAN.md`, `docs/TESTING.md`, `docs/runbooks/environments.md` and this
  task file.
- **Checks run in this worktree**
  - `cargo fmt --all -- --check` — passed.
  - `cargo test -p atrium-server --lib environments -- --test-threads=4` — 37 passed (including
    the new non-2xx poll status classification regression).
  - Real-PostgreSQL HTTP/migration suites and desktop Vitest/typecheck could not be executed in
    this worktree because no PostgreSQL service/`TEST_DATABASE_URL`, Node runtime or
    `apps/desktop/node_modules` is available; the affected test targets were compiled locally
    and the supervisor/CI verify suites remain authoritative.

## Attempt 59 review-feedback evidence

Latest review feedback addressed:

- **Desktop retry regression and Czech query-error coverage fixed**
  - The EN/CS timeline/candidate query error test overrode the fake API methods without
    recording calls, so the Retry assertion could never observe a refetch; the overrides now
    record `listEnvironmentEvents`/`listEnvironmentCandidates` calls before throwing, and both
    Czech failure-state fixtures carry `preferences: { locale: "cs" }` so the server preference
    sync does not reset the test to English.
  - `tests/at-s16-environments.test.tsx` now passes all 29 focused AT-S16 tests, including the
    EN/CS retry test and the oldest-first transient-outage timeline test.
- **Automatic alpha reconciliation and transient status observation retained**
  - Existing background reconciliation loop and transient observation regressions remain in
    place and were executed against a real PostgreSQL 17.12 cluster with isolated
    fake/Gitea-fixture providers (no live deployments/network/secrets): unattended deferred
    alpha queue progression, temporary polling outage leave-active/dedupe/recovery, and the
    spawned-loop outage-recovery regression all passed.
- **Checks run in this worktree (non-skipped)**
  - `cargo fmt --all -- --check` — passed.
  - `cargo test -p atrium-server --test at_s16_environments_http --test
    at_s16_environments_migration -- --test-threads=4` with `DATABASE_URL`/`TEST_DATABASE_URL`
    on local PostgreSQL 17.12 — **67 HTTP + 2 migration tests passed**, 0 ignored/failed/skipped.
  - `(cd apps/desktop && npx tsc -p tsconfig.json --noEmit)` — passed.
  - `(cd apps/desktop && npx vitest run tests/at-s16-environments.test.tsx)` — **29 passed**.
  - `(cd apps/desktop && npx vitest run)` — **50 files / 434 tests passed**.
  - `(cd apps/desktop && npm run lint:colors)` — AT-S16 files clean; only pre-existing raw-color
    fixtures in unrelated `tests/p6_03_hub_theme.test.tsx` remain.
  - Full workspace verify (`cargo test --workspace --all-targets`) left to the supervisor per
    project instructions.

## Attempt 60 review-feedback evidence

Latest review feedback addressed:

- **Workspace-wide Clippy verification on current Rust sources**
  - `cargo clippy --workspace --all-targets -- -D warnings` — **passed** with zero diagnostics
    across `atrium-core`, `atrium-contracts`, `atrium-renderer`, `atrium-worker`,
    `atrium-server` and `atrium-cli` (including all test targets).
- **Automatic alpha reconciliation and transient status-observation distinction retained**
  - Background reconciliation (`spawn_reconciliation_loop` in `main.rs`, default 15 s interval,
    `ATRIUM_ENVIRONMENT_RECONCILE_INTERVAL_MS`) polls active provider deployments, leaves
    deployments active on transient observation failures (`ProviderError::Unavailable`, HTTP
    `408`/`429`/`5xx`), dedupes visible `status_observation_failed` timeline/audit entries, and
    drains deferred automatic alpha commits FIFO unattended; confirmed terminal provider
    outcomes alone transition to `failed`/`cancelled`/`succeeded`.
  - Real-PostgreSQL isolated-provider regressions remain in
    `crates/atrium-server/tests/at_s16_environments_http.rs`:
    `automatic_alpha_reconciliation_progresses_deferred_queue_unattended_over_http`,
    `transient_polling_outages_keep_alpha_active_and_retry_until_confirmed_over_http`, and
    `reconcile_loop_retries_transient_gitea_outages_and_advances_deferred_alpha_unattended_over_http`.
- **Checks re-run in this worktree**
  - `cargo fmt --all -- --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed (zero warnings).
  - `cargo test -p atrium-core environments -- --test-threads=4` — 19 passed.
  - `cargo test -p atrium-server --lib environments -- --test-threads=4` — 37 passed.
  - `cargo test -p atrium-contracts -- --test-threads=4` — all contracts unit/integration tests
    passed (including SSH URL validation regressions).
  - Real-PostgreSQL suites were not re-executed locally because this worktree has no PostgreSQL
    service or `TEST_DATABASE_URL` configured; the test targets compile cleanly under workspace
    Clippy `--all-targets` and the supervisor/CI verify suite remains authoritative.
