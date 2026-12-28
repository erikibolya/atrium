# AT-S14 — Expired provider sign-in classified as configuration failure

Status: implemented; worker/core/server, real-PostgreSQL 17 lifecycle/evidence tests and desktop
tests/typecheck verified locally.

## Scope

OpenCode returns in-session agent failures such as `opencode_error_code=provider.auth` with
`This ChatGPT sign-in has expired or was revoked. Connect again.`. Previously these were mapped to
task-attributable `opencode_failed`, consuming a task attempt, creating a fake review rejection
with a repeated signature and eventually stopping the project loop via the task failure gate.

## Implementation

- `atrium-core::failure` recognizes provider-scoped auth/config agent codes (`provider.auth`,
  `ProviderAuthError`, `provider.unauthorized`, `invalid_api_key`, `provider.config`,
  `ProviderConfigError`) as `FailureReason::ConfigurationFailed` (class `Configuration`), including
  code-only failures with generic/empty messages. An explicit code always wins over text (for
  example `ProviderError` plus expired-sign-in text stays task-attributable). The only free-text
  fallback is exact whole-diagnostic equality (case-insensitive, trimmed) when no upstream code was
  supplied: the complete expired/revoked ChatGPT sign-in sentence and the three exact provider
  configuration diagnostics. Fragments (`sign-in has expired`, `sign-in was revoked`,
  `provider.config` in message text, prefixed messages), generic codes (`auth`, `config`,
  `forbidden`, `unauthorized`) and verify/feedback text never classify.
  `FailureClass::Configuration` is non-task-attributable, never consumes an agent attempt and is
  excluded from `RepeatedFailureGate`.
- Worker `OpenCodeError::AgentFailed` maps provider auth/config errors to configuration, emits
  `opencode_config_invalid` while retaining the upstream `opencode_error_code` (for example
  `provider.auth`) and `provider_auth_required` diagnostics. Code-less recognized provider
  diagnostics (exact expired sign-in or provider-config sentences with no upstream code) neither
  fabricate an upstream `opencode_error_code` nor lose structured classification: the worker emits
  the normalized `configuration_error_code` (`provider.auth` / `provider.config`) plus
  `provider_auth_required` for auth. Reviewer session failures keep `reviewer_config_failed` with
  the same structured diagnostics preserved. Ordinary provider errors whose code is generic remain
  task-attributable even if their text mentions expired sign-in.
- Server completion and error mapping inspect only structured worker diagnostics
  (`provider_auth_required=true` boolean, provider-scoped `opencode_error_code`, or the normalized
  `configuration_error_code` emitted for code-less diagnostics); free-text error/reviewer messages
  are never consulted, even on agent/reviewer error codes. Reviewer failures carrying structured
  provider-auth diagnostics are handled as provider-auth configuration blocks without fake review
  history or infrastructure spend; non-auth reviewer failures stay local.
- Run evidence read models (`GET /api/v1/runs/{id}`, `/evidence` and MCP `run_evidence_get`) expose
  additive `FailureSummaryView.provider_auth_required` populated from structured stored-result
  diagnostics or the structured `run.configuration_blocked` event, plus the bounded failure message.
  The field is `false` for text-only legacy messages.
- Configuration blocks refund the claimed agent attempt, keep `attempts_used` and
  `infra_attempts` unchanged, create no review decision/signature streak, and persist
  `needs_attention_reason=provider_auth_required` with re-login next-step evidence. Repeated
  global provider configuration/auth failures (threshold 3, including reviewer failures and
  `provider.config`) pause the project loop inside the same completion transaction, persist
  `pause_reason` (`provider_auth_required` or `configuration_failed`) and bounded `pause_detail`
  on `project_loops` (migration `0056_project_loop_configuration_pause.sql`), advance
  `consecutive_configuration_failures`, emit `loop.updated` with reason/next step and
  `loop.configuration_paused` audit, and prevent further claims until the loop is resumed.
  Project-local configuration failures (missing verify command, malformed reviewer output) and
  ordinary task/verify failures never increment the global gate. Successful runs reset the
  consecutive global configuration failure counter; resuming the loop clears pause metadata and
  counter. Additive `pause_reason`/`pause_detail` fields are exposed on `ProjectLoopView`,
  `OpsLoopItemView` and `LoopUpdatedPayload`.
