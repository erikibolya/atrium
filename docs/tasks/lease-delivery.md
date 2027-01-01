# Worker delivery during a deploy

Baseline `0068930` already distinguishes a bare proxy 404 from an API `not_found`,
renews from the server clock, and transactionally deduplicates results and event
sequences. The worker's eight-retry cutoff can still discard a batch while the
lease remains valid. The queue rejects every following sequence gap.

## Regression evidence

- `p2_02_worker_db::lease_delivery`: a real worker runtime registers and claims
  over loopback HTTP. A scripted command emits 31 events and a success result.
  Axum middleware injects proxy responses and withholds acknowledgements after
  PostgreSQL commits. Check ordered persisted sequences, the result summary,
  the replay header, one completion audit and `review` / `waiting_for_approval`
  through the production completion hook. The proxy also returns 503 for
  heartbeats during result delivery: a successful heartbeat after commit can
  otherwise tell the worker to stop before the replay.
- `p2_02_worker_runtime`: cancel an emit while the bounded channel is full,
  replay a partially acknowledged batch, renew a long envelope at the advertised
  TTL, and distinguish transport/proxy failures from typed API failures.
- `p2_01_queue_db`: renew repeatedly with a long requested duration, simulate
  an old persisted 90-minute lease, then reconcile the stale worker. Check run
  classification, refunded attempts, Ready state and the queued replacement.
  Existing concurrent expiry tests cover ordinary expiration and budget exhaustion.

## Operational limits

The worker keeps the request in memory and retries with a 200 ms to 30 s
backoff. Each batch or result has a five-minute retry budget so a single
misrouted endpoint cannot keep a command alive indefinitely. A lost lease,
revocation or cancellation can stop it earlier. Exhausting the event budget
ends renewal and prevents a later sequence or result from skipping that batch.
No disk spool survives a worker crash. The server recovers the task through the
existing infrastructure budget.

The server caps each extension at the configured lease TTL (default 120 s).
The periodic sweep recovers each command after its expiry or one TTL without
its own renewal, whichever comes first. The worker's separate offline threshold
(default 300 s) controls presence and eligibility for new assignments. The worker
becomes ineligible at `last_heartbeat_at + ATRIUM_WORKER_OFFLINE_AFTER_MS`.
Claims check this deadline again before commit, including after a wait to store a
prompt or fund a private Capture turn. A returning worker must send a heartbeat.
The supervisor uses the same sliding lease deadline for Design render and generation.
Their dedicated recovery handlers
reconcile study rounds and budget reservations without waiting for another claim.

## Delivery under contention

The server checks a worker's registration, the original bearer credential and
its current scopes and project grants again before committing a claim or result.
A team-restricted worker must still cover the task and the original builder and
reviewer assignments. Design and Capture need project-wide credentials.
Registration, heartbeat, event delivery, renewal and uploads check the grants
for their own operation. Rotating a secret invalidates a request still carrying
the previous secret, even when the token ID stays the same.

- **Claim:** a busy command, project or budget can defer one candidate while a
  shared worker looks for work elsewhere. The same transaction builds the
  assignment, records both prompts, validates the selected evidence, checks the
  original reservation and rechecks the loop, work schedule and deploy drain.
  Failure to store a required prompt rolls back the claim.
- **Recovery:** the sweep uses a fixed time and advances by effective deadline
  and command ID, including across a full page of busy jobs. Each candidate
  has its own savepoint. A lock conflict defers that candidate until another
  pass; a database constraint error is surfaced. A lost task lease refunds
  the attempt. A private Capture turn always requires a new user request.
  When evidence changes during a sweep, roll back that batch and recheck
  once against the current clock. A second change defers those leases until
  the next sweep. Other batches can still proceed.
- **Merge recovery:** a lost merge lease leaves the Git outcome uncertain.
  Preserve the original approval, run and retry. A missing historical input
  fingerprint blocks delivery, even with readable files. Inspect the Git
  history and the original evidence. A task in this state must leave room
  for other work. Only a verified claim of the same retry may report
  `merge.evidence_verified`. Terminal failures clear `merge_evidence_held_at`
  and record `merge.failed` at the terminal revision.
