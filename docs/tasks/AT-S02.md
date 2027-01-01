# AT-S02 — AI budget reservation and actual usage

Status: implemented; core/worker/server/desktop verified locally without paid model calls, including
all AI-budget, worker/server end-to-end and design-generation suites against real PostgreSQL 17 with
no skipped fixtures.

## Local reliability follow-up

Run detail, evidence and lists expose `usage_status` per counter. Preserve known
zeroes and mark incomplete totals as partial. On late delivery, read billed
agent and reviewer rows for the exact attempt without rewriting its receipt.
Check both attempts after expiry, replay and a new claim in `at_s02_ai_budget`.

Published worker receipts use the same attempt ledger as the read source. A
receipt observation replaces one matching ledger row (restoring per-side
completeness) and cannot hide other genuine same-phase model calls. Historical
synthetic receipts without a worker lease fallback to receipt observations, then
legacy run columns. `terminal_receipt_projects_all_billed_same_phase_model_calls_once`
covers differing and identical second calls before and after completion and replay.
Late ledger rows conservatively treat an incomplete zero as a missing-side
placeholder; positive subtotals and known zeros remain observations.

## Scope

Estimate the whole run (agent plus reviewer, except audits) deterministically before launch, reserve
capacity atomically against the existing project/day/task budget limits, preserve explicit zero cost
as known versus missing cost as unknown, settle actual provider usage exactly once (including
duplicate result delivery, cancellation, timeout and late results), and show remaining balances plus
wait reasons in the Hub.

## Implementation

- On a full-autonomy implementation retry after independent rejection, a
  `review-diagnosis-v1` worker can ask the orchestrator for one read-only diagnosis
  if review rejects the new verified head again. Require the exact same configured
  model and a fresh phase authorization. Bind the offer to its worker, command,
  delivery and run in the server audit log. Ignore unsolicited diagnoses.
  Share the review deadline (at most two
  minutes for diagnosis), reservation, quota observations and final ledger row.
  Keep the original verdict, session and signature. Advice may identify a missing
  dependency or guide the next permitted repair. It cannot grant an attempt or
  approve a change. Verify-only and human-approval runs skip the extra session.
- Deterministic whole-run and per-phase estimates come from project AI settings; missing pricing
  stays `cost_known = false` while explicit zero pricing stays `cost_known = true`. Reviewers are
  included unless the task kind is `audit`.
- Reservations are acquired and settled atomically against PostgreSQL with project-row locking so
  concurrent last-capacity requests admit only one. Run, reviewer and design-generation settlement
  paths take the same project serialization lock before recording spend and consuming a reservation,
  so a competing admission waits for in-flight settlement and cannot be admitted against stale
  estimate/usage totals or leave an excess reservation. Expired active reservations are released in the
  same transaction as claim/renewal/authorization, and renewals only extend active rows whose
  expiry is still strictly after the current time; expired rows are never extended or reactivated.
