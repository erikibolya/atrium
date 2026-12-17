# Atrium v2 — Testing Policy

Every feature and bug fix ships with tests of its user-visible path and persisted state. No
feature without an automated test; no bug fix without a regression test that fails on old code.

## Test layers

1. **Core rule tests (`atrium-core`)** — pure unit/property tests for task/run transitions,
   fair-share allocation, failure classification, retry/review gates, knowledge rules, renderer
   manifest validation and annotation coordinate math. Deterministic, no DB/network, run fast.
2. **Contract tests (`atrium-contracts`)** — JSON round-trip, schema compatibility, event/API
   fixtures, adapter protocol versioning. Captured fixtures from real old apps where useful.
3. **Repository/DB tests (`atrium-server`)** — real Postgres (test container/fixture) for queue
   claims/leases (concurrency, SKIP LOCKED, stale recovery), transactions, auth tokens/sessions,
   ACL isolation, audit, migrations and artifact metadata. Every migration has an upgrade test.
4. **HTTP/API integration tests** — auth matrix (owner/manager/member/viewer/agent token/PAT,
   CSRF, scopes), upload limits, SSE reconnect/Last-Event-ID, error shapes.
5. **Worker/sandbox integration tests** — real process runner, worktree create/reuse/merge/conflict
   and cleanup; OpenCode adapter against a fake/real server; verify command isolation; renderer
   sandbox containment (path traversal, no network, secrets excluded, resource limits) and real
   adapter renders where CI allows.
6. **Desktop/capture UI tests** — Tauri/WebView component tests and browser e2e for extension:
   overlay annotation, drafts, capture upload, visual proof comparison; assert rendered text,
   geometry and persisted server state, not just handlers.
7. **End-to-end smoke** — vertical slice from project/task creation through worker run, verify,
   review, artifact persistence and realtime UI update. Runs in CI and against the local WSL
   worker before cutover.

## Security tests (required gates)

- Secrets never appear in prompts, events, logs, artifacts or error payloads.
- Authz: project isolation returns 404/403 consistently; agent tokens only worker routes; read-only
  PAT cannot mutate; expired/revoked tokens rejected; CSRF enforced on cookie mutations.
- Upload/artifact safety: MIME/size caps, symlink/path traversal denied, sanitized HTML/CSS/SVG,
  CSP on previews, no script execution.
- Worker/sandbox: host config/registry reads/writes denied; writes confined to worktree/artifact
  temp; renderer resource/time limits; path containment under configured roots.
- Failure classification: infrastructure failures do not consume task attempts or stop loops;
  review rejections with new signature auto-return; repeated signature/no-progress blocks.