- Hub task detail, board attention labels, run failure evidence and EN/CS catalogs render the
  provider-auth reason and a clear reconnect action ("Connect again", resume project loop, unblock
  task, no attempt consumed, no fake review rejection). Hub run-failure guidance uses only
  structured `provider_auth_required` / `attention_reason=provider_auth_required` fields on failure
  evidence or `run.configuration_blocked` events; freeform expired-sign-in text in a failure message
  is ignored and falls back to generic configuration guidance.

## Owner recovery on a worker

An opted-in worker maintains a dedicated OpenCode 2.5.1 ChatGPT login. It reports a
missing or rejected credential even when the queue is paused. The desktop also finds
existing `provider_auth_required` blocks by the failed role's dispatched model and worker.
The owner starts device authorization from the notification bell. Only that session can
read the short-lived code. A successful worker report clears the sign-in notice and
records a code-free audit event. Task and loop recovery remain explicit.

The worker must have reported in the last 40 seconds to start a request. The
request lasts up to ten minutes. Polling does not renew the owner's session.
Logging out, losing the owner role or reaching the session deadline stops the
exchange. The server serializes changes per worker, checks the active owner
session, registration and `worker:heartbeat` grant after any audit wait, and
publishes the new in-memory status only after commit. Other workers can
continue to report. A server restart discards pending codes.

