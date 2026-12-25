# Atrium P3-09 — Checkout sync, stale builds and signed worker updates

Owner/operator runbook companion to `deploy/wsl/RUNBOOK.md`, `SECURITY.md` and `docs/CONTRACTS.md`
§6 / `docs/SECURITY.md` §4.9. Nothing in this document is applied automatically; every host
change (keys, git remotes/credentials, systemd units, restart) is an explicit owner action. No
signing keys, deploy keys, tokens or provider credentials are committed.

## 1. Trust model and configuration keys

### Server expected platform build (`updates` service)

| Env var | Meaning |
|---|---|
| `ATRIUM_EXPECTED_COMMIT` | Expected worker/platform commit (7..=64 hex; a full 40/64 commit is required to schedule updates). Existing config key, validated by the updates service. |
| `ATRIUM_EXPECTED_VERSION` | Optional expected worker/platform semver (e.g. `0.2.0`). When unset, version mismatch is not gated; commit still governs stale build. |
| `ATRIUM_EXPECTED_RENDERERS` | Optional JSON array of expected `RendererRegistration` (`[{"name":"static-html","adapter_version":"0.2.0","protocol_versions":[1]}, ...]`). When set, a missing adapter, version mismatch or protocol mismatch marks the worker stale-renderer and blocks `design.render`. |

Validation is exposed as `updates::validate_expected_platform` /
`platform_expectation_from_lookup` for startup wiring. Do not invent expected commit/version
values when unset: unknown reported values are reported honestly as `unknown` and, when an
expectation is configured, fail closed as stale.

### Worker update configuration

| Env var | Meaning |
|---|---|
| `ATRIUM_WORKER_UPDATE_ROOT` | Absolute confined update root (default `<ATRIUM_WORKER_DATA_DIR>/updates`). Holds `staging/`, `releases/` and the atomically swapped `current` pointer. No writes outside this root. |
| `ATRIUM_WORKER_UPDATE_TRUSTED_KEYS` | Optional trusted update public keys: comma/newline-separated `key_id=public_key` (public material only, never a private key). |
| `ATRIUM_WORKER_UPDATE_TRUSTED_KEYS_FILE` | Optional owner-managed public-key file (`key_id=key` per line, absolute path). |
| `ATRIUM_WORKER_UPDATE_RESTART_MODE` | `exit` (default; exit-for-restart handoff, exit code 75, for systemd `Restart=always`). |
| `ATRIUM_WORKER_UPDATE_MAX_ARTIFACT_BYTES` | Per-artifact fetch cap (default 256 MiB, hard max 1 GiB). |
| `ATRIUM_WORKER_GIT_ALLOW_LOCAL_REMOTE` | `0` default (production). Never enable on shared/production workers; local/file remotes are for isolated tests/local repos only. |
| `ATRIUM_WORKER_GIT_CREDENTIAL_HELPER` | Optional absolute path to an owner-managed git credential helper executable. The secret itself is never in URLs, process argv, logs, artifacts, prompts or server payloads. |

### Signing / verifier status (blocker until release pipeline lands)

- Update manifests must be signed over canonical manifest bytes and include the worker artifact
  plus every first-party renderer adapter (`static-html`, `playwright-web`, `blazor-static`) and
  dependency bundle hashes in sync, expected version/commit, issue/expiry timestamps and drain
  timeout.
- Verification fails closed when no trusted key is configured or no real verifier is wired.
  The worker/config loader currently installs `FailClosedUpdateVerifier` in production; a
  deterministic fixture verifier (`FixtureUpdateVerifier` + fixture keys) exists only for tests
  and fixtures and must never be configured in production.
- **Release signing integration is an explicit blocker/follow-up:** a real asymmetric verifier
  (e.g. Ed25519/RSA supplied by the release pipeline) must be injected through the
  `UpdateSignatureVerifier` trait / `UpdateVerifierConfig` together with owner-provisioned public
  keys. Do not commit private keys or weaken verification.
- The default artifact fetcher (`UnavailableArtifactFetcher`) and drain gate
  (`UnwiredDrainGate`) also fail closed until the release bundle transport and runtime drain
  observer are wired.
- Worker wiring landed: the worker runtime polls `POST /api/v1/worker/update-jobs/claim` when idle,
  executes claimed dispatches through the existing update executor, reports typed states to
  `POST /api/v1/worker/update-jobs/{job_id}/state`, stores the signed dispatch for the
  `UpdateAwareExecutor` `worker.update` command route, and exits with code 75 on a successful
  restart handoff. Because the production verifier/fetcher remain fail-closed, real signed
  updates currently report `failed` (`verifier_unavailable` / `artifact_fetch_unavailable`) until
  the release pipeline injects a real verifier and fetcher via `WorkerUpdateBridge::with_verifier`
  / `new`.

## 2. Checkout sync to `origin/dev`

