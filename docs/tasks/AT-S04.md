# AT-S04 — P1 Ready-queue idle-wait notification

Status: implemented and verified against a disposable PostgreSQL 17.12 test cluster (non-skipped)
plus focused core, contract, server and Hub UI checks.

## Scope

Add a deterministic supervisor check for long-waiting `ready` work, distinguish the six waiting
reasons, persist at most one incident per actionable project episode, resolve it automatically when
the work is picked up, and show the explanation and recommendation in the Hub.

The check is read-only with respect to work: it never enqueues commands, starts runs or mutates
Ready tasks. The supervisor check only writes incident bookkeeping, append-only events and audit
rows; the diagnostics `GET` read path is strictly read-only (no incident/event/audit writes).

## Implementation

- Pure domain rules: `crates/atrium-core/src/ready_wait.rs` (`ReadyWaitCause`, `ReadyWaitState`,
  `evaluate_ready_wait`). Classifies `worker_unavailable`, `capacity`, `dependencies`,
  `working_hours`, `review` and `budget`; only `worker_unavailable` and `capacity` are actionable.
  Backlog is excluded because only `ready` tasks are observed; explicit pause, drain, deploy drain
  and schedule pause are suppressed/explained without alarms.
- Supervisor persistence: `crates/atrium-server/src/supervisor/ready_wait.rs` and
  `service.rs`. Reads Ready tasks, claim-scope worker eligibility (fresh heartbeat, bound active
  agent-token allowlist, revoked/expired tokens rejected, the claim route's `worker:claim` or
  `worker:*` token scope satisfied, and `run_task` advertised in capabilities), occupied capacity
  lanes (queued commands do not occupy a lane; claimed/running leases and active runs do), project
  schedule, budget waits, dependency links and review occupancy. Brief dependency links are
  resolved only inside the originating `(brief_id, revision)` of each Ready task, so unrelated
  briefs or other revisions reusing the same node id never create a false dependency wait. Review
  occupancy is attributed only to lanes actually occupied by `waiting_for_approval` runs or
  review-task commands/runs, so a mere `review` task or global saturation below the project cap
  never masks capacity. Maintains one open incident per project, updates the same row on repeated
  checks, emits `supervisor.ready_incident_opened`/`_resolved` events plus audit rows with strictly
  increasing per-incident resource revisions (1 on open, incremented on repeated observations and
  resolution so realtime clients never drop the resolution after pickup), and resolves as
  `picked_up` when an incident task is claimed/started — including mixed queues where the remaining
  Ready work is still legitimately waiting (dependencies, budget, review or working hours), so the
  pickup is attributed from the incident's own attributed tasks rather than the aggregate waiting
  state. Complete pickup attribution is separated from the bounded presentation list: the core
  evaluation exposes a complete sorted `pickup_task_ids` set while `task_ids` remains bounded to
  50 ids for API/event payloads, and the server persists the complete set in
  `supervisor_ready_incident_pickup_tasks` with a per-task `attributed_at` timestamp preserved
  across updates and set to the check time when a task first joins the incident. Pickup attribution
  also checks durable `task.status_changed` events to `running`/`review`/`done` at or after that
  task's `attributed_at` (falling back to `opened_at` for legacy rows), so a claim followed by a
  retry back to `ready` or a `blocked` transition before the next check still resolves the incident
  as `picked_up`, including when the claimed task sorts beyond the 50-id presentation bound, while
  a claim that happened after incident opening but before the retried task joined the incident's
  attribution cannot falsely resolve an existing incident. If the retried task waits past the threshold
  again, the resolved incident stays bounded and a new distinct incident opens for the new episode
  instead of mutating or reopening the previous row. Incident count/oldest-wait metrics
  (`ready_task_count`, `oldest_ready_at`, `oldest_wait_ms`, event payload and persisted details)
  are scoped to the actionable primary-cause tasks, while `details.cause_counts` and the live view
  retain the per-cause breakdown, so an older legitimate wait never inflates an incident belonging
  to a newer actionable task. The live wire view now also exposes matched primary metrics
  (`primary_task_count`, `primary_oldest_ready_at`, `primary_oldest_wait_ms`) alongside the
  aggregate counters and breakdown.
