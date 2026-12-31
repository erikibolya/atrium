# Atrium self-hosting: parity burn-in and fallback (P8-04)

**Open, owner-gated.** [BLOCKERS §2 and §9](../tasks/BLOCKERS.md) records historical worker
activity (25 completed tasks, 26 successful runs in the December snapshot). The older
[WSL smoke sheet](../../deploy/wsl/SMOKE_EVIDENCE.md) and [cutover matrix](../cutover/CUTOVER.md)
describe evidence still outstanding. Activity alone establishes neither distinct merges nor
systemd smoke, acceptance, recovery or approval. No operational results are recorded here.

## Review existing evidence offline

Use Node 24 from the repository root. Supply **only** the scrubbed JSON projection below via
stdin. Keep the input and supporting records in restricted storage outside the checkout.
Use a private shell without tracing. Never paste credentials, paths, URLs, diffs, prompts,
free text, raw API responses or media into the checklist. The checker reads no other evidence,
contacts no services, runs no commands and writes no files.

```sh
node scripts/dogfood/check.mjs < "$SCRUBBED_CHECKLIST"
node --test scripts/dogfood/check.test.mjs
```

For a list of missing sections from scratch, pipe `printf '{}\n'` to the checker (exit 1).
Tests build synthetic data in memory; never use it as operational evidence.

| Result | Operator action |
|---|---|
| 2, invalid input | Check encoding, size, duplicate keys and format privately. No parser text or input is echoed. |
| 1, JSON with `unresolved` | Inspect each fixed field name or zero-based task/run position. Keep the fallback. Missing, negative and unverified evidence stays open. |
| 0, empty `unresolved` | All required fields and cross-checks passed. A human must still retrieve each referenced record, compare its SHA-256, review provenance, time, scope and outcome, and independently confirm owner authority. |

`automatic` covers task checks, thresholds and **presence/format** of operational references.
`switch_checklist_complete` adds references to the owner's criteria and process-switch decisions.
`retirement.*` gaps can remain after a process switch and still cause exit 1. No exit code
authorizes a change. The tool cannot authenticate a decision, detect omitted history against a
live inventory, verify commit ancestry or confirm the contents of a digest. A missing original,
changed head, new incident, contradictory record or stale approval invalidates the affected
checks; clear the references and re-review. Keep a dated, signed decision with the exact
reviewed project, window, inventory, dev head, evidence digests, exceptions and disposition.

## Owner preparation and proposed criteria