- Settlement records known partial token/cost subtotals with independent `cost_known` /
  `tokens_known` completeness flags, preserves explicit zero, keeps missing values unknown, and is
  idempotent across repeated HTTP result delivery, cancellation racing delivery, lease expiry, and
  late results from earlier attempts. Spend is never dropped or counted twice. Distinct model-call
  reservations in the same phase/run/source each append their own ledger row keyed by reservation
  id (`0071_model_call_spend_idempotency.sql` scopes the run/attempt/source unique index to
  non-model-call rows), while replaying one reservation under a changed source label resolves to
  its original row and is rejected as a conflict without adding spend. Cross-path reconciliation
  works in both delivery orders: a generic run-phase delivery arriving either before or after the
  matching model-call settlement reuses the existing row/key so one ledger row, spend event
  and audit entry remain with unchanged totals after replay. There is only one generic identity
  per run, attempt and source. If keyed usage arrived first, different generic usage requires
  another unlinked reservation on this exact run covering that phase. A task-only reservation,
  a different run, or a reservation for the other phase cannot authorize it. Late usage can
  attach to an unlinked, expired or cancelled reservation without reopening it. Any conflicting
  redelivery of the generic identity or a confirmed reservation is still rejected.
  Reservations settled under a reservation key link to their ledger row
  (`0072_budget_reservation_spend_link.sql`) for active, consumed, and already
  released/cancelled/expired rows (released status, reason and timestamp are preserved). A newly
  recorded generic run-phase entry consumes and links only the oldest active reservation for the
  run (`0073_budget_reservation_sequence.sql`) whose phase covers that usage (`run_usage` selects
  an `agent` or whole-run `run` reservation, `reviewer_usage` selects a `reviewer` or whole-run
  `run` reservation; design-generation rows are never eligible); that automatic link is marked
  provisional (`0074_budget_spend_link_provisional.sql`) until keyed settlement confirms it. Other
  same-phase and other-phase reservations stay active holding capacity until their own settlement,
  and repeated delivery is a no-op that never consumes another reservation. While a provisional
  link is ambiguous between same-phase reservations with unequal estimates, the gate attributes
  capacity conservatively: the provisional owner adds `max(0, owner_estimate - min_other_unclaimed_held_estimate)`
  per cost/token metric so the effective hold is `spend + sum(estimates) - min(estimate)` across
  the ambiguous set (the larger outstanding estimate keeps reserving capacity at project, daily
  and task scope) until keyed settlement confirms or detaches the link or the owner expires. When the newer
  same-phase reservation's differing usage arrives generically first, its matching keyed
  settlement claims the generic row (transferring the tentative link from the oldest reservation)
  and the older reservation's keyed settlement appends its own row instead of being rejected or
  double counted; detaching the tentative link restores the older reservation to active so its
  outstanding estimate keeps conserving capacity (or releases it as expired when its expiry
  already passed) until its own settlement arrives, so a competing positive-cost admission is
  denied between keyed settlements; whichever keyed settlement arrives first, both reservations
  are consumed and linked to their matching usage rows exactly once and repeated deliveries never
  alter them. Generic run-phase reservation selection prefers an exact-run reservation over an
  unbound task-scoped reservation even when the unbound row names the specific phase (avoiding
  PostgreSQL `DESC NULLS FIRST` on the boolean run match and including eligible unbound rows in
  conservative provisional-capacity ambiguity). Cancelling an ambiguously provisional consumed
  reservation releases it as `cancelled` immediately while keeping its tentative link available
  for keyed reassignment; reassignment preserves released status/reason/timestamp instead of
  resurrecting it active, and late keyed usage links its own ledger row while staying released.
  Late
  identical usage for cancelled/expired same-phase reservations records and links two distinct
  ledger rows regardless of whether the generic delivery arrives before, between or after the
  settlements, and repeated generic/settlement delivery stays idempotent without altering the
  released rows. AT-S02 migrations are numbered `0067`–`0074` after syncing `dev` migrations
  `0037`–`0046`.
- Worker streamed usage aggregation deduplicates replayed message/part events, repeated root JSON
  event ids, and explicit SSE transport ids on completed steps lacking message/part identity (a
  JSON envelope event id wins over an explicit SSE transport id, so the same JSON event replayed
  under distinct transport ids still counts once, while distinct JSON event ids still sum), links
  the same JSON event id replayed with and without a message or part identity in either delivery
  order into one step cell, replays a message-only step with its part id after an intervening
  cumulative message update while keeping per-event message layers so moving one aliased step
  into its part leaves the remaining cumulative message aggregate competing by maximum alongside
  another distinct part sharing that message, links identity-less legacy `message.updated`
  replays back to their JSON-event-id step cell even when counters (for example cost) are split
  across the identity-bearing and identity-less deliveries, merges complementary or missing
  counters across identity-changing replays without losing or double counting spend, keeps
  events that only inherit an SSE last-event id distinct, extracts nested part/message identities
  from root-session events (including counters split between a nested `part` and the outer `data`
  object or nested under `usage`), sums distinct billed steps even when counters are identical,
  merges counters split across `properties`/`info`/`part`, parses final statistics split across
  nested `usage.tokens` and top-level `tokens`/cost without needing streamed fallback, retains
  post-cap usage, and falls back
  to observed streamed usage when final statistics fail or omit fields without fabricating
  completeness.
- Hub budget status exposes remaining cost/token budget, per-task remaining balances, unknown
  counters and the active waiting reason in EN/CS.