- Migration: `crates/atrium-server/migrations/0052_ready_wait_incidents.sql` (renumbered from the
  former `0030_*` after `dev` introduced migration 0030 for AT-S09, avoiding a duplicate SQLx
  migration version) plus `0053_ready_wait_incident_revision.sql` adding the persisted monotonic
  incident `revision`, `0054_ready_wait_pickup_tasks.sql` adding the complete pickup-attribution
  child table (with an idempotent backfill from existing bounded `task_ids`), and
  `0055_ready_wait_attribution_time.sql` adding the per-task `attributed_at` column (backfilled
  from each incident's `opened_at` for pre-existing rows).
- Read API and contracts: `crates/atrium-server/src/supervisor/http.rs` exposes project-scoped
  `GET /api/v1/projects/{project_id}/supervisor/ready-wait`; the handler evaluates live diagnostics
  and reads persisted incident history without locking or reconciling incident rows, events, audit
  rows or work. `crates/atrium-contracts/src/supervisor.rs` defines the wire views; OpenAPI and
  event schema exports are updated.
- Hub UI: `apps/desktop/src/modules/hub/ReadyWaitNotice.tsx` renders the alert/waiting/suppressed
  explanation and recommendation with semantic tokens, hides healthy state without a hold, displays the
  cause-scoped `primary_task_count` and `primary_oldest_wait_ms` so alerts match their actionable
  cause rather than aggregate legitimate waits, and stays fresh from
  `supervisor.ready_incident_*` realtime events through `RealtimeQueryBridge`. Because diagnostics
  can change without any incident event (task/run/budget/review/schedule changes, or time moving
  past the threshold/schedule/heartbeat window), `RealtimeQueryBridge` also invalidates the
  project's `ready-wait` query on every project-scoped non-incident event and the notice polls every
  15 seconds (`READY_WAIT_REFRESH_MS`).
- Configuration: `ATRIUM_SUPERVISOR_READY_WAIT_MS` (default 300000 ms) sets the wait threshold.

## Selected work, prerequisites and holds

The check evaluates only work allowed by the current loop selection. A stopped
loop or elapsed deadline suppresses a worker alarm. Direct `task_dependencies`
and Brief dependencies are evaluated together. A cancelled prerequisite still
blocks the dependent task; only a completed prerequisite satisfies it.
Board snapshots return `pending_dependency_count` for cards and children in
the caller's team scope. Older snapshots default to zero. The task detail
links to accessible prerequisites and explains cancelled ones.

The read-only `ready-wait` response can include a separate `hold` even when
there is no incident. Its `ready_count` is the project count, independent of
the incident threshold. The reasons are `deadline`, `preview_only`,
`preview_paused` and `working_hours`. An eligible paused preview includes a
loop revision for a new manager decision. The view omits job identifiers.
The client pins the displayed count, project and revision while confirming.
See [the Design runbook](Design-previews.md) for the scope of a full resume.

`capture_waiting_count` counts tasks missing required human Capture input.
`design_waiting_count` covers unavailable Design references. A task may be
in both counts. Show each recovery action independently. Read-only diagnostics
can inspect files before the next supervisor tick, without creating holds.
Reviews waiting on files or an unverified merge retry release planner capacity.
An active worker lease still occupies its slot.

## Acceptance mapping

All six waiting reasons are covered by `crates/atrium-core/tests/ready_wait.rs` and the
real-PostgreSQL `crates/atrium-server/tests/at_s04_ready_wait.rs`:

| Waiting reason | Core coverage | Real-PostgreSQL coverage |
|---|---|---|
| Worker unavailable | `classifies_worker_unavailable_and_capacity_as_actionable_alerts`, `review_only_explains_saturated_capacity_and_never_masks_worker_outage` | `ready_wait_opens_one_incident_marks_explanation_and_resolves_on_pickup`, `worker_allowlist_is_project_specific_and_revoked_or_expired_tokens_are_ineligible`, `claim_scope_eligibility_requires_worker_claim_scope_and_run_task_capability` |
| Capacity | `classifies_worker_unavailable_and_capacity_as_actionable_alerts`, `review_only_explains_saturated_capacity_and_never_masks_worker_outage`, `free_capacity_is_not_misclassified_as_capacity_saturation` | `saturated_capacity_opens_capacity_incident_without_enqueuing`, `free_worker_with_queued_command_is_not_occupied_and_claim_saturates`, `review_pending_does_not_mask_worker_outage_or_free_capacity` (project cap), `review_occupancy_attribution_never_masks_capacity_saturation` |
| Dependencies | `classifies_legitimate_waits_without_alert` | `backlog_pause_and_legitimate_waits_do_not_raise_false_alarms` |
| Working hours | `classifies_legitimate_waits_without_alert`, `schedule_pause_is_working_hours_even_when_project_loop_is_paused` | `backlog_pause_and_legitimate_waits_do_not_raise_false_alarms` |
| Review | `classifies_legitimate_waits_without_alert`, `review_only_explains_saturated_capacity_and_never_masks_worker_outage` | `backlog_pause_and_legitimate_waits_do_not_raise_false_alarms`, `review_pending_does_not_mask_worker_outage_or_free_capacity`, `review_occupancy_attribution_never_masks_capacity_saturation` |
| Budget | `classifies_legitimate_waits_without_alert` | `backlog_pause_and_legitimate_waits_do_not_raise_false_alarms` |

Acceptance scenarios:

- Controlled time + real PostgreSQL: every server test injects explicit `OffsetDateTime` values
  and uses the isolated real-PostgreSQL fixture; no test was skipped.
- One alert per incident: repeated checks in
  `ready_wait_opens_one_incident_marks_explanation_and_resolves_on_pickup` update the same open
  row and emit one opened event/audit row (partial unique index also enforces one open incident
  per project).
- Automatic resolution after pickup: a real `QueueService::claim_next` claim followed by the next
  check resolves the incident with `resolution = 'picked_up'` and emits one resolved event/audit.
  The lifecycle test also asserts the opened event has revision 1 and the resolved event has a
  strictly higher revision matching the persisted incident revision.
- Mixed-queue pickup attribution (controlled clock + real PostgreSQL):
  `mixed_queue_pickup_resolves_incident_as_picked_up` opens an incident on a queue containing one
  actionable task and one budget-waiting legitimate task, claims only the actionable task, and
  proves the incident resolves as `picked_up` even though the aggregate evaluation state is
  `waiting` (budget) rather than `healthy`; the remaining Ready task and command count stay
  untouched.
- Brief dependency scoping (controlled clock + real PostgreSQL):
  `brief_dependencies_are_scoped_to_originating_brief_and_revision` proves unrelated briefs in the
  same project reusing node id `shared-1` do not satisfy each other's dependencies and that a
  dangling link from another revision of the same brief does not satisfy revision 2, while the
  same-brief/same-revision positive control still classifies as `Dependencies`.
- Claim followed by retry before the next check (controlled clock + real PostgreSQL):
  `claimed_task_retried_before_next_check_resolves_picked_up_and_bounds_episodes` opens an
  incident at t=61, claims the Ready task at t=131, transitions it `running -> ready` at t=132,
  and checks at t=140. It asserts the persisted resolution is `picked_up` with `resolved_at =
  t140`, `revision = 2`, uninterrupted `opened_at = t61`, persisted task ids/count/oldest metrics,
  exactly one opened and one resolved event/audit at revisions 1 and 2, no extra worker commands,
  and unchanged Ready task revision/revision-by-check. A later check at t=500 (stale heartbeat and
  retried wait past threshold) opens a second distinct incident while the first stays resolved.
- Retried task claimed before attribution (controlled clock + real PostgreSQL):
  `retried_task_claimed_before_attribution_does_not_resolve_existing_incident` opens an incident
  on `primary` at t=61, lets `later` be created at t=70, claimed at t=80 while the incident is
  open, and retried back to Ready at t=81, then first attributes `later` at the t=142 check (when
  it passes the 60s threshold). It asserts `primary` keeps `attributed_at = t61` while `later`
  gets `attributed_at = t142`, repeated checks at t=150 and t=160 preserve the same open incident
  and its single revision-1 opened event without resolving, and an actual claim of an attributed
  task at t=200 resolves the same incident as `picked_up` at t=210 (revision 5, one opened and one
  resolved event/audit) without the check enqueueing work or mutating task state.
- Claim followed by blocking before the next check (controlled clock + real PostgreSQL):
  `claimed_task_blocked_before_next_check_resolves_picked_up` performs the same claim then
  transitions `running -> blocked` before checking; it asserts persisted `picked_up` resolution,
  revision/event/audit counts and incident boundary fields, no second incident on a later check,
  and unchanged blocked task and command count.
- Older legitimate wait alongside a newer actionable task (controlled clock + real PostgreSQL):
  `older_legitimate_wait_alongside_newer_actionable_task_bounds_incident` seeds an older open
  budget wait (t=0) and a newer actionable task (t=50), checks at t=120, and asserts the incident
  covers only the newer task (`ready_task_count = 1`, `oldest_ready_at = t50`, `oldest_wait_ms =
  70_000`, single task id) while `cause_counts`/details retain `worker_unavailable: 1` and
  `budget: 1`. It also asserts the live view's cause-scoped metrics (`primary_task_count = 1`,
  `primary_oldest_wait_ms = 70_000`, `primary_oldest_ready_at = t50`) match the incident while the
  aggregate live counts retain both tasks (`long_waiting_count = 2`, `oldest_wait_ms = 120_000`).
  After claiming the newer task at t=131, the next check resolves the incident as `picked_up`
  while the aggregate state remains `Budget` waiting, with exact event/audit counts and boundary
  fields, no new incident on repeated checks, and no extra work enqueued.