1. Owner provisions the worker project repository under `ATRIUM_WORKER_REPO_ROOT/<project_id>`
   (native Linux filesystem, never `/mnt/*`) with local default branch `dev` and an `origin`
   remote configured by the owner. `origin` must be `https://` or `ssh://` without embedded
   credentials (userinfo/passwords/tokens are rejected). Prefer an SSH deploy key configured in
   the worker service account's isolated environment or an owner-managed credential helper; never
   write host/global git config from workers or scripts.
2. Do not configure a remote if sync is not desired: the server records a durable
   `skipped` job with `no_remote_configured` (not-applicable) and the worker reports skipped when
   no `origin` exists.
3. Server-authorised P2-06 `merge_run` success records one durable idempotent
   `checkout_sync_jobs` row keyed by project/run/merge commit. Install the completion hook
   wrapper `updates::UpdatesCompletionHook` (wraps `BudgetSpendCompletionHook`) or copy
   `record_checkout_sync_after_merge_completion(tx, context)` into the P2-06 completion path
   during orchestrator wiring.
4. A worker claims a job with its bound agent token (`worker:execute` scope) through
   `POST /api/v1/worker/checkout-sync/claim`, pushes only the exact reviewed commit:
   `git push --porcelain --no-verify origin <commit>:refs/heads/dev` (never force,
   never `+`, never force-with-lease, never history rewrite), and reports the observed
   `refs/heads/dev` head and evidence through `POST /api/v1/worker/checkout-sync/{job_id}/result`.
5. Policy guarantees:
   - `main`/`master` (any case/ref prefix) are rejected; target must equal the configured project
     default branch (`dev`).
   - Already up-to-date / remote already contains the reviewed commit is an idempotent success
     with no push and remote unchanged.
   - Diverged/non-fast-forward/conflict/unsafe remote or credentials become `needs_attention`
     with the remote unchanged; no task attempts are consumed.
   - Transient infrastructure failures (remote unreachable/fetch/push failure, timeout, lease
     expiry/lock) retry on a bounded budget (default max 3 attempts, 30 s backoff) without
     touching `tasks.attempts_used`/`infra_attempts`.
   - Git runs through the P2-04 bounded runner with isolated config (`GIT_CONFIG_NOSYSTEM=1`,
     isolated `GIT_CONFIG_GLOBAL`, no host HOME/SSH agent/Docker socket), P2-03 lock files and
     path containment; dirty worktrees are never touched.

## 3. Signed update schedule, drain and restart handoff

1. Owner/admin or an `ops:admin` PAT (never an agent token; cookie mutations require CSRF) schedules
   an update with `POST /api/v1/ops/updates`:
   ```json
   {
     "worker_ids": ["<worker_id>"],
     "signed_manifest": {
       "signing_key_id": "<key id>",
       "signature": "<signature over canonical manifest bytes>",
       "manifest": {
         "manifest_version": 1,
         "update_id": "<id>",
         "target_version": "0.2.0",
         "expected_commit": "<40/64 hex>",
         "issued_at": "2026-12-16T00:00:00.000Z",
         "expires_at": "2026-12-16T01:00:00.000Z",
         "worker": {"version": "0.2.0", "commit": "<commit>", "artifact_url": "https://...", "sha256": "sha256:...", "size_bytes": 1234},
         "renderers": [
           {"name": "static-html", "adapter_version": "0.2.0", "protocol_versions": [1], "artifact_url": "https://...", "sha256": "sha256:...", "size_bytes": 1234},
           {"name": "playwright-web", "adapter_version": "0.2.0", "protocol_versions": [1], "artifact_url": "https://...", "sha256": "sha256:...", "size_bytes": 1234},
           {"name": "blazor-static", "adapter_version": "0.2.0", "protocol_versions": [1], "artifact_url": "https://...", "sha256": "sha256:...", "size_bytes": 1234}
         ],
         "dependencies": [
           {"name": "runtime-deps", "version": "2026.12", "artifact_url": "https://...", "sha256": "sha256:...", "size_bytes": 1234}
         ],
         "restart_policy": "drain_then_restart",
         "drain_timeout_ms": 60000
       }
     }
   }
   ```
   `Idempotency-Key` is supported; article URLs must be `https://` without embedded credentials.
   The manifest must match the server's configured expected commit (and expected version when
   configured) and must not be expired. One active update job per worker is enforced.
2. The bound worker claims via `POST /api/v1/worker/update-jobs/claim` (`worker:update` scope)
   and reports typed states through `POST /api/v1/worker/update-jobs/{job_id}/state`:
   `requested -> verified -> draining -> installed -> restarted` (or `failed`). Every transition
   writes audit/realtime events in the same transaction; duplicate state reports are idempotent.