1. Agree on a UTC window, Atrium project, complete cohort of development tasks, parity cases,
   resource ceilings, incident contact and rollback triggers before starting. Compare with
   [P8-04](../tasks/P8.md#p8-04-dogfooding-rollout) and the [cutover checklist](../cutover/CUTOVER.md).
   Default: **10 distinct merged tasks**, including **two distinct progressing retry tasks**,
   green `dev` CI and security gates, no unresolved P0/P1, tested backup, restore and fallback.
   This proposed v1 checklist also requires zero open burn-in blockers of any priority, a
   confirmed visual delivery with separate human review, finite task budgets, and two different
   rejection signatures followed by retry and success on each progressing task. These are
   conservative evidence requirements. Record owner changes and version the checker and tests
   before using different criteria. Never omit failed, blocked or cancelled deliveries.
2. Verify P2–P7 capabilities in the selected environment. The server owns Postgres 17, queue,
   leases, audit and artifact metadata/store. Its deterministic supervisor dispatches to scoped
   Linux/WSL workers using real OpenCode. A worker never gets control-plane DB credentials.
   Use a native Linux filesystem (avoid WSL mounted Windows drives), isolated worktree roots,
   project-local Rust and Node 24, sandboxed adapters with Chromium cache and approved .NET SDK
   as needed. Review [toolchains §7](../TOOLCHAIN.md), [WSL units and environment samples](../../deploy/wsl/README.md),
   [smoke procedure](../../deploy/wsl/SMOKE_RUNBOOK.md) and [worker image limits](../../deploy/worker/README.md).
   Record actual versions, deployment mode and missing capabilities. Container evidence cannot
   certify a systemd drill. Fake runtime tests cannot qualify.
3. Configure the Atrium project with `dev` as base, a bounded verify command for each touched
   stack (Rust fmt/clippy/tests, affected package tests/builds and isolated fixtures per
   [TESTING](../TESTING.md)), timeouts, max attempts, cost/token limits, concurrency,
   artifact quota and retention. Record values and revisions privately. Confirm the effective
   team/role roster, approved guidance and [independent acceptance probes](goal-acceptance.md).
   Verify canary writes stay within approved worktree/cache/artifact roots; compare before/after
   host settings, registry, Event Log, PATH and WSL config. Missing observation blocks signoff.
4. Owner issues separate least-privilege worker credentials and project-scoped read-only PATs
   for evidence readers. Keep each secret in a `0600` file outside repositories, restrict the
   directory, isolate verifier credentials, rotate by testing replacement then revoking old
   access, and revoke immediately on suspected exposure. Preserve only redacted audit evidence.
   Host, service, network, container or live restore changes require separate owner approval.

## Exercise and compare

With owner authorization, record pre-existing loop states and revisions. Use audited Ops project
loop resume for the approved window. Queue a small canary, inspect Hub, run events, notifications,
Ops health, storage, worker leases and ledger before widening. Each run gets one worktree;
sync clean branches only, preserve dirty/conflicted trees. Review verify, reviewer findings,
policy and any required human approval before integration to `dev` through the approved workflow.
Confirm actual Git inclusion and CI for the recorded head. Never force-push or target `main`.

For each `checks` key below retain a dated scrubbed record of expected legacy behavior, observed
v2 outcome, source IDs, commit/revision, reviewer and deviations. Use isolated owner-approved
drills for unsafe failure cases. Keep ancillary drills and non-merging work separate from the
predeclared delivery cohort. Record unresolved deviations as blockers.

| Required keys | Evidence to examine |
|---|---|
| `scope_and_inventory`, `profile_and_toolchains`, `supervisor_opencode`, `worktree_canary` | Complete task and run inventory including retries, worker/loop events and actual routing, setup and containment checks above. |
| `retry_events`, `repeated_failure_gate`, `infra_accounting`, `budget_enforcement` | Changed signature returns to Ready; repeated failure without progress splits/blocks. Infrastructure leaves charged attempts and repetition gate unchanged. Reconcile all ledger entries, task/project/daily limits, waits, resets and authorized boosts; no unknown spend. |
| `knowledge_lifecycle`, `audit`, `design_human_only`, `brief` | Proposed guidance absent from prompts until approved; trusted curator limited to allowed stable docs. Read-only audit and remediation, human-only Design with no automerge, Brief revision/approval and explicit conversion to Backlog. Record owner-reviewed availability for optional Brief coverage; never claim an unavailable exercise passed. |
| `ops_and_board`, `parity_review`, `blocker_register` | Compare desktop state, alerts, actions and events with server outcomes. Record completion, blocked and failed counts, charged attempts vs retries, queue latency, costs, merges, and throughput where available. Link each defect to a normal task, failing-before/passing-after regression, reviewed fix, CI and rerun. An empty register also needs evidence. |
| `dev_ci`, `security`, `secret_permissions`, `redaction`, `lockfiles`, `dependency_audits` | Same-head CI, security checks, credential modes and rotation, secret scans of logs/events/prompts/artifacts, lockfile consistency and dependency audits. |
| `backup_verified`, `restore_drill`, `pause_drain_resume`, `fallback_drill`, `legacy_read_only` | Verified DB and artifact recovery, actual drill records and unchanged legacy access, as below. |

## Stop, recover and decide

On unexplained spend, a stalled gate, lost evidence, unsafe writes, data divergence or a
security incident, freeze intake, notify the owner and preserve the incident timeline.
Use Ops project loop pause/drain and verify state. Pause alone permits post-merge delivery.
For maintenance follow [backup and recovery §4](backup-restore.md): deploy drain start/wait,
require active and drained without timeout, inspect leases, worker drain heartbeats and remote
PR/deploy transactions. Stop on timeout. Quiesce writers before backup, verify database and
artifact hashes/counts, then exercise restore to isolated clean targets. A skipped drill fails.

During fallback direct users to owner-approved **read-only** AgentAtrium/Redline references;
preserve v2 queues, worktrees, audit records, artifacts and backups. Record pending work in an
owner-controlled incident ledger and reconcile IDs before replay to avoid duplicate writes.
Only the owner can restore an old process or authorize live recovery, with a verified rollback
backup and clean targets. After health, migrations and worker readiness pass, obtain approval,
resume deploy drain and only previously active loops, then verify one smoke delivery, audit and
queue continuity. Record discrepancies and repeat after fixes.

Keep fallback through observation. The owner separately decides whether to route development
through v2 and whether to retire fallback. Require P8-03 verified import/export counts, hashes,
ACLs and redaction, dependency removal, legacy secret scan and P8-05 explicit approval before
archival. Follow [CUTOVER](../cutover/CUTOVER.md) for all remaining signing, release and archive
gates. Never alter legacy sources during burn-in.

## Checklist v1: exact input fields

This is a proposed manual projection, not a server export. Use existing scrubbed records from
[contracts](../../crates/atrium-contracts/src/) and the supporting register. Preserve actual
IDs and values. Keep missing records absent; use `null` for unresolved digest references.
Only enter a digest after the underlying result passed or the indicated owner decision was
affirmative. A digest is lowercase SHA-256 hex of the retained scrubbed record. Do not hash
credentials. All IDs are lowercase UUIDv7, commits full lowercase 40-hex Git IDs. Times are UTC
epoch milliseconds, durations milliseconds, numbers nonnegative safe integers. Use JSON
objects with exactly the listed keys; no duplicate keys, escapes, free-form strings or
noncanonical numbers. Limit 512 KiB, depth 12, 1–100 tasks and 1–64 runs per task.

- Root: `version` (1), `project_id`, `start_ms`, `end_ms` (inclusive finish window),
  `dev_commit`, `task_count` (independent inventory count), `open_blockers` (count), `tasks`
  (array), `checks` (object mapping every table key to a digest), `owner` (digest keys
  `criteria`, `switch`), `retirement` (digest keys `legacy_import_verified`, `archive_scan`,
  `no_runtime_dependency`, `owner_archive`).
- Task (`tasks.rs` `TaskView`): `id`, `project_id`, `kind` (`implementation` or `visual_task`),
  `status` (requires `done`), `role_key` (effective canonical role from routing evidence:
  programmer, designer, qa, reviewer or orchestrator), `attempts_used`, `max_attempts`,
  `queue_ms` (first Ready to first claim), `merge_policy` (`human_approval` or `full_autonomy`
  at decision), `acceptance_sha256` (digest of the acceptance record including independent
  observations for the governing goal and relevant commit), `budget`, `runs`, and only for
  visual tasks `proof`. A merged but blocked goal must remain an open blocker.
- `budget` (`budgets.rs` `BudgetGateView` joined to `TaskBudgetLimitView` for this task):
  `decision` (requires `allow`), `task_spent_micros`, `task_spent_tokens`, `limit_micros`,
  `limit_tokens` (one limit may be null), `unknown_cost_entries`, `unknown_token_entries`
  (both zero). Use reconciled totals including retries.
- `runs` in finish order (`runs.rs` `RunDetailView`): each has `id`, `task_id`, `project_id`,
  `worker_id`, `status`, `finished_ms` (from `finished_at`). Earlier runs require `failed`
  and `failure_class` (`infrastructure`, `task_attributable`, `configuration` or
  `review_rejection`). Only the last class adds `rejection` with `feedback_signature`
  (original SHA-256 fingerprint) and `returned_ready` (true, verified from transition events).
  Other histories require manual investigation and remain unresolved.
- Final run requires `succeeded`, `base_branch` (`dev`), distinct `merge_commit`, `verify`
  (`passed`: true, `exit_code`: 0, `timed_out`: false), `review` (`awaiting_human`: false,
  `reviewer_verdict`: `approve`, `latest_decision`). Decision (`reviews.rs`): `id`, `task_id`,
  `run_id`, `verdict` (`approve`), `source` (`human` with `actor_account_id`, or
  `reviewer_agent` with `actor_account_id` explicitly null for nonvisual full autonomy).
  Independently confirm the server policy allowed the merge.
- `proof` joins `VisualRound`, `ProofArtifactView` and `VisualConfirmationView` by the actual
  round: `kind` (`proof`), `round_id`, `run_id`, `task_id`, `project_id`, `artifact_id`,
  `available` (true), `actor_account_id`, `acknowledgement_only` (true). The acknowledgement
  never substitutes for the separate human review decision.

`metrics.done` counts reported task states; `merged` counts locally valid delivery rows.
`failed` counts failed runs, `retries` counts additional runs regardless of charge, and
`progressing` counts qualifying distinct tasks. Treat metrics from incomplete input as
diagnostic only. Never infer a successful rollout from a synthetic test or a count.
