# Atrium P3-09 — Checkout sync, stale builds and signed worker updates

Owner/operator runbook companion to `deploy/wsl/RUNBOOK.md`, `SECURITY.md` and `docs/CONTRACTS.md`
§6 / `docs/SECURITY.md` §4.9. Nothing in this document is applied automatically; every host
change (keys, git remotes/credentials, systemd units, restart) is an explicit owner action. No
signing keys, deploy keys, tokens or provider credentials are committed.

## 1. Trust model and configuration keys

### Server expected platform build (`updates` service)

| Env var | Meaning |
|---|---|
| `ATRIUM_EXPECTED_COMMIT` | Expected worker/platform commit. Diagnostics accept 7–64 hex digits. Scheduling requires the entire 40- or 64-digit commit matching the manifest. |
| `ATRIUM_EXPECTED_VERSION` | Optional expected worker/platform semver (e.g. `0.2.0`). When unset, version mismatch is not gated; commit still governs stale build. |
| `ATRIUM_EXPECTED_RENDERERS` | Optional JSON array of expected `RendererRegistration` (`[{"name":"static-html","adapter_version":"0.2.0","protocol_versions":[1]}, ...]`). When set, a missing adapter, version mismatch or protocol mismatch marks the worker stale-renderer and blocks `design.render`. |

`ServerConfig` validates all three values once at startup. A bad setting stops startup
and identifies the key without printing its value. Unknown values stay `unknown` and
block the affected work when an expectation is configured. After changing this policy,
wait for registration, a heartbeat or an authorized refresh before testing a preview.
Match the full SemVer string, including build metadata. List each adapter once
with 1–8 distinct positive protocol numbers. A malformed historical adapter list
cannot establish compatibility. Have the worker send a corrected registration
or a heartbeat with its full capabilities. Migration 0100 preserves older
assessments. They cannot authorize a manual render until the server has
checked the worker against the current policy, including an empty policy.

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
- The production bridge uses `UnavailableArtifactFetcher`. A real release needs a
  reviewed artifact transport and verifier. `ImmediateDrainGate` relies on the
  idle runtime and the server's command and Git lease checks. Keep the bridge
  inside that runtime. The fixture adapters exercise the complete handoff locally.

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
   `checkout_sync_jobs` row keyed by project/run/merge commit. Check the original
   request, worker claims, results and audit history before retrying a held job.
   Migration 0100 checks this history. A `sync_target_changed` hold requires
   investigation; never edit a receipt to force a retry.
4. For direct sync, a worker claims a job with its bound agent token (`worker:execute`
   scope) through `POST /api/v1/worker/checkout-sync/claim`, pushes only the exact reviewed commit:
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

Protected branches require the owner's separate [integration configuration](../../docs/tasks/AT-S16.1.md).
The worker publishes a dedicated branch and the server checks the PR and the
resulting remote merge. The [push observer](../../docs/tasks/AT-S16.2.md) uses
the existing CI run. A deployment drain stops new checkout claims, PR checks,
automatic alpha dispatch and provider observations. Wait for active command,
Git and observation leases to finish, and require a completed, unexpired drain
with zero remaining work before maintenance.

## 3. Signed update schedule, drain and restart handoff

1. A global owner or admin uses a session with CSRF or a writable global `ops:admin` PAT to schedule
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
   Use one `Idempotency-Key` for one ordered request. Artifact URLs must use
   HTTPS without credentials. The full commit, configured version, adapter
   versions and required protocols must match on every request, including replay.
   The server rechecks the original credential, role and `issued_at <= now < expires_at`
   before commit. One active update job per worker is allowed. A changed signature
   or signing key cannot reuse an earlier success.
2. The bound worker claims via `POST /api/v1/worker/update-jobs/claim` (`worker:update` scope)
   and reports typed states through `POST /api/v1/worker/update-jobs/{job_id}/state`:
   `requested -> verified -> draining -> installed -> restarted` (or `failed`). Every transition
   writes audit/realtime events in the same transaction. Echo the dispatch `attempt`.
   Only the first delivery accepts an omitted attempt. Replaying a state requires
   matching evidence, including the redacted failure reason. A stale attempt or
   contradictory report returns `409 conflict`.
3. Worker verification (`atrium-worker` `update::UpdateExecutor`) checks trusted key/signature,
   expiry, payload/expected version+commit+URL+hash consistency, downloads through the injected
   fetcher, verifies the worker + all first-party renderer + dependency bundle hashes/sizes, and
   rejects unsigned/wrong-key/wrong-hash/wrong-commit/expired/mismatched bundles before any swap.
4. Drain: scheduling stops new assignments. The server withholds dispatch while
   any command or Git lease is live. Waiting uses no delivery attempt. The worker
   waits for local work to finish, then requires matching `verified` and `draining`
   acknowledgements. The local drain must finish within `drain_timeout_ms`.
5. Before activation the worker checks the signed expiry, actual component bytes,
   size, hashes, metadata, links and prior `current` pointer under the update root.
   On redelivery of `installed`, a changed pointer, local rollback or damaged file
   stops the handoff. Inspect the active release before authorizing a replacement.
6. Restart: `installed` records `drained: true` and `restart_scheduled: false`.
   After acknowledgement the worker rechecks the active files and pointer, then
   requests the handoff and reports `restarted` with `restart_scheduled: true`.
   Both reports require an explicit flag, including retries. Before scheduling,
   check that the running worker supports the two acknowledgements. If an older
   worker reports a premature restart, inspect the service and active release
   before retrying. With `exit` mode the worker returns code 75 only after the
   server acknowledges `restarted`. A failed handoff retains the installation evidence.
   Confirm the service launcher actually uses the selected release and check the
   next registration's running version, commit and adapters separately.
7. If a final reply is lost, the running worker repeats the same terminal POST
   before taking any other work, even after a `run` heartbeat. It keeps this
   request in memory. After process loss or a rejected receipt, inspect the job,
   active files and service status before restarting. Never run two instances over
   the same worker data directory.

## 4. Stale-build / stale-renderer reporting (Ops / P3-08)

- `updates::StaleBuildService` compares heartbeats/reports (version, build_commit, renderer
  adapter versions/protocols) with the expected platform config, persists
  `worker_build_status`, emits `worker.stale_build` event/audit once per transition and exposes
  `snapshot()` / `persisted_status()` for P3-08 Ops metrics and read APIs:
  `GET /api/v1/ops/updates/stale-builds` (`ops:read` or `ops:admin`) and
  `POST /api/v1/ops/updates/stale-builds/refresh` (`ops:admin`).
- Registration and heartbeat persist the evaluation with the worker row. A
  heartbeat without a capability refresh keeps the last reported adapters. An
  empty commit clears the earlier commit. The refresh operation commits all
  workers together under the same current global Ops grant.
- A stale binary blocks both Design command kinds. An adapter-only mismatch
  hides manual renderers and blocks `design.render` at claim. The independent
  static `design.generate` path remains eligible. Inspect the worker detail and
  stale-build reasons before re-enabling a preview.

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
- Real artifact transport, service restart and registration of the selected
  build require a separate owner-approved smoke test. Keep this gate closed
  until the release pipeline provides verifiable artifacts.