## Admission, contention and recovery

- The server locks a command before its project, task, run and reservations
  when those rows already exist. Price changes and settlement use the same
  project lock. A path holding a later lock must defer or return a conflict
  if it cannot acquire an earlier lock immediately.
- Reuse a live whole-run estimate while the amount, tokens and both
  completeness flags match. Keep the old row and allocate a new key after
  repricing. Recheck project, daily and task limits before issuing a lease.
  A claim or a replay of a prepared commit requires an existing live
  estimate. Fresh scheduling can replace an expired one.
- A first lease and its renewals extend shorter live reservations. Leave
  later or unlimited reservations intact. Keep each Designer attempt tied
  to its own command even when an older result arrives after a retry.
  Late usage requires the original lease, project, task (if any), issued
  `design.generate:{job}:attempt:{n}` command and matching
  `design-generate:{job}:command:{command}` reservation. A released row
  can prove attribution. Settlement keeps it released, leaves the current
  retry alone and adds at most one charge for the original command.
- Migration `0096` records `dependency_deferred_at` only when the server
  releases a queued dependent's live estimate for its prerequisites.
  Preserve the command, payload, queue epoch and verification pin. Exclude
  the suspended command from claims and capacity until its prerequisites
  finish and a new estimate passes the gate.
- Settle the original worker receipt before validating an orchestrator plan
  or audit report. Invalid reports still cost what the provider billed.
  When children exceed the remaining budget, retain the approved plan,
  edges and children. A project or daily wait leaves the child Ready. A
  task limit blocks it. Issue commands only for funded children.
- A shared worker can skip a busy candidate and claim another project.
  Expiry recovery uses the same fixed clock for all pages, ordered by
  deadline and command ID. Lock contention (`55P03`) rolls back the
  individual candidate, including audit and refund changes. Other database
  failures abort the operation. Capture chat never retries paid inference
  automatically after lease loss.