3. Worker verification (`atrium-worker` `update::UpdateExecutor`) checks trusted key/signature,
   expiry, payload/expected version+commit+URL+hash consistency, downloads through the injected
   fetcher, verifies the worker + all first-party renderer + dependency bundle hashes/sizes, and
   rejects unsigned/wrong-key/wrong-hash/wrong-commit/expired/mismatched bundles before any swap.
4. Drain: the worker stops claiming when heartbeat `desired_state` is `update`/`drain`, waits
   boundedly (`drain_timeout_ms`) for active leases to finish (or cancels remaining leases per
   lease rules at the deadline via the server cancellation list), and fails safely on timeout.
   The runtime/worker_api heartbeat integration must call
   `UpdateJobService::heartbeat_state(worker_id, external, now)` to obtain desired_state,
   drain deadline and cancellation list (P3-01 deploy drain may supply the external state).
5. Staging/swap: components are staged under `<update_root>/staging/<job>` (confined, no
   symlinks), verified, moved to `<update_root>/releases/<version>-<commit>-<hash>` and made
   active by swapping `<update_root>/current`. Any failure before the swap leaves the old release
   and pointer intact; staging is cleaned. No host registry/PATH/Event Log/WSL config/systemd
   writes occur; the worker only writes under its update root and requests restart.
6. Restart: default `exit` mode returns exit-for-restart (code 75). With the existing P2-08
   systemd template (`Restart=always`, `RestartSec=5`) systemd starts the worker into the new
   release; the worker re-registers with its real compile-time version/build commit (unknown is
   reported honestly, never fabricated). Owners may instead run the documented manual restart.

## 4. Stale-build / stale-renderer reporting (Ops / P3-08)

- `updates::StaleBuildService` compares heartbeats/reports (version, build_commit, renderer
  adapter versions/protocols) with the expected platform config, persists
  `worker_build_status`, emits `worker.stale_build` event/audit once per transition and exposes
  `snapshot()` / `persisted_status()` for P3-08 Ops metrics and read APIs:
  `GET /api/v1/ops/updates/stale-builds` (`ops:read` or `ops:admin`) and
  `POST /api/v1/ops/updates/stale-builds/refresh` (`ops:admin`).
- Stale/adapter-mismatched workers are marked degraded/stale and must not execute
  `design.render`; the worker handler guard returns a typed infrastructure
  `renderer_stale_build` error and the server should gate `design.render` claims for stale
  workers during orchestrator wiring.
- Orchestrator wiring notes: worker_api register/heartbeat should call
  `StaleBuildService::evaluate_worker` after persisting the heartbeat; worker runtime heartbeat
  should use `UpdateJobService::heartbeat_state` plus the UI/P3-08 read service.

## 5. Owner approval and real smoke steps (blocked in this environment)

The following require explicit owner approval and a real native WSL/Linux environment; tests in
this repository cover fixture keys/temp bare origins/simulated restart handoff only:

1. Owner provisions real release signing key(s) (private key outside the repo/CI secrets),
   injects a real `UpdateSignatureVerifier`, and sets public keys via
   `ATRIUM_WORKER_UPDATE_TRUSTED_KEYS`/`_FILE` plus `ATRIUM_EXPECTED_COMMIT`/`_VERSION`/
   `ATRIUM_EXPECTED_RENDERERS` on the server.
2. Owner provisions the worker project repository under `/var/lib/atrium-worker/repos/<project>`
   with an SSH deploy key or credential helper and `origin` pointing at the project remote (no
   embedded credentials). Owner does not modify host global git config.
3. Owner installs the P2-08 `atrium-worker.service` template (`Restart=always`) and confirms the
   worker registers, reports `worker.stale_build` when deliberately behind expected commit and
   blocks `design.render`.
4. Owner performs a reviewed merge, observes a `checkout_sync_jobs` row, worker push to
   `origin/dev` (fast-forward only), persisted remote ref/head evidence and audit/events; verifies
   a diverged remote is left unchanged/needs_attention.
5. Owner schedules a signed update to the expected commit, observes typed state transitions,
   active lease drain, atomic release/current swap and systemd restart, then re-registration with
   the new build commit and stale status cleared. Failure cases must leave the old release intact.
6. Record actual results or explicit blockers in deployment evidence. Do not claim live smoke
   success without owner-approved execution; no signing keys/secrets are committed.

## 6. Known blockers / follow-ups

- Real asymmetric signature verifier + release signing keys/updater bundle hosting are not part
  of P3; production worker verification fails closed until wired.
- Update artifact fetcher HTTP(S) transport and runtime drain gate observer are injected via
  traits and fail closed by default; orchestrator/runtime wiring is required for live delivery.
- Contracts schema export/catalog registration for the additive `updates` DTOs/event types and
  the P2-02/P3-01 heartbeat/worker_api desired-state hook calls are orchestrator-serialised
  integration items; `updates::router()` is already merged in `build_router`.
