# AT-S05 — Optional bounded escalation to a stronger approved model

## Scope

Atrium repository only. No deployment, live data or configuration changes. Default behavior remains
escalation disabled.

## Behavior

- A failed process can emit a long prefix of successful test output before the error.
  Require a failure diagnostic in the available text before deriving a verification
  hypothesis. Runner progress, test names, pass/fail counters and a truncation marker
  alone leave the escalation available. The next actionable error can still qualify.
- Project policy lives in `projects.settings.escalation`:

  ```json
  {
    "escalation": {
      "enabled": false,
      "model": "anthropic/claude-opus-4",
      "approved_models": ["anthropic/claude-opus-4"],
      "estimated_cost_micros": 500000
    }
  }
  ```

  A missing block or `enabled: false` keeps the normal model/retry policy unchanged. Malformed
  settings fail closed to disabled.
- After a task-attributable (substantive) failure, escalation is allowed only when:
  - existing attempt/review limits still permit a retry;
  - the failure produced a substantive new hypothesis (derived from substantive output of a
    genuinely failed verification separately from the review feedback fingerprint and generic
    worker error messages) not seen in the persisted hypothesis history; empty verification output,
    synthetic exit-code diagnostics, summaries, generic worker failures, progress-only output
    (including truncated progress-only output carrying a truncation marker, cargo/libtest test
    progress lines cut inside the test name or status suffix with either worker or redaction
    markers, ignored test lines with reasons, and long-running test notices, including truncated
    variants), mismatched
    verification commands and successful verification output accompanying an unrelated failure skip
    escalation with `hypothesis_missing` (a substantive diagnostic followed by a truncation marker
    remains eligible); repeated diagnostics with volatile
    timestamps/pids/attempts/durations normalize to the same hypothesis and skip with
    `hypothesis_repeated`;
  - the target model is configured, present in `approved_models`, distinct from the current
    implementation model resolved for the task (worker-reported model or agent/team/project/global
    inheritance; an approved target identical to the current model skips as `model_unavailable`
    without consuming the single transition) and independently advertised as
    available by at least one active worker eligible for that project
    (`workers.capabilities.opencode.models` configured on the worker through
    `ATRIUM_WORKER_OPENCODE_MODELS`, bound through a live `agent_tokens.worker_id` / project
    allowlist with claim scope); project approval alone never implies availability and a worker
    bound only to another project never counts. Escalation targets and approved models plus worker
    model advertisements use the credential-safe model validator and reject malformed or
    credential-bearing references fail-closed without echoing secrets;
  - execution capacity is available on an active project-eligible worker that advertises the target
    model. Both the failure and dispatch transactions use the queue's configured heartbeat
    threshold and lease TTL. An inflated legacy expiry cannot keep a slot busy after the last
    renewal plus one TTL, even before recovery runs;
  - a positive `estimated_cost_micros` is configured and remaining project/daily/task budget
    (including the failed run's reported usage) covers it. Zero or omitted estimates fail closed
    with `budget_insufficient` instead of bypassing the budget guard, and an omitted target
    `model` never falls back to `approved_models` or a worker default model.
- At most one escalation transition per task is persisted in `task_escalations` (`task_id` unique),
  so restarts, retries and concurrent completions cannot escalate twice. The transition is consumed
  exactly once by the next claimed run (`escalated_run_id` set only while it is null); later
  attempts return to the normal model.
- Before a pending escalation is dispatched, the claim transaction revalidates it: the policy must
  still be enabled and approve the target model, a project-eligible worker must still advertise the
  model with free capacity, and remaining budget must still cover the estimate after any
  intervening spend. If revalidation fails, the row is marked consumed-but-not-applied with
  `invalidated_at` / `invalidation_reason` (`0076_escalation_revalidation.sql`), a
  `run.escalation_skipped` event with `phase: dispatch_revalidation` is appended to the triggering
  run and the durable row still prevents a second escalation. The normal model may proceed
  only when its own reservation passes the current gate.
- Infrastructure failures (including timed-out verification with substantive partial output,
  which stays on the refunded infrastructure retry budget), configuration failures and review
  rejections never escalate; failed verification evidence attached to a non-verification task
  failure is not a valid hypothesis source and fails closed with `hypothesis_missing`; repeated
  feedback still goes through the existing review-feedback split/block gate.
- The escalation reason, failure reason, new hypothesis, stronger model and estimated cost are
  written to the triggering run and copied to the next escalated run; actual usage stays visible in
  the existing run usage/spend ledger fields. `run.escalated` / `run.escalation_skipped` events and
  `run.escalation_recorded` audit rows are appended in the same transaction.
- The stronger model is passed to the worker in `RunTaskTask.model` and used only for the agent
  session; the reviewer session remains independent.

## Integration with the queue and AT-S02

- The pending transition belongs to the queued command and task revision produced by the
  rejection gate. Replacing the command or editing the task invalidates the transition. A later
  manual retry cannot reuse the approval. The ledger remains unique per task.
- Routing checks the same task, team role and reviewer capability requirements as ordinary
  dispatch. A single live claim token must cover the project and any team restriction. Capacity
  is evaluated per worker, including its override and current leases. A heartbeat reaching
  the configured offline threshold makes the worker ineligible, even during claim preparation.
- AT-S02 settles the failed attempt before admitting the retry. Under the project lock, dispatch
  raises that retry's whole-run reservation to the maximum of its existing amount and the recorded
  and current policy estimates. It retains the reservation's token estimate, expiry and run binding.
  The estimate never becomes a second spend entry. An exhausted token limit prevents escalation.
- When a claim or supervisor tick cancels an unfunded retry, the same transaction retires the
  override for that exact command with `budget_insufficient`. Project limits leave the task
  waiting, task limits block it and an expired reservation requires fresh admission. None of
  these cases creates a run or spends another task attempt. A later funded command uses the
  normal model. A temporary lock defers cancellation without discarding the override.
- The implementation keeps the assigned desk, team, instructions and role. A temporary desk uses
  its inherited role for the comparison. The worker receives the override with source `escalation`;
  the server records the same `dispatched_model`. Review selection and correction limits are unchanged.
- A changed estimate produces `run.escalation_revalidated`. Skips, invalidations and revised estimates
  advance the trigger run revision and carry it on the event so realtime clients can reconcile history.

## Regression coverage

- `atrium-core/tests/escalation.rs`: policy, novelty, substantive diagnostics, credential safety,
  fallback conditions and bounded cost estimates.
- `atrium-server/tests/at_s05_escalation_db.rs`: PostgreSQL retry lifecycle, restart, A/B/A history,
  rejection, infrastructure, unavailable models, routing changes, policy revocation and concurrent
  budget claims, run-scoped reservation and revision events. `intervening_token_exhaustion_invalidates_pending_escalation_before_dispatch`
  covers a funded normal retry at the exact limit. `unfunded_retry_invalidates_its_escalation_before_fresh_admission`
  checks both admission paths, a task cap, expiry, a single skip event and the restored claim.
- `atrium-server/tests/at_s03_role_model_instructions.rs`: HTTP worker registration, claim and run
  detail with the selected desk, independent reviewer and persisted dispatch model.
- `atrium-contracts/tests/worker_protocol.rs`, `atrium-worker/tests/p2_02_config.rs` and
  `atrium-worker/tests/p2_06_worker_run_task.rs`: model advertisements and implementation-only override.
- `apps/desktop/tests/at_s05_escalation_ui.test.tsx`: trigger, applied and skipped escalation notices.