- Complete pickup attribution beyond bounded presentation ids (controlled clock + real PostgreSQL):
  `pickup_attribution_tracks_tasks_beyond_bounded_presentation_ids` seeds 55 actionable Ready
  tasks, opens one incident at t=61, asserts `ready_task_count = 55` while the presentation
  `task_ids` list stays bounded at 50 and the pickup child table holds all 55 ids, repeats a check
  at t=100 (same incident, attribution still 55), then claims the task outside the presentation
  list at t=131 and checks at t=140. The incident resolves `picked_up` (revision 3, opened event
  revision 1, resolved event revision 3), `task_ids` stays bounded at 50, only the explicit claim
  command exists, and remaining Ready tasks stay untouched.
- Backlog, pause and legitimate waits do not raise false alarms:
  `backlog_pause_and_legitimate_waits_do_not_raise_false_alarms` asserts zero incidents for
  backlog, explicit pause, closed working hours, open budget wait, open dependency and pending
  review, while still returning explanations/recommendations.
- Claim-scope eligibility (controlled clock + real PostgreSQL):
  `claim_scope_eligibility_requires_worker_claim_scope_and_run_task_capability` proves a fresh,
  bound, allowlisted worker without `worker:claim` (and later without `run_task` capability) is
  ineligible, while `worker:*` wildcard or restored capability resolves the incident.
