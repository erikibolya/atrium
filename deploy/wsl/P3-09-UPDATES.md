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
| `ATRIUM_WORKER_UPDATE_TRUSTED_KEYS_FILE` | Optional owner-managed public-key file (`key_id=key` per line, absolute path). Use a regular file up to 64 KiB, without hardlinks or symlinked path components. |
| `ATRIUM_WORKER_UPDATE_JOB_ID` | Exact UUIDv7 of the scheduled update for this worker. |
| `ATRIUM_WORKER_UPDATE_MANIFEST_SHA256` | Owner-approved `sha256:` plus 64 lowercase hex characters over `canonical_manifest_bytes` for the v1 manifest. |
| `ATRIUM_WORKER_UPDATE_RESTART_APPROVAL` | Separate owner consent to restart, containing the identical prefixed digest. |
| `ATRIUM_WORKER_UPDATE_RELEASE_BASE` | Canonical HTTPS directory with trailing slash, no credentials, escapes, query or fragment. All artifact URLs must be under this directory. |
| `ATRIUM_WORKER_UPDATE_RESTART_MODE` | `exit` (default; exit-for-restart handoff, exit code 75, for systemd `Restart=always`). |
| `ATRIUM_WORKER_UPDATE_MAX_ARTIFACT_BYTES` | Per-artifact fetch cap (default 256 MiB, hard max 1 GiB). |
| `ATRIUM_WORKER_GIT_ALLOW_LOCAL_REMOTE` | `0` default (production). Never enable on shared/production workers; local/file remotes are for isolated tests/local repos only. |
| `ATRIUM_WORKER_GIT_CREDENTIAL_HELPER` | Optional absolute path to an owner-managed git credential helper executable. The secret itself is never in URLs, process argv, logs, artifacts, prompts or server payloads. |

### Single-release Linux launcher (optional, owner-managed)

- Update manifests must be signed over canonical manifest bytes and include the worker artifact
  plus every first-party renderer adapter (`static-html`, `playwright-web`, `blazor-static`) and
  dependency bundle hashes in sync, expected version/commit, issue/expiry timestamps and drain
  timeout.
- Ordinary startup keeps delivery disabled. A key alone grants no permission. Any approval
  setting requires all four settings above, exactly one public-key source, and the explicit
  `--launch-managed` option. Keys are `key_id=ed25519:<standard padded base64 of 32 bytes>`;
  signatures are `ed25519:<standard padded base64 of 64 bytes>`. Sign canonical bytes offline.
  Keep the private key off the worker. Validate platform, architecture, provenance, channel
  and compatibility independently before pinning. Require a strictly higher numeric
  major/minor/patch core. HTTPS responses must be direct 200 identity bodies with exact
  Content-Length. No proxy, redirects, credentials, Content-Encoding, Content-Range or
  Transfer-Encoding. Include 1–64 unique dependencies. The 1 GiB aggregate cap includes
  the worker, all three adapters and all dependencies; the per-file cap also applies.
  The serialized selection (previous build and dispatch) must fit in 1 MiB.
- The only executable selected is the Linux worker. It must support `--version` with
  `atrium-worker VERSION (FULL_COMMIT)` and run without arguments. All renderer and dependency
  bytes are verified and retained as evidence. They are never executed, unpacked or added to
  PATH. The runtime builds its registry from the locally configured static HTML program;
  set `ATRIUM_RENDERER_STATIC_HTML_BIN` to the trusted absolute executable outside the release
  tree if required. Managed workers reject unlisted executable siblings. Optional adjacent
  `atrium-modulator` assets are unavailable. Provisioning compatible tools and validating
  actual registrations remain owner duties.
  Do not approve releases that need automatic adapter or dependency replacement.
- Use a trusted fixed launcher at `/opt/atrium/bin/atrium-worker` (root-owned, 0755), a
  dedicated unprivileged service account, trusted parent directories, `/proc/self/fd`, and a
  fresh private local executable filesystem directory owned by the service account (0700).
  Isolate it from task processes and other writers. The service account and its state are a
  trust boundary: local receipts cannot defend against an administrator or same-UID writer
  deleting or restoring the whole state. Use one process and one directory per upgrade.
  `ImmediateDrainGate` relies on the idle runtime and server command/Git lease checks.
  Use the full runtime: standalone `WorkerUpdateBridge::claim_and_execute` rejects
  managed delivery before claiming because it cannot confirm the final heartbeat.
- Pre-create the canonical update root inside the service's writable area. With a job
  configured, Linux includes its filesystem in the local free-space minimum and uses
  the worst pressure across volumes and any required host sample. Default clean/stop
  thresholds are 80/40 GiB, capped per local volume at 20%/10% unless either threshold
  is explicit. `Stop` or `Unavailable` blocks claims and pre-install retries. Allow
  idle cleanup to finish. Pending `installed` and terminal reports can still proceed
  under pressure. This check reserves no space; budget for staging and retained files.