## CI gates

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` (unit + DB/integration; Postgres service in CI), extension tests,
  desktop build/test (Tauri checks), docs link/format checks.
- Full test suite may not be weakened or skipped to make CI pass; fix the cause or mark an
  explicit, documented flake quarantine with an issue and deadline.
- Each phase has acceptance criteria in `docs/PLAN.md`; a phase is not complete until its tests
  and docs are updated and the demo path works against a clean database.

## Local verification before reporting done

1. Run format/clippy/tests for touched crates/apps.
2. Run the clean-DB vertical smoke for the phase.
3. Update `docs/TESTING.md` / task evidence with new test names and any known limitations.

## Current automated suite inventory (final overnight snapshot)

Run locally with the project-local toolchain and a disposable PostgreSQL 17 test server:

```bash
export PATH="/c/Users/eriki/.cargo/bin:$PATH"        # Windows Git Bash, project/user toolchain
export TEST_DATABASE_URL='postgres://atrium:atrium@localhost:55432/atrium_test'
export DATABASE_URL="$TEST_DATABASE_URL"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
```

The DB fixture (`crates/atrium-server/tests/support/db.rs`) creates and drops an isolated database
per test; tests use injected clocks, explicit transactions and real Postgres constraints (no
sleep-based races or fake SQL retries). `p2_04_unix` process-containment tests are `cfg(unix)` and
run in Linux CI.

| Area | Test locations |
|---|---|
| Core pure rules (`atrium-core`) | inline unit tests plus `tests/{model_and_state,goal,failure_and_attempts,review,fair_share,prompt,roles}.rs`; P3 `tests/{p3_02_split,p3_03_board,p3_04_budget_boost,p3_05_knowledge}.rs` |
| Contracts (`atrium-contracts`) | inline unit tests plus `tests/{schema_export,events,errors_and_common,domain_alignment,worker_protocol,renderer_protocol,capture_schema,auth_and_resources}.rs`; P3 `tests/{p3_03_board,p3_04_budgets,p3_05_knowledge}.rs` and fixtures |
| Auth/accounts/projects/tokens/audit (`atrium-server`) | `tests/p1_01_{config,http,migrations}.rs`, `p1_02_{db,http,unit}.rs`, `p1_03_{db,http,unit}.rs`, `p1_04_{authz,db,http}.rs`, `p1_05_{db,http,unit}.rs`, `p1_08_audit_{db,pure}.rs` |
| Queue/runtime/worker protocol/runs API (`atrium-server`) | `tests/p2_01_{queue_db,events_completion_db,state_db,runtime_schema,unit}.rs`, `p2_02_worker_db.rs`, `p2_06_server_{lifecycle,review_http}.rs`, `p2_07_{pure,http,migration,tasks_loop_db,runs_artifacts_db,sse_db}.rs` |
| P3 wave A (`atrium-server`) | `tests/p3_02_{feedback_db,gate_db,http}.rs`, `p3_03_{db,http}.rs`, `p3_04_{db,http,integration,migrations}.rs`, `p3_05_{service,curator,prompt,http,migration}.rs` |
| Worker runtime/executor (`atrium-worker`) | inline unit tests plus `tests/p2_02_{config,worker_runtime}.rs`, `tests/p2_03_worktree.rs`, `tests/p2_04_{runner,unix}.rs`, `tests/p2_05_opencode.rs`, `tests/p2_06_worker_{run_task,merge}.rs` |
| CLI (`atrium-cli`) | inline unit tests and `tests/` command/help/transport tests |
| P3 wave B (`atrium-server`/`atrium-worker`) | `tests/p3_01_{pure,migration,db,http_worker}.rs`, `p3_06_{unit,migration,db,http}.rs`, `p3_07_{http,migration}.rs`, `p3_08_{pure,db,http}.rs`, `p3_09_{sync_db,update_db,stale_migration_db,http}.rs`, worker `p3_06_worker_audit.rs`, `p3_09_{sync,sync_worker,update}.rs` |
| P4/P5/P6/P7 (`atrium-*` crates) | `atrium-renderer/tests/{p4_02_*,p4_03_*,p4_04_playwright_web,p4_05_blazor_static}.rs`; server `p4_01_*`, `p4_06_*`, `p4_07_*`, `p5_02_*`, `p5_06_worker_proof`, `p5_07_*`, `p6_03_*`, `p7_01_*`, `p7_02_*`, `p7_03_*`; worker `p4_02_*`, `p5_06_worker_*`, executor `p2_06_*`; core/contracts P4-P7 suites |
| P9 parity/default roster (`atrium-server`) | `tests/p9_01_server_lifecycle.rs`, `p9_02_teams_schedule_http.rs`, `p9_03_autonomy_knowledge_http.rs`, `p9_04_metrics_mcp_http.rs`, `p9_05_project_runs_http.rs`, `p9_06_qa_roster.rs` (default roster bootstrap and idempotent backfill) |
| P8 Brief/cutover (`atrium-*`/desktop/tools) | core/contracts `p8_01_brief`, server `p8_01_{migration,http}` and `p8_02_http`, desktop `p8_01_brief.test.tsx`; `scripts/legacy-import` tests; docs cutover/release/mobile |
| P9 parity + unified Talk-to-Aria intake | server `p9_01_server_lifecycle`, `p9_02_teams_schedule_http`, `p9_03_autonomy_knowledge_http`, `p9_04_metrics_mcp_http`, `p9_05_project_runs_http`, `p9_06_intake_orchestrator_http`; worker `p9_07_worker_orchestrator`; desktop `p6_03_hub_core_ui.test.tsx` (Aria composer + attachments), `p9_parity_ui.test.tsx`, `p9_parity_api.test.ts`; ops `p7_05_maintenance_*` |
| Capture manual screenshot import | desktop `p5_05_capture_import.test.tsx` (file picker, Ctrl+V paste, PNG/JPEG normalization and validation, EN/CS copy, persisted annotatable draft with no native backend) |
| Capture one-step create actions | desktop `p5_05_capture_ui.test.tsx` (Save draft, Create task queues orchestrator goal, Create design study, auto-title precedence/redaction, offline/project errors, retry upload); server `p5_07_intake.rs`: `capture_task_can_queue_immediately_and_create_design_study`; Tauri `p5_05_capture.rs` queue body validation |
| Frontend / apps / tools | `packages/tokens` (50), `packages/annotations` (41), `packages/ui` (50), `apps/extension` (130), `apps/desktop` (348), `apps/ops` (101); `apps/desktop/src-tauri` cargo tests (97, separate workspace; includes `p5_05_capture` Czech UTF-8 draft/redaction regression coverage); `scripts/desktop-release` + `scripts/legacy-import` node tests (16); CI jobs `Design tokens package`, `Annotations package`, `Atrium Capture extension`, `Shared UI and desktop shell`, `Atrium Ops web UI`, `Rust workspace` |
| Recovery regressions | `atrium-server/tests/p2_06_server_lifecycle.rs`: `merge_conflict_returns_task_ready_with_guidance_within_attempt_budget`, `merge_conflict_blocks_target_unchanged_and_merge_infra_retries`; `atrium-worker/tests/p2_03_worktree.rs`: `sync_conflict_stays_resolvable_in_new_run_worktree`, `dirty_recovery_quarantines_previous_worktree_and_prepares_clean_run` |
| Needs-attention projection regressions | core `tests/p3_03_board.rs`: `terminal_tasks_never_need_attention`; server `tests/p5_07_comments_notifications.rs`: `needs_attention_matches_board_snapshot_and_redacts_details` (excludes done and soft-deleted tasks) |
| Agent timeout/event diagnostics | server `tests/p1_01_config.rs`: `config_parses_agent_timeout_override_and_rejects_zero_or_excessive_values` (30m agent / 15m verify+reviewer defaults, `ATRIUM_AGENT_TIMEOUT_MS` and project override bounds); `tests/p2_02_worker_db.rs`: claimed payload carries validated project `agent_timeout_ms` override; worker `tests/p2_06_worker_run_task.rs`: timeout errors include stage/duration diagnostics; long sessions forward progress past the old 256-event cap and emit `agent.events_truncated` when capped |
| Attempt-budget resilience | core `tests/failure_and_attempts.rs`: `verify_failed_with_missing_toolchain_marker_is_reclassified_as_infrastructure` (exit 127 / command-not-found never spends an agent attempt); core `tests/review.rs`: `progressing_review_extension_is_bounded_and_skips_stalled_or_exhausted_limits`; server `tests/p3_02_gate_db.rs`: `progressing_review_rejection_auto_extends_attempt_budget_but_repeat_still_blocks` (auto-grants +2 attempts with event/audit, keeps branch, same signature still blocks); worker `tests/p2_06_worker_run_task.rs`: `verify_missing_executable_is_configuration_not_task_attributable`; new-task default `max_attempts` is 5 (`p2_01_state_db` + migration `0026_attempt_resilience.sql`); desktop `tests/p6_03_hub_task.test.tsx`: `prefills a continue-with-attempts action for agent-budget blocks` (shows last reviewer feedback and grants +2 attempts) |
| Worker hardware capacity and build cap | worker `src/capacity.rs` unit tests cover the ported AgentAtrium formula (`recommended_sessions`: CPU/RAM tighter bound, SMT fallback, 4 GiB reserve, 1 GiB/session, 12 ceiling, override only lowers), Linux `/proc/cpuinfo`/`meminfo` parsers, and independent build-capacity clamp; `tests/p2_02_config.rs`: `config_derives_capacity_from_hardware_clamps_overrides_and_keeps_build_capacity_separate` (hardware-derived effective capacity, override clamped, `ATRIUM_WORKER_BUILD_CAPACITY` default 2 / invalid bounds); `tests/p2_06_worker_run_task.rs`: `build_capacity_limits_concurrent_verify_stages_and_releases_the_slot` and `build_slot_wait_is_cancellable` (verify holds/releases the heavy-stage semaphore)` |
| Task dependencies and claim gating | contracts `tests/auth_and_resources.rs` (TaskView/CreateTaskRequest/UpdateTaskRequest dependency defaults, duplicate/cap validation, explicit null clear) and `tests/orchestrator_contract.rs` (`depends_on` index bounds/uniqueness/self/forward validation and prompt contract); server `tests/p9_task_dependencies.rs` (`task_dependencies_validate_persist_return_in_views_and_cleanup_on_delete`: create/get/list TaskView ids, same-project/self/cycle validation, task.updated event+audit, migration re-apply, DB integrity/cascade, delete edge cleanup; `dependent_task_is_not_claimable_until_dependency_is_done_and_cancelled_blocks`: ready/running gating, claim after done, cancelled blocks, edge cleanup release), `tests/p9_06_intake_orchestrator_http.rs` (`orchestrator_plan_with_dependencies_creates_edges_and_gates_claims`); migration `0027_task_dependencies.sql`; desktop `tests/p6_03_hub_task.test.tsx` (dependency list titles/status + edit dialog selection and persisted update payload) |
| Worker checkout-sync polling wiring | worker `tests/p3_09_sync_worker.rs`: `runtime_polls_checkout_sync_pushes_reviewed_commit_and_reports_success` (fake server claim, real git fast-forward push to origin/dev, typed success result, transient result retry, update-job polling coexistence), `bridge_reports_needs_attention_infrastructure_retry_and_skipped_results` (needs_attention/infrastructure retryable/skipped result contracts), `bridge_respects_lease_expiry_and_cancellation_without_submitting_results`, `runtime_does_not_claim_checkout_sync_without_eligible_config`, `runtime_disables_checkout_sync_when_worker_token_lacks_scope`, `runtime_checkout_sync_poll_loop_stops_cleanly_on_shutdown`; existing server route/DB tests `p3_09_{http,sync_db}.rs` |
| Agent output language directive | contracts/core: `projects::OutputLanguage`/`validate_project_settings` and core `tests/prompt.rs`: `output_language_directive_is_optional_deterministic_and_applies_to_both_prompts` (unset byte-preserved, explicit en/cs directive, validation); server `tests/p1_04_db.rs`: `project_output_language_setting_persists_and_validates_bounds` (project create/get/patch persistence, invalid values rejected without state change); `tests/p2_02_worker_db.rs`: `run_task_payloads_inject_project_output_language_for_task_reviewer_and_orchestrator` and `run_task_payloads_preserve_unset_language_and_inject_explicit_english`; desktop `tests/p6_03_hub_core_ui.test.tsx`: `persists the project agent output language setting while preserving other settings` (EN/CS labels, saved settings) |
| Audit remediation controls (P9-07) | migration `0030_audit_remediation_controls.sql`; server `tests/p9_07_audit_remediation_controls.rs`: `audit_controls_migration_is_idempotent_backfills_links_and_enforces_integrity` (pre-0030 upgrade, legacy finding JSON compatibility, link backfill to `created`, guarded re-apply, key/link/status/dismissal constraints, durable no-delete/truncate), `dismiss_restore_persists_isolates_audits_and_remediation_marks_created` (HTTP auth matrix/CSRF/viewer/outsider/PAT scopes/allowlist/read-only/archived, reason validation + secret redaction, idempotent replay/conflict, durable state/reason/actor metadata, `audit.finding_dismissed`/`audit.finding_restored` events+audit rows, remediation marks `created`, created/dismissed guards and mode=all skip, project isolation), `mcp_audit_tools_read_and_dismiss_restore_with_scopes_and_idempotency` (MCP `atrium_audit_report_list/get` and `atrium_audit_finding_dismiss/restore` scopes/reads/idempotency/errors); contracts `tests/p3_06_audit_tasks.rs` (`audit_finding_status_views_and_dismiss_contracts_are_additive_and_bounded`), `tests/p3_07_mcp.rs` (25-tool surface and schemas), `tests/schema_export.rs`; desktop `tests/p9_07_audit_controls.test.tsx` (status badges/reason/restore/dismiss with persisted fake state, viewer gating, EN/CS catalog), `tests/p9_parity_api.test.ts` (dismiss/restore routes). **Honest limitation:** audit creation controls (scope/focus/mode/threshold/max-auto tasks) are not implemented: audits are still created through the generic task/intake routes and there is no audit-request store or completion auto-create hook; adding them needs a dedicated additive audit-request contract rather than overloading the report ingestion path. Remediation auto-create remains manual/threshold-free via the existing explicit `remediation-tasks` endpoint. |
| Loop safety gates and stopped-loop lifecycle | server `tests/loop_safety_gates.rs`: `loop_safety_gates_migration_is_idempotent_and_preserves_rows` (migration `0028_loop_safety_gates.sql` guarded DDL/upgrade), `manual_stop_persists_reason_detail_blocks_claims_and_resume_clears_it` (typed stop, revision/If-Match, audit/event, claim gate, resume/start clearing + deadline), `deadline_gate_auto_stops_and_resume_semantics_are_explicit`, `repeated_failure_gate_counts_only_task_attributable_failures_and_resets_on_resume` (shared `RunFailureClassifier`, excludes infra/lease/lock-marker verify failures), `budget_hard_stop_persists_and_only_clears_after_raise_and_resume`; contracts `tests/{schema_export,events,auth_and_resources}.rs`; desktop `tests/p6_03_hub_knowledge_metrics.test.tsx` (stopped state/reason/detail/deadline, EN/CS); ops `tests/p7_02_queue_logs.test.tsx` (stopped loop row with localized reason/detail). **Honest limitation:** the legacy no-progress gate is not ported yet because the new schema lacks a task `completed_at` marker and the legacy claimable-ready/due-review predicate has no proven equivalent; deadline, repeated-failure and recorded-spend budget gates are implemented. |

