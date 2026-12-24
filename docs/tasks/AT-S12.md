# AT-S12 — Agent model source and model unavailability warning

Integration base: `0182c91`. Includes the cancellation correction from `e8e914b`.

## Scope

- Show the effective model, variant and inheritance source (`agent`, `team_role`, `project_role`,
  `global_default`, `worker_default`) for agents in the compact Hub roster and agent/role settings.
- Keep the model configured for future work distinct from the model recorded on a current run.
- When the claiming worker does not offer the task-role or independent-reviewer model, pause only
  that queued work (no model switch, no attempt spent, no run created), let other available tasks
  continue, and notify managers/admins with the role name and worker name.
- Recover safely after model configuration or worker catalog remediation; include EN/CS
  localization and reviewer evidence.

## Implementation

- Migration `crates/atrium-server/migrations/0079_model_availability_and_run_models.sql` adds
  nullable run model snapshot columns (`agent_model`, `agent_model_source`, `reviewer_model`,
  `reviewer_model_source`) and `model_availability_pauses` (active/resolved lifecycle, unique active
  key, project/task/worker indexes). Migration
  `crates/atrium-server/migrations/0080_model_snapshot_and_pause_scope.sql` adds the resolved
  agent/team scope columns (`runs.agent_team_id`, `runs.reviewer_agent_id`,
  `runs.reviewer_team_id`, `model_availability_pauses.agent_id`, `model_availability_pauses.team_id`)
  so snapshots and warnings attribute only to the deterministic resolved agent/team when two teams
  share a role key or a task has no explicit team. Both migrations are idempotent. Migration 0037 already owns `runs.agent_id` and `temporary_agent_id`.
- Contracts `crates/atrium-contracts`:
  - `OpencodeCapability.models: Option<Vec<String>>` (validated `provider/id[#variant]`, optional
    for legacy workers; omitted means unknown, explicit list bounds offered models).
  - `RunView` additive run model snapshot fields plus resolved scope fields (`agent_team_id`, `reviewer_agent_id`, `reviewer_team_id`); existing typed `RunView.agent_id` and `TaskView.team_id` remain unchanged; `ModelAvailabilityPauseView` additive optional `team_id` and `agent_id`.
  - `ModelAvailabilityReason`, `ModelAvailabilityStatus`, `ModelAvailabilityPauseView`,
    `ModelAvailabilityView`; OpenAPI includes the project availability route. Regenerate `docs/api/` and `schemas/mcp-tools.json` during final integration.
- Server `crates/atrium-server/src/model_defaults/availability.rs` persists/refreshes pauses,
  creates idempotent `system` notifications for active global owner/admin and project manager
  accounts naming role and worker, localizes each notification from the recipient's
  `account_preferences.preferences.locale` (`en` default, `cs` Czech template), emits
  `model.availability.paused`/`resolved` audit rows, and lists pauses via
  `GET /api/v1/projects/{project_id}/model-availability` (`include_resolved=true` optional).
  Missing reviewer configuration records `required_model = NULL` and `reviewer_model = NULL`
  (never the task-role agent snapshot) in both the pause row/API and audit metadata. Task-scoped
  run listing (`GET /api/v1/tasks/{id}/runs`) selects the shared `RUN_COLUMNS` so persisted run
  snapshots are returned consistently with project run endpoints. Claimed payload building also
  treats source-only snapshots (e.g. `worker_default`) as recorded snapshots instead of
  re-resolving current configuration. Existing AT-S04 notification and AT-S09/S10 inheritance
  scope is reused rather than duplicated.
- Queue claim (`queue/service.rs`) resolves the deterministic agent/team scope and both
  task-role and reviewer effective selections before claiming an attempt or creating a run;
  the permanent agent comes from the queue capacity allocation. Temporary agents inherit role settings. Review excludes the allocated agent. The run insert records `dispatched_model` together with both model snapshots. Missing
  prescribed configuration and a worker whose advertised catalog lacks a required model both
  record a pause/warning with the resolved team/agent scope and skip only that command for the
  current claim call so other available tasks (including in another project) continue; when only
  paused work remains the claim returns `204`. A compatible claim resolves active pauses
  transactionally. Claimed payload building uses the persisted run snapshot so concurrent config
  changes cannot alter an in-flight run.
- Desktop attribution (`model-display.tsx`, `ProjectRosterPanel.tsx`, `RolesAgentsTab.tsx`) matches
  current-run snapshots and per-agent pause badges to the recorded resolved agent id/team scope,
  falling back to task team/key only for legacy rows without scope; busy-run badges are scoped the
  same way so identical role keys in another team do not inherit another agent's run or warning.