The [test inventory](../TESTING.md#at-s14--worker-chatgpt-sign-in) covers the local
flow with a simulated issuer. Live acceptance requires the owner to authorize the
intended worker and check an independent review with the selected model.

## Tests

- Core: `tests/failure_and_attempts.rs` provider auth/config classification with code-only
  positive regressions and narrowed negatives (prefix/partial diagnostic fragments, `provider.config`
  substring, exact text paired with a generic `ProviderError` code, free text in verify/feedback
  never classify), non-task-attribution, attempt/streak exclusion and repeated-failure gate
  regressions.
- Worker: `tests/p2_05_opencode.rs` classification matrix (code-only `provider.auth`/`provider.config`
  and generic `ProviderError` negative cases, including exact expired-sign-in text with a generic
  code); `tests/p2_06_worker_run_task.rs` agent and reviewer executor regressions
  (`provider_auth_code_without_text_is_configuration_and_generic_code_stays_task_failure`,
  expired-sign-in diagnostics/classification, no verify/reviewer on agent failure,
  `codeless_provider_configuration_errors_in_agent_session_are_structured_configuration` and
  `codeless_provider_configuration_errors_in_reviewer_session_are_structured_configuration`
  covering code-less exact expired-sign-in and provider-config diagnostics in both sessions with
  normalized `configuration_error_code`, no fabricated upstream code and no verify/reviewer after
  agent failure).
- Server: unit tests in `src/runs/failure.rs` for structured-only diagnostics (code-only,
  boolean-only, code-less normalized `configuration_error_code`, negative free-text/message-only
  and non-boolean/generic-code cases) plus stored-result extraction; real-PostgreSQL regressions in
  `tests/p2_06_server_lifecycle.rs` covering code-only agent provider-auth, boolean-only reviewer
  provider-auth and code-only legacy `opencode_failed` structured reclassification (zero
  attempts/infra/review history/signature), repeated `provider.auth` and `provider.config` global
  pause with persisted counters/pause reasons/detail/event/audit, claim refusal while paused, resume
  clearing pause metadata/counter and allowing a claim, streak reset after a successful run,
  `codeless_provider_configuration_failures_pause_loop_without_attempts_or_review` proving three
  code-less recognized provider-auth failures (agent and reviewer) and three code-less provider
  config failures pause the loop with zero task/infrastructure attempts and zero review decisions,
  and negative cases (exact expired-sign-in text in verify output, agent errors and reviewer errors
  without structured diagnostics remains task-attributable/local with normal review history and
  attempt consumption, repeated missing-verify-command and ordinary local config failures do not
  trip the global gate);
  `tests/p2_07_runs_artifacts_db.rs` verifies run evidence exposes
  `failure.provider_auth_required=true` for structured code-only diagnostics and `false` for a
  text-only expired-sign-in message.
- Contracts/API: additive `FailureSummaryView.provider_auth_required`, schema export updated
  (`docs/api/openapi.json`) and contract round-trip tests updated.
- Desktop: `tests/p6_03_hub_task.test.tsx` provider-auth next-step/action rendering
  (`shows expired provider sign-in...`, structured-diagnostic-without-text positive regression,
  freeform-message negative regression); EN/CS catalog parity.

## Verification

Ran locally against real PostgreSQL 17 (focused suites; supervisor runs the full workspace verify):
- `cargo test -p atrium-core --test failure_and_attempts`
- `cargo test -p atrium-worker --test p2_05_opencode error_classification_uses_shared_core_rules`
  and `cargo test -p atrium-worker --test p2_06_worker_run_task` (including the code-less agent and
  reviewer session regressions)
- `cargo test -p atrium-contracts --test auth_and_resources --test schema_export`
- `cargo test -p atrium-server --lib provider_auth`
- Desktop (`apps/desktop`): `npm test -- tests/p6_03_hub_task.test.tsx tests/i18n.test.ts` (27
  passed) and `npm run typecheck` (clean), after building linked `packages/tokens`,
  `packages/annotations` and `packages/ui`.

### Real PostgreSQL 17 provider-auth/config lifecycle and run-evidence regressions

Executed against the isolated local PostgreSQL 17.12 server
(`TEST_DATABASE_URL=postgres://atrium@127.0.0.1:55432/postgres`; `show server_version` returned
`17.12 (Debian 17.12-1.pgdg12+1)`, `server_version_num=170012`). Every test creates and migrates
its own isolated `atrium_test_<uuid>` database through `support::db::migrated_test_db_or_skip`.

Commands run (each with `-- --exact --nocapture`; `cargo test -p atrium-server --test ...`):

- `--test p2_06_server_lifecycle provider_auth_configuration_failures_pause_loop_without_attempts_or_review`
  -> `test provider_auth_configuration_failures_pause_loop_without_attempts_or_review ... ok`,
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.75s`
- `--test p2_06_server_lifecycle codeless_provider_configuration_failures_pause_loop_without_attempts_or_review`
  -> `test codeless_provider_configuration_failures_pause_loop_without_attempts_or_review ... ok`,
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.93s`
- `--test p2_06_server_lifecycle repeated_provider_config_failures_pause_loop_with_configuration_reason`
  -> `test repeated_provider_config_failures_pause_loop_with_configuration_reason ... ok`,
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.72s`
- `--test p2_06_server_lifecycle ordinary_failures_and_local_config_do_not_trip_global_configuration_gate`
  -> `test ordinary_failures_and_local_config_do_not_trip_global_configuration_gate ... ok`,
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.85s`
- `--test p2_06_server_lifecycle successful_run_resets_global_configuration_failure_streak`
  -> `test successful_run_resets_global_configuration_failure_streak ... ok`,
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.77s`
- `--test p2_07_runs_artifacts_db run_evidence_exposes_structured_provider_auth_diagnostics_only`
  -> `test run_evidence_exposes_structured_provider_auth_diagnostics_only ... ok`,
  `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.65s`

All six selected tests executed their assertions against the real PostgreSQL server with no
`SKIP` fixture message emitted and zero ignored tests; `filtered out` only reflects the single-test
selection in each invocation.