| Autonomy safeguards parity (P9-06) | server `tests/p9_06_autonomy_safeguards.rs`: `autonomy_safeguards_migration_and_proposal_gate_links_report_regenerate` (migration `0029_autonomy_safeguards.sql` re-apply idempotency + task/loop link columns; D-2 human-queue suppression with `proposals.suppressed` decision/audit/event; validated deterministic proposal pass on empty human queue; proposal approval links `tasks.autonomy_session_id/autonomy_proposal_id/autonomy_scope` exposed on `TaskView`; immutable report versions with unchanged-input hash stability on `POST .../report/regenerate` and versioned `GET .../report?version`; richer report fields `proposal_gate`/`human_queue`/`failure_streak`/`reviews`/`features`/budget), `autonomy_feature_review_is_human_only_audited_and_enforces_decisions` (generic `POST /api/v1/runs/{id}/review` refuses autonomy-linked run; viewer denied; stale run_id and missing notes rejected; request_changes requeues idempotently via shared ReviewService; reject blocks task/fails run/keeps branch; approve enqueues merge command; all persist `autonomy_decisions` + audit + events; terminal session refuses request_changes but allows reject; session detail/features route expose persisted cards), `autonomy_linked_run_never_auto_merges_under_full_autonomy` (reviewer approval under `full_autonomy` waits for human with `autonomy_linked` evidence and no merge command), `autonomy_mid_session_failure_streak_and_review_mode_stop` (fake shared `RunFailureClassifier` predicate excludes infrastructure, lease and `MSB3026` lock failures; third task-attributable failure stops session `repeated_failure` with report/decision/audit; succeeded run resets; review-mode flip stops `review_mode_autonomous` with normative message and clears `project_loops.active_autonomy_session_id`); inline unit tests `autonomy::proposals::tests::*` (read-only proposal-pass output parser, role/length/priority validation, duplicate/cap dropping); contracts `tests/schema_export.rs` refreshed `docs/api/openapi.json` for optional autonomy fields on `TaskView`; desktop `tests/p9_parity_api.test.ts` (regenerate/features/decide routes), `tests/p9_parity_ui.test.tsx` (regenerate report, feature approve/request-changes-with-note/reject dialogs and persisted cards), `tests/p6_03_hub_task.test.tsx` (generic run review controls hidden with autonomy-session link message). **Honest limitation:** the server has no in-process model/OpenCode client, so the live read-only Orchestrator proposal pass is not called from finalization; the deterministic D-2 gate, validated deterministic proposal pass and read-only JSON pass parser/validator are implemented and audited. |

Known environment-dependent gates: live real-OpenCode/WSL smoke (`deploy/wsl/SMOKE_RUNBOOK.md`) is
**blocked/pending** until an owner-provided WSL OpenCode environment exists; `compose.yaml` smoke
and the Tauri installer bundle remain manual/owner-gated and are tracked in `docs/PROGRESS.md` and
`docs/tasks/P0.md`/`P2.md`. CI fake-server/fake-runtime coverage is authoritative for P2/P3.