See the [queue regression inventory](../TESTING.md#queue-admission-and-recovery)
for the PostgreSQL tests and [prepared verification](verify-existing.md) for
operator recovery.

## Tests

- Core: `crates/atrium-core/tests/at_s02_ai_budget.rs` (zero vs unknown price, whole-run estimate
  including reviewer, settings parsing, reported-usage combine).
- Server real PostgreSQL: `crates/atrium-server/tests/at_s02_ai_budget.rs` (atomic last-capacity
  admission, success/replay, cancellation/timeout with late usage, missing vs zero flags, partial
  subtotals, conflicting key reuse, insufficient capacity and wait reasons, Hub status auth/query
  validation, every queue admission path, mixed-expiry run renewal, expiry race serialization,
  and deterministic settlement-vs-competing-admission races for run/reviewer/model-call paths
  verifying the competing admission blocks then is denied, original usage is recorded once,
  duplicate settlement replay stays idempotent, and no excess reservation is created, plus
  two distinct same-phase model-call reservations on one run with identical and differing usage
  each contributing one ledger row/event/audit once across replays, a changed-source replay
  of one reservation conflicting without adding spend, cross-path generic/model-call replay
  in both delivery orders keeping one ledger row, one spend event, one audit entry and unchanged
  30/140/20 totals while consuming the active reservation, generic-first `record_run_phase_usage_in_tx`
  delivery with two same-phase reservations covering identical and differing usage and both
  settlement orders plus repeated delivery asserting two ledger rows, correct aggregate spend,
  two events/audits, distinct linked rows, the second reservation remaining active until its own
  settlement, and both reservations consumed exactly once,
  `generic_delivery_prefers_exact_run_over_unbound_reservation_once` covering exact-run versus
  unbound reservation selection across whole-run/agent phases and both estimate orderings with
  reservation states, conservative and settled remaining project/day/task capacity, and
  exactly-once spend after replay, `cancellation_between_generic_delivery_and_keyed_reassignment_settles_once`
  cancelling the initially selected provisional owner between generic delivery and keyed
  reassignment across identical/differing usage and both estimate orders asserting released
  state/reason/timestamp preservation, exact remaining project/day/task capacity at every stage,
  two linked ledger rows, aggregate spend and two events/audits after repeated replay, and a
  combined generic-first regression
  with unequal same-phase estimates (60/90 micros under a 170-micro project/day limit and a
  165-micro task limit) covering both estimate orderings (older smaller/newer larger and older
  larger/newer smaller), identical and differing usage (generic payload for older or newer
  reservation), both settlement orders, repeated generic/keyed deliveries before and after each
  settlement, conservative provisional capacity (reserving the larger 90-micro estimate while the
  generic row's owner is ambiguous), denied project/day and task-limit-only admissions during the
  generic-to-keyed settlement window that the old non-conservative attribution would have allowed
  (including `ProjectBudgetExceeded`, `DailyBudgetExceeded` and `TaskBudgetExceeded` reasons),
  exact remaining project/day/task capacity at every stage, two linked ledger rows, exact
  aggregate spend and two events/audits after replay, and both reservations consumed
  exactly once, a generic-first regression delivering
  the newer reservation's differing usage first followed by both keyed settlement orders and
  duplicate deliveries asserting exactly two correctly linked ledger rows, exact aggregate spend,
  one event/audit per call, released capacity and both reservations consumed exactly once, a
  budget-limit regression reserving two
  calls at the 120-micro limit, delivering the first call's generic usage twice while the second
  reservation stays active and a competing admission is denied, then settling the second call
  (identical and differing usage) with exact two-row totals and two events/audits, a
  simultaneous agent-plus-reviewer reservation regression covering generic-first and
  keyed-first delivery, normal and reversed generic phase order, duplicate delivery, exact
  phase-to-row links, exact aggregate spend/events/audits and remaining capacity, and
  cancelled/expired same-phase reservations with identical late usage across direct,
  generic-first, generic-between and generic-after deliveries in both settlement orders asserting
  two distinct linked ledger rows, correct aggregate spend, two events/audits, preserved released
  status/reason/timestamp and idempotent replay).
- Server worker-to-server HTTP + real PostgreSQL: `crates/atrium-server/tests/at_s02_worker_server_e2e.rs`
  (missing cost/partial tokens, streamed fallback when final stats fail/omit fields, replayed and
  distinct `step-finish` part ids with identical counters, repeated and distinct root JSON event
  ids without message/part identity, repeated/distinct explicit SSE transport ids, the same JSON
  event id replayed under distinct transport ids deduplicating while distinct JSON event ids sum,
  the same JSON event id replayed with and without a message or part identity in both orders
  settling exact single-step consumption with failed and omitted final statistics and idempotent
  result redelivery, the combined shared-message cumulative-update and event-id alias scenario
  (distinct parts sharing one message plus early/full cumulative updates, a message-only step
  replayed with its part id after the intervening cumulative update, each event id replayed with
  and without identity) settling exactly 140/20/30 once in PostgreSQL across both delivery orders
  and repeated result delivery, complementary and missing counters across identity-changing
  replays (linked part+message/plain, message-only/part-only, complete/missing replay) alongside a
  distinct part sharing the message settling exactly 140/20/30 once in PostgreSQL across both
  delivery orders and repeated result delivery, legacy `message.updated` shared-message cumulative
  updates combined with event-id aliases also settling exactly 140/20/30 once across both delivery
  orders and duplicate result delivery when final stats fail or omit fields, shared-message
  cumulative updates and distinct parts combined with event-id aliases on every event including
  the cumulative message totals settling exactly 140/20/30 once in PostgreSQL across both delivery
  orders, failed and omitted final statistics, and duplicate result delivery, the existing
  shared-message cumulative-update scenario combined with event-id aliases whose identity-less
  legacy `message.updated` replay carries complementary cost counters settling exactly 140/20/30
  once over HTTP/SSE and PostgreSQL across both delivery orders and duplicate result delivery
  with failed or omitted final statistics, inherited transport ids kept distinct, nested part/message ids on root-session events with counters split across the
  nested part and outer data object, final stats split across nested `usage.tokens` and top-level
  `tokens`/cost with no streamed usage events falling back, message/part/terminal
  format coverage, split `properties`/`info` and `part`/`properties` counters, post-cap usage,
  stale snapshots, cancellation/graceful shutdown/lease expiry, repeated HTTP result delivery
  persisted once, design-generation partial usage on cancellation/retry).
- Design generation real PostgreSQL: `crates/atrium-server/tests/p9_09_design_generation.rs`
  (reservation before dispatch, shared capacity competition, concurrent last-capacity admission,
  settlement/replay, cancellation/expiry with late usage, partial/unknown flags, claim/renewal
  extending the live reservation across expiry while mixed-expiry expired rows are released and
  never extended, and a deterministic design-generation settlement-vs-competing-admission race
  verifying the competing admission blocks then is denied, actual usage is recorded once even on
  duplicate result delivery, and no excess reservation is created).
- Worker: `crates/atrium-worker/tests/at_s02_worker_usage.rs`,
  `crates/atrium-worker/tests/p2_05_opencode.rs`,
  `crates/atrium-worker/tests/p2_02_worker_runtime.rs` and
  `crates/atrium-worker/tests/p9_09_design_generation.rs` (actual metadata, zero vs unknown,
  partial subtotals, split counters, replay/dedupe, post-cap timeout/cancel, missing/failed stats,
  agent/reviewer cancellation and pre-reviewer budget gate).
- Desktop: `apps/desktop/tests/at_s02_budget_status.test.tsx` and the Hub suites
  `apps/desktop/tests/{p6_03_hub_api,p6_03_hub_board,p6_03_hub_comments,p6_03_hub_core_ui,p6_03_hub_knowledge_metrics,p6_03_hub_task,p6_03_hub_theme,p9_hub_roster_header}`
  (remaining budget, unknown counters, task balances, wait reason, polling/cleanup, EN/CS parity).

## Verification

### Cross-phase reconciliation after worker commit `f4245d8`

The regression initially used the final charge (120 micros) as the pre-call hold even though
the whole-run estimate is 90. The test now checks the 90-micro hold independently of actual usage,
and verifies token balances at every stage against separate project/day/task limits (800/700/600).
With those checks in place, the original ledger on PostgreSQL 17.12 passed `agent-gwhole-wfirst`
and failed `agent-gwhole-dfirst` with `IdempotencyConflict`: a provisional agent link prevented
the differing dedicated charge from settling while a whole-run reservation was still available.

The ledger now looks for unlinked reservations on the same run covering the usage source:
`run_usage` can map to `agent` or `run`, and `reviewer_usage` to `reviewer` or `run`.
When differing keyed usage disproves the provisional assignment and there is a single
cross-phase alternative, the transaction transfers the tentative link and records the
keyed charge separately. A matching keyed report confirms the generic row. Same-phase
reservations keep their existing conservative holds, and confirmed links retain conflict
checking. The fix uses existing columns and the existing project lock, with no new migration.

The worker cancellation tests now observe the fake server receiving the prompt before starting
their two-second SSE delivery deadline. Git worktree preparation previously ran inside that
deadline on Windows. The 800 ms model timeout, callback cap, cancellation, partial cost,
token and completeness assertions are unchanged.

Local verification on Windows with `--test-threads=2`, `TEST_DATABASE_URL` pointed at
isolated PostgreSQL 17.12 instances, and `--nocapture` for database suites:

- `atrium-server --test at_s02_ai_budget` on `127.0.0.1:55432`: **42 passed**, no skips
  or ignored cases. This includes `two_concurrent_requests_for_last_capacity_only_one_passes`,
  `cancellation_and_timeout_release_and_late_usage_is_not_lost`,
  `missing_usage_is_unknown_and_explicit_zero_is_known`, partial subtotals, late/repeated
  delivery, and settlement racing admission for agent, reviewer and model calls.
  `generic_first_whole_run_and_dedicated_phase_reservations_differing_usage_settle_once`
  passed all eight cases: each pair below with generic usage for either reservation and both
  whole-first and dedicated-first settlement. After two additional rounds of generic and keyed
  replay each case still had two distinct confirmed links, two ledger rows, two spend events,
  one audit per row, unchanged reservation timestamps and zero outstanding holds.

| Pair | Cost micros / input / output | Remaining micros (project/day/task) | Remaining tokens (project/day/task) |
| --- | --- | --- | --- |
| Whole + agent | 190 / 130 / 60 | 310 / 310 / 230 | 610 / 510 / 410 |
| Whole + reviewer | 165 / 110 / 55 | 335 / 335 / 255 | 635 / 535 / 435 |

- On `127.0.0.1:55435`, `p3_04_db` initially found one consumed hold instead of two in
  `budget_gate_reservations_are_serialized_and_conserved_under_concurrent_claims`. The legacy
  aggregate completion wrapper now closes multiple unbound task holds together only when
  there was no run-bound reservation. The strengthened test checks two consumed holds,
  a single linked charge and no provisional owner. `p3_04_db` **9 passed**, `p3_04_integration`
  **2 passed**, `p3_04_migrations` **3 passed**, `p9_09_design_generation` **28 passed**.
- `at_s02_worker_server_e2e` initially failed Windows worker setup due to a Unix-only
  toolchain path. The fixture now uses native path lists, Git and a portable `git --version`
  verification command. On `127.0.0.1:55435`, 35/37 passed, including HTTP/SSE usage,
  partial counters, missing cost and replay. After preserving canonical Windows worker roots
  for repository containment checks, the two remaining cases passed in a targeted run
  (`failed_design_generation_cancelled_after_handler_return_preserves_partial_usage_once`
  and `failed_design_generation_cancelled_during_result_retry_backoff_preserves_partial_usage_once`).
  They verify 320 input / 40 output / 425 micros with both completeness flags false and
  two replays. The other 35 were not rerun after this last fixture change.
- Core library **71 passed**, core `at_s02_ai_budget` **4 passed**; worker library **77 passed**,
  `at_s02_worker_usage` **18 passed**, `p2_02_worker_runtime` **12 passed**, worker
  `p9_09_design_generation` **9 passed**. The wider `p2_05_opencode` suite passed 36/37:
  `process_launch_through_runner_isolates_dirs_and_maps_spawn_failure` failed the
  `OpenCodeError::Offline` assertion on Windows. The process launcher was outside this change.
- Clippy with `-D warnings` passed on the server library and affected server/worker test
  targets. The Windows checkout has CRLF in untouched files; `cargo fmt --all -- --check
  --config newline_style=Auto` passed. No live model or production requests.

### Earlier verification

Ran locally against the isolated PostgreSQL 17.12 server
(`TEST_DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres`; every DB test creates and
migrates its own `atrium_test_<uuid>` database; zero skipped fixtures, zero ignored tests, no paid
model calls):

- `cargo test -p atrium-core --test at_s02_ai_budget` -> 4 passed
- `cargo test -p atrium-server --test at_s02_ai_budget --test at_s02_worker_server_e2e --test p3_04_migrations -- --test-threads=4`
  -> latest round 35 + 37 + 3 passed (including
  `generic_first_with_two_same_phase_reservations_settles_two_rows_once`,
  `expired_and_cancelled_same_phase_reservations_identical_late_usage_settle_once`,
  `same_phase_model_call_reservations_and_changed_source_replay_settle_once` and
  `replayed_settlement_still_consumes_active_reservation_without_duplicate_spend` using the
  public generic `record_run_phase_usage_in_tx` in both cross-path delivery orders)
- `cargo test -p atrium-server --test p9_09_design_generation -- --test-threads=4`
  -> 28 passed
- `cargo test -p atrium-server --test at_s02_ai_budget --test at_s02_worker_server_e2e --test p9_09_design_generation -- --test-threads=4`
  -> latest round 35 + 37 + 28 passed after fixing released-reservation linking and
  generic-first reverse-order reconciliation, including
  `same_json_event_id_with_and_without_message_or_part_id_settles_single_step_both_orders`,
  `shared_message_cumulative_updates_with_event_id_aliases_settle_once_over_http`,
  `legacy_shared_message_cumulative_updates_with_event_id_aliases_settle_once_over_http`,
  `combined_shared_message_cumulative_updates_and_event_id_aliases_settle_once_over_http`,
  `combined_shared_message_cumulative_updates_and_event_id_alias_split_counters_settle_once_over_http`,
  `nested_root_session_part_split_counters_settle_once_over_http`,
  `split_nested_top_level_final_stats_without_streamed_fallback_settle_once_over_http`,
  `complementary_and_missing_counters_across_identity_changing_replays_settle_once_over_http`,
  `settlement_of_last_capacity_serializes_with_competing_admission_for_run_reviewer_and_model_call`
  and `design_generation_settlement_serializes_with_competing_admission_and_settles_once`
  (re-ran the affected server suites with `--test-threads=4` after adding the combined
  shared-message cumulative-update/event-id-alias and reverse-order cross-path reconciliation
  regressions: 35 + 37 + 28 passed)
- `cargo test -p atrium-worker --lib --test at_s02_worker_usage --test p2_02_worker_runtime --test p2_05_opencode --test p9_09_design_generation -- --test-threads=4`
  -> 79 + 18 + 12 + 37 + 9 passed (also re-ran `cargo test -p atrium-worker --all-targets`
  at default test parallelism: all targets passed)
- `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean
- Attempt 63 against the same isolated PostgreSQL 17.12 server (`TEST_DATABASE_URL=...`,
  zero skipped fixtures/ignored tests, no paid calls):
  - `cargo test -p atrium-server --test at_s02_ai_budget -- --test-threads=4` -> 37 passed
    (including `generic_first_with_two_same_phase_reservations_settles_two_rows_once`,
    `budget_limit_generic_first_replay_keeps_second_reservation_active` and the new
    `simultaneous_agent_and_reviewer_reservations_phase_aware_generic_and_keyed_delivery_settle_once`)
  - `cargo test -p atrium-server --test p9_09_design_generation --test at_s02_worker_server_e2e --test p3_04_migrations -- --test-threads=4`
    -> 37 + 28 + 3 passed
  - `cargo fmt --all -- --check` -> clean
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean
- Attempt 64 against the same isolated PostgreSQL 17 server (`TEST_DATABASE_URL=...`, zero
  skipped fixtures/ignored tests, no paid calls):
  - `cargo test -p atrium-server --test at_s02_ai_budget -- --test-threads=4` -> 38 passed
    (including `generic_first_newer_differing_usage_settles_two_linked_rows_both_orders_once`,
    `generic_first_with_two_same_phase_reservations_settles_two_rows_once`,
    `budget_limit_generic_first_replay_keeps_second_reservation_active` and the updated
    `ai_budget_migration_adds_flags_and_reapplies_idempotently`)
  - `cargo test -p atrium-server --test at_s16_environments_migration --test p3_04_migrations -- --test-threads=4`
    -> 2 + 3 passed (migration count/upgrade coverage updated for `0074`)
  - `cargo fmt --all -- --check` -> clean
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean
- Attempt 68 against the isolated PostgreSQL 17.12 server (`TEST_DATABASE_URL=...`, zero skipped
  fixtures/ignored tests, no paid calls):
  - Made provisional generic-delivery attribution conservative for unequal same-phase estimates
    across project, daily and task limits (`active_reserved_in_conn` holds the worst-case
    ambiguous outstanding estimate until keyed settlement confirms/detaches the link or the
    provisional owner expires).
  - Extended `generic_first_unequal_same_phase_estimates_identical_and_differing_usage_settle_once`
    to prove project/day admission denial (citing `ProjectBudgetExceeded` and
    `DailyBudgetExceeded`) and same-task task-limit-only denial (`TaskBudgetExceeded`) during the
    generic-to-keyed settlement window for the older-larger estimate ordering (probes that fit the
    old non-conservative accounting), plus exact conservative remaining capacity and downstream
    replay spend/events/audits.
  - `cargo test -p atrium-server --test at_s02_ai_budget -- --test-threads=4` -> 39 passed
  - `cargo fmt --all -- --check` -> clean
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean
- Attempt 67 against the isolated PostgreSQL 17.12 server (`TEST_DATABASE_URL=...`, zero skipped
  fixtures/ignored tests, no paid calls):
  - Extended `generic_first_unequal_same_phase_estimates_identical_and_differing_usage_settle_once`
    to both estimate orderings (older smaller/newer larger and older larger/newer smaller) and a
    165-micro task limit alongside the 170-micro project/day limit, verifying remaining
    project/day/task capacity before and after keyed settlements and duplicate deliveries, denied
    competing admissions between settlements, and a same-task admission that fits project/day
    but is blocked specifically by the task limit with `TaskBudgetExceeded`.
  - `cargo test -p atrium-server --test at_s02_ai_budget -- --test-threads=4` -> 39 passed
  - `cargo fmt --all -- --check` -> clean
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean
- Attempt 66 against the same isolated PostgreSQL 17 server (`TEST_DATABASE_URL=...`, zero
  skipped fixtures/ignored tests, no paid calls):
  - Added `generic_first_unequal_same_phase_estimates_identical_and_differing_usage_settle_once`
    covering generic-first delivery with two same-phase reservations of unequal estimates (60/90)
    under a 170-micro project/day limit, identical and differing usage delivered for the older or
    newer reservation, both keyed settlement orders, repeated generic and keyed delivery before
    and after each settlement, remaining capacity and denied competing admission at every stage,
    exactly two linked ledger rows, exact aggregate spend and two events/audits, and both
    reservations consumed exactly once.
  - `cargo test -p atrium-server --test at_s02_ai_budget -- --test-threads=4` -> 39 passed
  - `cargo fmt --all -- --check` -> clean
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean
- Attempt 65 against the same isolated PostgreSQL 17 server (`TEST_DATABASE_URL=...`, zero
  skipped fixtures/ignored tests, no paid calls):
  - Extended `generic_first_newer_differing_usage_settles_two_linked_rows_both_orders_once` to a
    130-micro limit and asserted persisted reservations, remaining project/day budget and denied
    competing positive-cost admission after generic delivery, between keyed settlements (including
    B having spent 70 while A still holds its 60 estimate) and after duplicate deliveries; final
    ledger totals/events/audits and consumed reservation links stay exact once.
  - `cargo test -p atrium-server --test at_s02_ai_budget -- --test-threads=4` -> 38 passed
  - `cargo test -p atrium-server --test at_s02_worker_server_e2e --test p9_09_design_generation`
    `--test at_s16_environments_migration --test p3_04_migrations -- --test-threads=4`
    -> 37 + 28 + 2 + 3 passed
  - `cargo fmt --all -- --check` -> clean
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean
- Worker runtime unit regressions (26 `stream_usage` tests passed), including
  `stream_usage_dedupes_same_json_event_id_with_and_without_identity_in_both_orders`,
  `stream_usage_combines_shared_message_cumulative_updates_and_event_id_aliases`,
  `stream_usage_combines_shared_message_cumulative_updates_and_all_event_id_aliases`,
  `stream_usage_combines_legacy_shared_message_updates_and_event_id_aliases` and
  `stream_usage_complementary_and_missing_counters_across_identity_changing_replays`
- Desktop (`apps/desktop`, Node 24.15.0, after building linked `packages/tokens`,
  `packages/ui` and `packages/annotations`):
  - 9 Hub Vitest files (`at_s02_budget_status`, `p6_03_hub_*`, `p9_hub_roster_header`) -> 70 passed
  - full `npx vitest run --maxWorkers=2` -> 50 files / 408 tests passed
  - `npm run typecheck` -> clean

- Attempt 69 against the isolated PostgreSQL 17.12 server (`TEST_DATABASE_URL=...`, zero skipped
  fixtures/ignored tests, no paid calls):
  - Fixed exact-run versus unbound reservation selection (PostgreSQL `DESC NULLS FIRST` made
    unbound rows win over exact-run rows) and included eligible unbound rows in conservative
    provisional ambiguity accounting.
  - Allowed cancellation/expiry release of ambiguously provisional consumed reservations while
    preserving released status/reason/timestamp through keyed reassignment and late settlement.
  - Added `generic_delivery_prefers_exact_run_over_unbound_reservation_once` and
    `cancellation_between_generic_delivery_and_keyed_reassignment_settles_once` real-PostgreSQL
    regressions.
  - `cargo test -p atrium-server --test at_s02_ai_budget --test at_s02_worker_server_e2e -- --test-threads=4`
    -> 41 + 37 passed
  - `cargo test -p atrium-server --test p9_09_design_generation -- --test-threads=4` -> 28 passed
  - `cargo fmt --all -- --check` -> clean
  - `cargo clippy -p atrium-server --all-targets -- -D warnings` -> clean

The supervisor runs `cargo test --workspace --all-targets` as the final verify gate.