- **Unavailable merge:** an archived project, a task kind ineligible for
  merge or a changed existing-commit verification can stop a retry. After
  an issued lease, record `merge_reconciliation_required`, fail the run
  and keep the original approval and verify output. Preserve the merge
  diagnostic in the receipt and event. A legacy audit already in Review
  has one recovery transition to Blocked. Check the target branch before
  [authorizing a new run](AT-S17.md#unknown-merge-outcome). The same check
  applies after a final timeout or lease loss exhausts merge retries.
- **Studio drafts after upgrade:** cancel a queued implementation command for
  a supporting Design task and release its reservation. An issued lease cannot
  renew or publish. On expiry, refund the attempt, block the obsolete run and
  preserve the draft. Standalone historical Design tasks keep human review.
- **Publication:** if a lease expires while saving a result, the server undoes
  the provisional state, review and follow-up commands. An authenticated
  late delivery can settle observed usage against its original command once.
  Loss of project access or `worker:result` also prevents settlement. A
  terminal replay must match the receipt and cannot run completion hooks again.
- **Verification:** event and upload requests require a live lease. Artifact
  metadata, proof rounds, events, audit and idempotency records share the
  transaction. Staged bytes are checked before promotion and the lease is
  checked again after storage I/O.

### Temporary delivery conflicts

The server can return a retryable `409 conflict` when PostgreSQL reports
`55P03` and the transaction has rolled back. The response includes
`error.retryable: true`, a positive `error.details.retry_after_ms` and
`Retry-After`. A claim, revision conflict, rejected receipt or `lease_lost`
cannot use this signal. The worker accepts it for event batches, command
results, lease heartbeats, checkout results and multipart artifact delivery.
Keep the original lease, command, sequence and body. Stop on cancellation,
revocation or expiry.

The renderer can retry a busy upload up to three times. Before connecting,
it opens a regular file with one link, checks its size and verifies its SHA-256
against the manifest. Each attempt keeps that handle open and records one
digest per 64 KiB block. The worker checks each buffer again before writing
it to the socket. If a block changes, the worker closes the incomplete request
without sending that block. Reading, attempts and waits share one timeout.
A lost response leaves the upload outcome unknown; the renderer reports an
infrastructure error and leaves recovery to the server. `studio-live` holds
the fifth upload at a real database lock, checks the first four receipts,
then verifies six committed artifacts for the same preview.

### Maintenance and worker handoff

`live_worker_leases` includes command and Git leases. A Git job increases the
worker's active lease count without using a command slot. Deployment drain
also counts active push observations, with distinct project totals. New
checkout claims, automatic alpha dispatch, PR reconciliation and provider
polls wait. An in-flight operation still needs its original authorization
and deadline. A completed drain requires a current active window, zero work
and no timeout. Reopen the confirmation if Ops reports a revision conflict.

An active signed update withholds new assignments. The worker polls the
update endpoint independently of ordinary claims and serializes installation
with local checkout, chat and cleanup. After a lost final response it keeps
all work paused until the same terminal POST is acknowledged, including
under disk pressure. Loss of update authorization during handoff stops the
process. A denied optional poll before receiving an update disables update
polling. A process crash loses pending receipts; see the
[operator guide](../../deploy/wsl/P3-09-UPDATES.md#3-signed-update-schedule-drain-and-restart-handoff).

Run the PostgreSQL tests listed under [Queue admission and recovery](../TESTING.md#queue-admission-and-recovery)
to exercise these cases with real competing writers.

### Follow-up to `663f3a1`: one lost command on a live worker

The original sweep recovered zero commands when a worker continued to send
heartbeats and a delayed event refreshed `updated_at`. Migration
`0084_command_lease_renewal.sql` records the server clock in `lease_renewed_at`
on claims and renewals. A trigger covers older binaries writing the expiry
during rollout. Event-only updates leave the lease clock alone. For existing
active rows, an exact historical renewal time is unavailable; the migration
uses the latest claim/update once, so recent activity may grant up to one TTL
of grace without extending the stored expiry.

`live_worker_loses_only_the_unrenewed_command_despite_recent_events` uses
two claims on a single busy worker with 90-minute legacy deadlines. Both renew
at t=70 s; only the second renews at t=130 s. At t=189 s the worker sends a
heartbeat and delivers a delayed event for the first command. Recovery leaves
both intact at t=189 s. At t=190 s it recovers only the first, refunds its
attempt and queues a replacement. At t=191 s the old lease is rejected and
the second command renews successfully. `command_lease_upgrade_snapshots_legacy_activity_once_and_tracks_rolling_renewals`
checks migration reapplication and an old server's renewal statement.

## Reproduction

Use the isolated PostgreSQL setup in [TESTING.md](../TESTING.md) and check the
fixture version printed with `--nocapture`. Missing database configuration
causes the repository's database fixtures to skip.

```sh
cargo test -p atrium-worker --lib --test p2_02_worker_runtime --test p2_02_config
cargo test -p atrium-server --test p2_01_unit --test p2_01_queue_db --test p2_01_runtime_schema \
  --test p2_01_events_completion_db --test p2_02_worker_db -- --test-threads=1 --nocapture
```

## Local verification (Windows, PostgreSQL 17.12)

Before the fix, the regression probes reproduced a skipped sequence (258 instead
of 257), an incomplete acknowledgement accepted after one attempt, a permanent
HTTP 408, a one-hour renewal and missing result replay. The final proxy test
injects nine failures **before** each first commit, then lets the response time
out. Both the focused run and the subsequent server suite passed.

Initial verification at `663f3a1`: 188 targeted tests passed without skips:

- Worker: library 71, `p2_02_config` 8, `p2_02_worker_runtime` 14.
- Server: `p2_01_unit` 4, `p2_01_queue_db` 10, `p2_01_events_completion_db` 2,
  `p2_01_runtime_schema` 3, `p2_01_state_db` 2, `p2_02_worker_db` 10,
  `loop_safety_gates` 5, `p3_02_gate_db` 8.
- Core: `failure_and_attempts` 20, `review` 19. Contracts: `worker_protocol` 12.

Workspace Clippy passed with `--all-targets -- -D warnings`. The checkout uses
CRLF, so formatting passed with `newline_style=Auto` locally and with the
repository's default `cargo fmt --all -- --check` on the LF index snapshot.

Follow-up verification on isolated PostgreSQL 17.12 (`localhost:55435`):
64 passed, 1 failed, no skips. All of `p2_01_queue_db` (11),
`p2_01_runtime_schema` (4), `p2_01_events_completion_db` (2), `p2_02_worker_db`
(10), `p2_01_unit` (4), `p9_11_run_agent_assignment` (4), `p4_06_http` (6),
`loop_safety_gates` (5) and `p3_02_gate_db` (8) passed. Workspace Clippy and
formatting passed as above.

`p1_01_migrations` passed 10 of 11. The existing
`baseline_schema_tables_columns_constraints_and_indexes_exist` expectation
omits `project_memberships.task_approver_id`, which migration 0043 adds.
The integrated branch numbers the lease migration 0084 and includes the
membership column in the baseline expectation.

## P1: enforce ownership before recovery (42228a6)

Migration 0085 adds `command_lease_deadline(stored_expiry, renewed_at, ttl)`.
It uses the renewal snapshot from 0084 and binds a PostgreSQL interval at read
time. The queue passes its configured TTL. Design and the worker HTTP routes
use the same default as their claims and advertised TTL. No historical expiry
is rewritten. During a rolling upgrade the 0084 trigger still tracks older
writers; enforcement on requests requires the upgraded server binary.

Ownership requires `now < min(lease_expires_at, lease_renewed_at + ttl)`.
The locked deadline gates renewal, phase authorization, reservation extensions,
release, event delivery and completion. Heartbeat cancellation, artifact and
proof upload, capacity, Ops, manual recovery and the sweeps use the same rule.
A matching proof still permits idempotent late usage accounting. Recovery delay
uses the effective deadline; the stored deadline distinguishes a lost legacy
lease from ordinary expiry. Reservation scope and cancellation policy are unchanged.

On the original server (`3a62d99`) the t=190 event passed after the last renewal
at t=70 with stored expiry t=5410. The worker heartbeat omitted cancellation,
merge and reviewer renewals succeeded, both Design renewals returned 200,
artifact/proof uploads returned 201/200 and Ops counted three live leases instead
of two. The corrected tests reject renewal, event and result before the sweep,
check merge recovery with a heartbeat one second earlier, and verify unchanged
reservations and exactly-once late spend for run and generation. Upgrade coverage
uses 47 s and 173 s TTLs and an earlier stored expiry. A 173 s queue accepts an
event 1 ms before its deadline and refuses reviewer renewal exactly at expiry.

Windows, local PostgreSQL 17 on port 55435: 47 focused tests passed (46 + 1),
zero ignored. Reproduce with the local database fixture enabled:

```sh
cargo test -p atrium-server --no-fail-fast --test p2_01_queue_db --test p2_01_events_completion_db \
  --test p2_01_runtime_schema --test p2_02_worker_db --test p4_06_http --test p9_09_design_generation \
  --test p4_01_http --test p5_06_worker_proof --test at_s02_ai_budget --test p7_01_ops_http \
  --test p3_08_db --test p7_03_http --test p9_08_permanent_delete --test at_s04_ready_wait \
  -- lease live_worker_loses command_lease_upgrade heartbeat_updates_fields render_failure_retry \
  legacy_generation_deadline worker_proof_route_auth ops_workers_queue ops_read_api recover capacity
cargo test -p atrium-server --test p2_06_server_lifecycle worker_outage_lease
```

Two additional Git-backed merge retries stopped at `find_git_executable` on
Windows (the fixture searches for `git` without `.exe`). The PG takeover test
above exercises the legacy merge independently. `cargo clippy -p atrium-server
--all-targets -- -D warnings` remains red: three existing worker executor lints
and six `large_futures` errors in API/review/completion, reproduced with the
original server sources. The diagnostic `--no-deps` run also reports existing
worker E2E future sizes and `assigning_clones` in the old invalid-token helper.
No warnings remain on the added lines. `git diff --check` passed.

## Lease clock, cancellation and shutdown follow-up

The worker anchors server expiries once per command to a registration or
heartbeat sample. Synchronized clocks use the local receive time; skewed clocks
use the request start as the conservative origin. Claim processing before the
server issues the lease does not consume it, while response transport after issue
counts against the deadline. `renewal::skewed_clock_*` and
`renewal::claim_processing_before_issue_does_not_consume_a_synchronized_lease`
cover clocks ahead and behind the server and a synchronized delayed claim. A
late renewal acknowledgement cannot revive an expired command.

Periodic renewal and phase authorization share the same live deadline. When a
phase gate extends the lease, the in-flight periodic HTTP request continues;
an explicit revocation or lease-loss response is not discarded. Lost renewal
acknowledgements, a cancelled legacy retry overriding a stale verify failure,
and queued replacement cleanup are covered by `p2_02_worker_db::lease_delivery::expiry`
and the eight `command_cleanup_` runtime tests. Only a cancelled result carrying
actual usage is delivered after lease loss; revocation sends no result.

Graceful shutdown waits up to 45 seconds for delivered work and uses a 5 second
short or fatal drain. A 429 honours `Retry-After` for usage-bearing cancelled
results, while a long transient 503 can downgrade promptly. Both paths keep the
original 130 input, 30 output and 90 micros of usage exactly once; see
`shutdown_during_rate_limit_waits_for_retry_after_and_preserves_cancelled_usage_once_over_http`.

The final isolated workspace run on 2027-01-01 passed 3223 tests (22 ignored)
over 2030 PostgreSQL test databases, with Clippy and formatting clean.