- Worker `atrium-worker` reads optional `ATRIUM_WORKER_OPENCODE_MODELS` (strict validation, no
  secret echoing) and advertises the catalog in registration capabilities.
- Team-scoped credentials see an availability warning only when both the task's current team and
  the recorded model scope are permitted. This also applies to resolved warnings.
- For an approved AT-S05 retry the implementation snapshot records the exact target and the
  `escalation` source. The claiming worker must advertise that target and the selected reviewer.
  A missing reviewer leaves the attempt, retry and budget reservation untouched.
- Desktop Hub `ProjectRosterPanel.tsx`, `settings/RolesAgentsTab.tsx`, shared
  `model-display.tsx`, wire types/API fake, and EN/CS Hub catalogs display effective
  model/variant/source, role-specific current-run model snapshots (task-role agent model and
  independent reviewer model on their respective roles in both the compact roster and
  role/agent settings), inheritance hints and localized role/worker warnings; refresh clears
  warnings after recovery.

## Integrated verification

Run from the isolated worktree using `bash ../manual-local.sh env CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 cargo test --locked ...`. The wrapper restricts PostgreSQL to local port 55435. Each database test creates its own migrated test database.

- `at_s03_role_model_instructions`: compare the HTTP command with the committed run for both phases, including the temporary desk, competing active agents, team-specific instructions, worker default and `dispatched_model`.
- `at_s12_model_availability_http`: exercise the EN/CS inbox, persisted audit, per-worker deduplication, unavailable models, missing prescribed configuration, task and command cancellation, recovery, team attribution and migration replay. `model_edit_between_claim_and_prompt_keeps_both_dispatch_snapshots` uses an isolated PostgreSQL trigger to edit both agents immediately after the run insert. The command must retain the original models and the roster must show the new selections for future work.
- `at_s10_model_inheritance_http`: run the claimed payload through the worker's fake runtime, including independent review after a settings change. No external model is invoked.
- `p2_02_worker_runtime`: inspect the HTTP registration sent by the worker configured with `ATRIUM_WORKER_OPENCODE_MODELS`. A bare reference offers all variants; an entry containing `#variant` only offers that variant. An omitted catalog remains unknown for older workers. An explicit empty catalog offers no prescribed models.

### Local Windows results (integration on 0182c91)

| Package | Tests passed | Coverage |
| --- | ---: | --- |
| `atrium-server` | 135 | AT-S12 (9), AT-S03/09/10 (6 each), P9-11 (6), P9-13 (5), upgrade (3), AT-S02 AI budget (42), AT-S02 worker/server filtered to `review` (3), P2-01 queue (10), P2-02 worker DB (10), P2-06 review (3), P3-01 worker HTTP (3), P3-02 gate (13), P9-05 project runs, teams and capacity (8), P9-09 run evidence (2) |
| `atrium-worker` | 45 | AT-S03 model runtime, P2-02 config and worker runtime |
| `atrium-contracts` | 78 | Library, auth and resources, worker protocol including heartbeat catalog validation |

These are targeted test results. Separate schema freshness checks in `schema_export` and
`p3_07_mcp` failed. After normalizing CRLF for comparison, `docs/api/events.schema.json`,
`docs/api/openapi.json`, `docs/api/worker-protocol.v1.schema.json` and `schemas/mcp-tools.json`
differ from the export. Regenerate the shared artifacts after combining branches. The other
three API exports match after newline normalization. The workspace formatting check also
reports existing differences in the integration snapshot. No shared generated files or
previous migrations were changed here.

### Manual recovery after cancellation

`cancelled_model_pause_requeues_on_same_worker_with_independent_reviewer` exercises HTTP
claim (`204`), cancellation of the queued command through `QueueService::cancel_command`,
HTTP `POST /tasks/{id}/queue`, an agent model correction and a claim by the same worker.
The service call is necessary because HTTP task cancellation is terminal and this version
has no command-only cancellation route. The replacement has a new command ID; a successful
claim can only resolve pauses for that new ID. The original pause must therefore close in
the cancellation transaction. The test checks the original ID in resolved history and SQL,
the cancelling account in the audit, zero attempts/runs before recovery and exactly one
afterwards, plus separate Milo and Vera model, variant, source and agent snapshots.

`cancelled_task_closes_missing_reviewer_pause_over_http` separately exercises the terminal
`POST /tasks/{id}/cancel` path with an unavailable reviewer. The task stays cancelled with
zero attempts and runs; the warning moves to resolved history. Historical inbox notifications
are retained.