- Review occupancy attribution (controlled clock + real PostgreSQL):
  `review_occupancy_attribution_never_masks_capacity_saturation` proves a `review` task with no
  occupying lane does not turn project-cap saturation into a Review wait and a project below its
  cap with an occupied review lane still alerts Capacity when the global worker pool is full.
- Read-only diagnostics GET (controlled clock + real PostgreSQL):
  `diagnostics_get_is_read_only_and_never_reconciles_incidents` proves GET never creates, updates
  or resolves incidents, never appends events/audit, and leaves `last_observed_at`/`updated_at`,
  Ready task status/revision and `worker_commands` unchanged even at a later clock time.
- The check itself does not enqueue work: every server test asserts `worker_commands` counts are
  unchanged and Ready task status/revision stay unchanged.
- Hub shows explanation and recommendation for all six waiting causes and suppressed pause, hides
  healthy state, and updates live from realtime incident events:
  `apps/desktop/tests/at_s04_ready_wait.test.tsx`, including a dedicated regression test that
  clears the live alert after a `picked_up` resolution event advancing the incident revision
  (1 → 2) without a manual refresh, and a rendered regression test
  (`shows the actionable cause count and age instead of aggregate legitimate waits`) where the
  view carries an aggregate count/age of 3 tasks / 120 min alongside an actionable primary cause
  of 1 task / 1 min and the banner renders the cause-consistent `1 Ready task(s)` badge and
  `Oldest wait: 1 min` age.
- Hub refreshes diagnostics without incident events: `refreshes Hub diagnostics on a non-incident
  project event` applies a `task.status_changed` event with no supervisor incident event and
  asserts the waiting cause/explanation updates via refetch; `polls Hub diagnostics when no
  realtime event is emitted` advances controlled timers past `READY_WAIT_REFRESH_MS` with no event
  at all and asserts the diagnostics refetch and render the new cause/explanation.

## Original verification evidence

Run in this worktree against a shared disposable PostgreSQL 17.12 server
(`TEST_DATABASE_URL`/`DATABASE_URL` set; database fixture creates/drops isolated databases):