- Stop the worker before scheduling. Record the job ID and obtain the digest independently.
  Set the approval variables in an owner-controlled service environment and preflight as
  the worker with `atrium-worker --launch-managed --check-config`. This checks configuration
  and persisted selection without starting downloaded code, contacting the publisher or
  proving that a job is available. Only after owner approval, use
  a systemd drop-in overriding the fixed startup command. Include the exit policy
  for older installations of the service template:

  ```ini
  [Service]
  ExecStart=
  ExecStart=/opt/atrium/bin/atrium-worker --launch-managed
  RestartPreventExitStatus=3
  ```

### Activation and recovery

The fixed worker on a clean root verifies the download and runs the approved binary's
`--version` with an empty environment and working directory `/`. This executes code
before activation. Require success and exactly `atrium-worker VERSION (FULL_COMMIT)`
followed by a single LF. The worker must be the only entry in its directory, a regular
single-link file with mode 0500 and the signed size and SHA-256. `pending` records the
fixed previous build and the signed dispatch.
`current` is an installation pointer only. `restart-<manifest hex>` consumes the job's
restart permission before the exit request. A matching `restarted` acknowledgement (ACK)
and a successful control heartbeat (§3) are both required. The launcher rechecks the
original expiry deadline, selection, job, attempt and files before atomically renaming
`pending` to `committed`. Exit 75 asks systemd to invoke the fixed
launcher again. Each managed startup rechecks the owner pin, signature, validity interval,
job, receipt, pointer, bundle and executable identity. It executes the verified descriptor
without arguments and removes delivery approvals from the child. `restarted` records scheduling;
confirm the new registration separately. Ordinary restarts reuse the committed selection.
The identity process and its stdout share a five-second deadline. Descendants holding
the output pipe open cannot extend it.

Exit **0** means success or graceful shutdown; **2** indicates invalid CLI usage.
The service template leaves exit **3** stopped. This applies to configuration errors,
permanent registration or heartbeat authentication failures, revocation, protocol
mismatch, rejected update receipts, failed or uncertain managed handoffs and exhausted
delivery. Exit **4** is a runtime
transport error. Automatic restart applies to exit 4 and the approved handoff (75).
`Restart=always` also retries bad arguments (2) subject to start limits. Check the
effective unit and drop-ins before starting; use `systemctl stop` for a planned stop.

**Recovery:** stop the service on a pending, damaged, expired, failed or uncertain handoff.
Preserve the entire directory and reconcile the server job and attempt, audit events,
`pending`/`committed`, `current`, delivery and restart receipts, and observed registration.
The server may already show `restarted` while local activation remains pending. Keep
work paused until the actual running build and adapters are confirmed.

If an **active** job cannot receive its final report, close the server hold before
rolling back:

1. Verify the service is stopped and cannot restart. Inspect the installation and
   preserve its receipts. In Ops → Workers, inspect the affected worker and follow
   its active job link, even if the latest 50 updates no longer include it.
2. Check `GET /api/v1/ops/workers/{worker_id}`. Require the matching
   `active_update_job_id` and `update_recovery_available: true`. An offline health
   label alone can reflect a missed heartbeat. The server requires recorded offline
   status, no revocation, no recent registration or heartbeat and no live command
   or checkout lease. If the check fails, investigate before proceeding.
