# AT-S10 — Unified model inheritance for agents, teams, projects and independent review

Status: implemented and verified against a real PostgreSQL 17.12 test cluster (non-skipped) plus
focused contract, server and worker checks. The real-PostgreSQL HTTP tests use the shared
isolated-database fixture and fail when a configured database is unavailable.

## Scope

Provide one deterministic effective-model selection shared by orchestration, implementation, QA
and independent review:

`agent override -> team role override -> project role override -> global role default`

- `agent_instances.model` is the explicit per-agent override.
- A team-scoped role (`roles.team_id` matching the agent/task team) is the team role layer.
- The project-wide canonical/custom role (`roles.team_id IS NULL`) is the project role layer.
- `instance_role_model_defaults` is the global per-role default.
- Only when no layer is configured (normally custom roles) is the result `worker_default`, allowing
  the worker runtime's own configured default model.
- A configured but blank/malformed stored model or a missing global default for a canonical role
  fails closed (`409 conflict`) instead of silently falling back to another model or the worker
  default.
- Role/agent read models return `effective_model` (full reference), `effective_model_name`,
  `effective_variant` / `effective_model_variant`, and `effective_model_source` /
  `effective_source` (`agent`, `team_role`, `project_role`, `global_default`, `worker_default`).
- Role/agent write APIs accept either a full `provider/id#variant` reference or separate `model`
  and `variant` fields, validate them strictly, reject blank/whitespace-only role or agent
  `model` writes with `422 validation_failed` while preserving existing overrides and
  `reviewer_model`, and allow explicit `model: null` (only) to clear an exception.
- `run_task` worker payloads resolve both `agent_model` and `reviewer_model` through the same
  hierarchy using the task team and the role's deterministic agent in that team. Changes apply to
  subsequent runs; an already claimed/running payload keeps its resolved model snapshot.
- `RunTaskPayload` validation rejects malformed/blank prescribed model references; the worker
  client never turns a blank explicit model request into a silent worker/config-default fallback.

## Implementation

- Migration `crates/atrium-server/migrations/0051_role_model_inheritance.sql` replaces the single
  `(project_id, key)` role constraint with partial unique indexes: shared roles unique by
  `(project_id, key) WHERE team_id IS NULL`, team roles unique by
  `(project_id, team_id, key) WHERE team_id IS NOT NULL`. A team role override can therefore
  coexist with the project role definition of the same key; existing explicit role/agent model
  exceptions are untouched and the migration is idempotent. It also recreates
  `ensure_project_default_team()` so the new-project trigger targets the partial shared-role index
  (`ON CONFLICT (project_id, key) WHERE team_id IS NULL`) instead of the dropped full constraint.
- Contracts `crates/atrium-contracts/src/model_defaults.rs`: new `ModelSelectionSource`,
  `EffectiveModel`, `parse_model_reference`, `format_model_reference` and pure
  `resolve_effective_model` helper plus unit tests for all layers, clearing, worker-default and
  fail-closed missing/invalid cases.
- Server `crates/atrium-server/src/model_defaults/service.rs`: database-backed layer resolution
  for role read models, agent read models and `run_task` payloads (`resolve_task_model_in`
  deterministically selects the active agent for role/team, preferring an explicit agent override
  then system-managed/desk order).
- Server handlers `projects/handlers_roles.rs` and `projects/handlers_agents.rs` expose the
  additive effective model/variant/source fields and validate/accept optional `variant` on
  create/update alongside existing `model` references.
- Agent create/update `role_key` resolution uses the effective team (requested team, then current
  agent team, then the project default team) and prefers a role scoped to that team, then the
  shared project role, then another team's role for explicit `/team_id` mismatch reporting.
  Updates detect a changed persisted role id when moving between teams that define the same custom
  role key, so identical keys in two teams bind and persist independently.
- Worker client `crates/atrium-worker/src/opencode/client.rs` keeps a non-empty prescribed model
  authoritative (a blank explicit reference now fails configuration instead of being filtered into
  the worker/config default).

## Acceptance mapping

`crates/atrium-server/tests/at_s10_model_inheritance_http.rs` creates two isolated real-PostgreSQL
projects named **Atria** and **ORCHID** and covers:

1. `two_isolated_projects_resolve_all_layers_and_clear_exceptions` — all four layers in order,
   ORCHID reviewer with no exception inherits `openai/gpt-6.3-astra#high` (Astra High), programmer
   and QA inherit `deepseek/deepseek-flash` (Flash), cross-project isolation, team role override
   with the same canonical key coexisting with the project role, clearing agent/team/project
   exceptions falls through to the next layer, and final persisted models are NULL.
2. `global_change_keeps_exceptions_and_new_runs_use_new_models_while_running_stays_stable` —
   initial `reviewer_model` is Astra High; global `PUT` propagates to non-overridden roles/agents
   in both projects without modifying persisted agent/team/project exceptions; a subsequent run
   carries the new models and reviewer_model; a second global change leaves an already-claimed
   ongoing payload unchanged while the next run uses the new values. The test then executes both
   claimed payloads through the real worker executor (`AtriumExecutor` with a deterministic fake
   `OpenCode` runtime in `at_s10_worker_support`) and observes the independent reviewer session
   actually dispatched: the ongoing run reviews with `openai/gpt-7#max` (claimed snapshot) and the
   new run reviews with `openai/gpt-8#high`, while both agent sessions use the preserved
   `deepseek/milo-agent#low` exception.
3. `missing_or_invalid_prescribed_models_fail_without_silent_fallback` — invalid model/variant
   writes are `422 validation_failed` with no persisted change; a blank stored higher-layer model
   and a deleted canonical global default return `409 conflict` on read/claim instead of falling
   through to another model or the worker default.
4. `blank_or_whitespace_model_writes_are_rejected_preserving_overrides` — blank and
   whitespace-only `model` writes on role and agent PATCH and POST endpoints return
   `422 validation_failed` without persisting rows or changing existing project role/agent
   overrides, stored models or the `reviewer_model` of subsequently queued runs (Astra High /
   Flash / explicit reviewer and programmer overrides). Overrides clear and inheritance starts
   only after explicit `model: null`; Atria stays isolated.
5. `migration_0031_is_idempotent_and_keeps_explicit_exceptions` — re-applying migration 0031 twice
   preserves explicit role/agent models and allows a team-scoped role with the same canonical key.
6. `identical_custom_role_keys_in_two_teams_resolve_by_effective_team` — real-PostgreSQL
   regression for two teams defining the same custom role key with independent model overrides:
   creating and updating agents by `role_key` resolves the effective team's role, persists the
   exact team role id and team id, moves the persisted role id in both directions, and keeps each
   team's `effective_model` / `effective_model_source = team_role` independent.

Existing AT-S09 HTTP inheritance expectations were updated for the new top-priority reviewer agent
layer (an explicit Vera agent override now wins in `reviewer_model`, as required by the AT-S10
hierarchy).

## Verification evidence

Real PostgreSQL 17.12 test cluster created under the worker temp directory and used for:
```bash
export TEST_DATABASE_URL='postgres://atrium@127.0.0.1:55450/atrium_test'
export DATABASE_URL="$TEST_DATABASE_URL"
cargo test -p atrium-server --test at_s10_model_inheritance_http -- --nocapture
# running 6 tests ... test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;
# (no SKIP lines; all six real-PostgreSQL tests ran and passed)
```

Additional focused verification run in this worktree:
```bash
cargo test -p atrium-server --test at_s09_model_defaults_http --test at_s10_model_inheritance_http --test p9_02_teams_schedule_http -- --nocapture
# at_s09: 6 passed; 0 failed; at_s10: 6 passed; 0 failed; p9_02: 3 passed; 0 failed (real PostgreSQL)

cargo test -p atrium-server --test p1_04_db --test p9_10_designer_orchestrator_roster -- --nocapture
# p1_04_db: 7 passed; 0 failed; p9_10: 5 passed; 0 failed (real PostgreSQL)

cargo clippy -p atrium-server --all-targets -- -D warnings
# passed
```

`p9_10_designer_orchestrator_roster::legacy_role_id_only_system_orchestrator_is_immutable_with_conflict_responses_and_metadata`
now applies the additive 0030/0031 migrations after its manual 0029 upgrade so the live API's
model-default read model resolves against the current schema while preserving the legacy 0029 row
shape under test. The full workspace `cargo test --workspace --all-targets` verify command is run
by the supervisor after this run.