```text
$ cargo test -p atrium-core --test ready_wait
running 9 tests
test actionable_cause_wins_over_legitimate_wait_in_the_same_project ... ok
test below_threshold_is_healthy_and_no_alert ... ok
test bounded_presentation_task_ids_keep_complete_pickup_attribution ... ok
test classifies_legitimate_waits_without_alert ... ok
test classifies_worker_unavailable_and_capacity_as_actionable_alerts ... ok
test free_capacity_is_not_misclassified_as_capacity_saturation ... ok
test paused_and_draining_projects_are_suppressed_without_alert ... ok
test schedule_pause_is_working_hours_even_when_project_loop_is_paused ... ok
test review_only_explains_saturated_capacity_and_never_masks_worker_outage ... ok
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

$ cargo test -p atrium-server --test at_s04_ready_wait -- --nocapture
running 17 tests
test ready_wait_http_endpoint_is_project_scoped_and_returns_explanation ... ok
test ready_wait_opens_one_incident_marks_explanation_and_resolves_on_pickup ... ok
test pickup_attribution_tracks_tasks_beyond_bounded_presentation_ids ... ok
test mixed_queue_pickup_resolves_incident_as_picked_up ... ok
test claimed_task_retried_before_next_check_resolves_picked_up_and_bounds_episodes ... ok
test retried_task_claimed_before_attribution_does_not_resolve_existing_incident ... ok
test claimed_task_blocked_before_next_check_resolves_picked_up ... ok
test older_legitimate_wait_alongside_newer_actionable_task_bounds_incident ... ok
test diagnostics_get_is_read_only_and_never_reconciles_incidents ... ok
test review_pending_does_not_mask_worker_outage_or_free_capacity ... ok
test saturated_capacity_opens_capacity_incident_without_enqueuing ... ok
test claim_scope_eligibility_requires_worker_claim_scope_and_run_task_capability ... ok
test worker_allowlist_is_project_specific_and_revoked_or_expired_tokens_are_ineligible ... ok
test brief_dependencies_are_scoped_to_originating_brief_and_revision ... ok
test review_occupancy_attribution_never_masks_capacity_saturation ... ok
test free_worker_with_queued_command_is_not_occupied_and_claim_saturates ... ok
test backlog_pause_and_legitimate_waits_do_not_raise_false_alarms ... ok
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

$ cargo test -p atrium-server --test p1_01_migrations --test p8_01_migration \
    --test p2_07_migration --test p2_06_server_lifecycle
p1_01_migrations: 11 passed; 0 failed
p2_06_server_lifecycle: 12 passed; 0 failed
p2_07_migration: 2 passed; 0 failed
p8_01_migration: 1 passed; 0 failed
(no test skipped; real PostgreSQL 17 server via TEST_DATABASE_URL/DATABASE_URL)

$ npx vitest run tests/at_s04_ready_wait.test.tsx --reporter=verbose
✓ shows the alert explanation and recommendation for an actionable incident
✓ shows the actionable cause count and age instead of aggregate legitimate waits
✓ shows legitimate waits as a non-alert explanation and hides healthy state
✓ shows an unexplained wait without alert styling when no blocking cause is classified
✓ wires the Hub API client to the project supervisor ready-wait endpoint
✓ updates the Hub incident live from supervisor realtime events without a manual refresh
✓ clears the Hub incident live after pickup without a manual refresh
✓ refreshes Hub diagnostics on a non-incident project event
✓ polls Hub diagnostics when no realtime event is emitted
✓ renders the explanation and recommendation for all six waiting causes and suppressed pause
Test Files 1 passed (1), Tests 10 passed (10)

$ npx vitest run tests/at_s04_ready_wait.test.tsx tests/reconcile.test.ts
Test Files 2 passed (2), Tests 19 passed (19)

$ cargo test -p atrium-contracts --test schema_export --test events
events: 8 passed; schema_export: 7 passed
```

Additional checks: `npm run typecheck` for `apps/desktop` passed; `cargo clippy -p atrium-server
--lib --test at_s04_ready_wait --no-deps -- -D warnings` passed; changed Rust files were
formatted with `rustfmt --edition 2024` and `git diff --check` is clean. Workspace-wide
`cargo fmt --check` and `cargo clippy --workspace --all-targets` still report pre-existing issues
in `crates/atrium-worker` from the synced `dev` branch (not touched by this task).