3. Compare `GET /api/v1/ops/updates/{job_id}` with the stopped host: worker ID,
   status, attempt, **worker binary** SHA-256 and any installation evidence.
   A global owner or administrator with the scheduling grant can confirm the
   stop in Ops within 60 seconds of inspection. Ops submits one
   [`POST /api/v1/ops/updates/{job_id}/abandon`](../../docs/CONTRACTS.md#64-signed-worker-updates-and-build-compatibility).
   On conflict, expiry or an uncertain response, read both records again.
   Never repeat a write automatically.
4. Verify `failed` / `operator_abandoned`, the audit entry and the preserved
   installation evidence. A terminal job, including `restarted`, cannot be
   abandoned. Resolve local `pending` state separately: closing the server
   hold leaves the service and files untouched.

Never rename pending by hand, clear receipts, or retry a consumed approval. Remove the drop-in
and all four approval variables to run the unchanged fixed binary after ordinary `--check-config`.
This rollback needs no activation. Before manifest expiry or another upgrade, have the owner
promote a verified healthy build to the fixed location, retain a rollback copy, retire the
approval and use fresh state for a new job. Expired selections refuse managed startup.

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
   an update for 1–100 distinct, non-revoked workers with `POST /api/v1/ops/updates`.
   Neither `ops:read` nor an agent token can schedule. Scheduling, publisher signature
   and the local owner's release and restart approvals are separate requirements.
   Example shape (replace the sample validity window before signing):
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
2. The bound worker claims via `POST /api/v1/worker/update-jobs/claim` (`worker:update` scope).
   Deploy server support for `expected_job_id` first. The managed launcher includes
   the approved job ID on every claim. A different eligible job returns 409 without
   changing its attempt. Even if a peer returns a different job, the launcher stops
   for reconciliation without downloading or reporting it. Never retry a rejected
   managed claim without the pin. The worker reports typed states through
   `POST /api/v1/worker/update-jobs/{job_id}/state`:
   `requested -> verified -> draining -> installed -> restarted` (or `failed`). Every transition
   writes audit/realtime events in the same transaction. Echo the dispatch `attempt`.
   Only the first delivery accepts an omitted attempt. Replaying a state requires
   matching evidence, including the redacted failure reason. A stale attempt or
   contradictory report returns `409 conflict`.
3. Worker verification (`atrium-worker` `update::UpdateExecutor`) checks trusted key/signature,
   expiry, payload/expected version+commit+URL+hash consistency and owner approval before
   drain. After drain it downloads over pinned-base HTTPS, verifies the worker + all
   first-party renderer + dependency bundle hashes/sizes, and
   rejects unsigned/wrong-key/wrong-hash/wrong-commit/expired/mismatched bundles before any swap.
4. Drain: scheduling stops new assignments. The server withholds dispatch while
   any command or Git lease is live. Waiting uses no delivery attempt. The worker
   waits for local work to finish, then requires matching `verified` and `draining`
   acknowledgements. `drain_timeout_ms` (1–3,600,000) bounds the local drain.
   The server records a drain deadline and checks leases again at `installed` and
   `restarted`; do not treat the deadline as automatic cancellation.
5. Before activation the worker checks the signed expiry, actual component bytes,
   size, hashes, metadata, links and prior `current` pointer under the update root.
   A pending managed installation requires manual reconciliation after interruption.
6. Restart: `installed` records `drained: true` and `restart_scheduled: false`.
   After acknowledgement the worker rechecks the active files and pointer, then
   requests the handoff and reports `restarted` with `restart_scheduled: true`.
   Both reports require an explicit flag, including retries. Before scheduling,
   check that the running worker supports the two acknowledgements. If an older
   worker reports a premature restart, inspect the service and active release
   before retrying. A failed handoff retains the installation evidence.
   Confirm the service launcher actually uses the selected release and check the
   next registration's running version, commit and adapters separately.
7. An idle claim returning 204 means no dispatch this poll, including lock contention.
   It resets the malformed-response counter when no dispatch has been accepted.
   After an uncertain `verified` or `draining` transition, reclaim only the same worker,
   job, signed manifest and payload with a strictly higher attempt. Keep the original
   expiry deadline. Changed identity or a non-increasing positive attempt requires
   reconciliation. A 204 during retry spends the delivery budget and keeps work paused;
   it neither resets the budget nor increments the server attempt.
8. With a pinned release, a lost `installed` reply repeats the same POST and
   `attempt`, without another download, install or claim. A lost terminal reply
   also reuses its report. The process holds these reports in memory. While waiting,
   it keeps heartbeating and takes no new work even after a `run` heartbeat.
   Shutdown or revocation interrupts HTTPS and prevents later activation steps.
   After eight consecutive retryable delivery failures (including malformed
   claim, transition or terminal replies), `update_delivery_exhausted` stops the process.
   Permanent rejection stops immediately. Only an ordinary idle worker may disable
   optional update polling on authorization denial. Idle transport outages
   before a job do not count. After process loss or a rejected receipt, inspect
   the job, active files and service status before restarting. Never run two
   instances over the same worker data directory.
9. After the `restarted` ACK, await the heartbeat still in flight at that ACK or
   issue a fresh one. Registration and earlier heartbeats cannot substitute. Revocation,
   auth or protocol failure, shutdown or an unavailable final heartbeat prevents
   activation; never retry a denial as a new authorization. Ops worker revocation
   transactionally closes active jobs as `failed` (`worker_revoked`) with event and
   audit, preserves installed evidence and terminal history, and fences late reports.
   Revocation cannot undo a committed local selection. Stop the service and reconcile.
10. Each component has one 120-second deadline including retries, delays and body
   (10-second connect, 30-second wait for headers per try). Only a timeout before headers
   or HTTP 502, 503 or 504 allows another GET (three attempts total with delays of
   250 and 500 ms). Invalid headers, redirects, short bodies and hash mismatches
   fail immediately. A partial response is never resumed.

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

The following require explicit owner approval and a real native WSL/Linux environment.
See [local evidence](SMOKE_EVIDENCE.md) for the Linux handoff with loopback HTTPS.

1. Owner provisions real release signing key(s) (private key outside the repo/CI secrets),
   sets worker public keys via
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
5. Owner follows the stopped-worker scheduling and launcher procedure above, observes typed state transitions,
   active lease drain, atomic release/current swap and systemd restart, then re-registration with
   the new build commit and stale status cleared. Failure cases must leave the old release intact.
6. Record actual results or explicit blockers in deployment evidence. Do not claim live smoke
   success without owner-approved execution; no signing keys/secrets are committed.

## 6. Known blockers / follow-ups

- Release signing keys, publisher infrastructure, bundle hosting and owner approval remain external.
- Live publisher HTTPS, systemd restart and registration of the deployed
  build on WSL require a separate owner-approved smoke test. Keep this gate closed
  until the release pipeline provides verifiable artifacts.
