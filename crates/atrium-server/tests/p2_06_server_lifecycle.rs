//! P2-06 server run lifecycle/evidence/merge/review-gate tests against real PostgreSQL.
//!
//! Covers the full-autonomy success slice (`run_task` evidence -> reviewer decision -> `merge_run`
//! enqueue -> merge result -> task done/run succeeded + replay idempotency), human/design/visual
//! auto-merge restrictions, verify/reviewer feedback signatures and limits, attempt exhaustion,
//! infrastructure-budget retries (including MSB3026 classification and worker reclassification
//! rejection), configuration blocks without attempt consumption, malformed result rollback,
//! merge conflicts and merge infrastructure retries.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::type_complexity
)]

mod support;

use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::{
    ProtocolFailureClass, ReviewFinding as WireFinding, ReviewFindingSeverity as WireSeverity,
    ReviewVerdict as WireVerdict,
};
use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::worker::{
    AgentRunStats, CommandError, CommitSummary, GitConflictInfo, MergeRunResult, ReviewerOutcome,
    RunTaskResult, VerifyEvidence, WorkerArtifactRef,
};
use atrium_core::{ReviewFeedbackLimits, TaskKind};
use atrium_server::queue::{
    ClaimContext, ClaimedCommand, CommandCompletionHook, CommandCompletionStatus, CommandKind,
    CompleteCommandRequest, CompletionOutcome, CreateTaskInput, QueueActor, QueueError,
    QueueService, QueueTaskRequest,
};
use atrium_server::runs::RunsCompletionHook;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn seed_account(pool: &PgPool, email: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, $2, 'P206 Test User', 'owner', 'active')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn seed_project(
    pool: &PgPool,
    slug: &str,
    created_by: Uuid,
    policy: &str,
    verify_command: Option<&str>,
    default_branch: &str,
) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, verify_command, review_policy, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(default_branch)
    .bind(verify_command)
    .bind(policy)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, last_heartbeat_at, capacity_slots) \
         VALUES ($1, $2, 'P206 Worker', 'idle', $3, 1)",
    )
    .bind(id)
    .bind(key)
    .bind(at(0))
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

async fn create_task(
    service: &QueueService,
    project: Uuid,
    account: Uuid,
    kind: TaskKind,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("P2-06 test task".to_owned()),
            kind,
            priority: 0,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Verify passes and reviewer approves.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("create task");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("queue task");
    assert_eq!(queued.command.kind, CommandKind::RunTask);
    task.id
}

async fn set_task_limits(pool: &PgPool, task_id: Uuid, max_attempts: i32, max_infra: i32) {
    sqlx::query("UPDATE tasks SET max_attempts = $1, max_infra_attempts = $2 WHERE id = $3")
        .bind(max_attempts)
        .bind(max_infra)
        .bind(task_id)
        .execute(pool)
        .await
        .expect("update task limits");
}

async fn claim_next(
    service: &QueueService,
    worker: Uuid,
    project: Uuid,
    now: OffsetDateTime,
    kinds: &[CommandKind],
) -> ClaimedCommand {
    service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: kinds.to_vec(),
            available_slots: 1,
            now,
        })
        .await
        .expect("claim")
        .expect("claimed command")
}

fn hash_char(ch: char) -> Sha256Hash {
    Sha256Hash::parse(&format!("sha256:{}", ch.to_string().repeat(64))).expect("sha hash")
}

fn sample_artifact() -> WorkerArtifactRef {
    WorkerArtifactRef {
        kind: "log".to_owned(),
        path: "logs/verify.txt".to_owned(),
        sha256: hash_char('a'),
        size_bytes: 42,
        mime: "text/plain".to_owned(),
    }
}

fn sample_usage() -> TokenUsage {
    TokenUsage {
        input_tokens: 10,
        output_tokens: 5,
        cost_micros: 250_000,
    }
}

fn approve_result(branch: &str, verify_command: &str) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some(branch.to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: vec![CommitSummary {
            sha: "head222".to_owned(),
            subject: "Implement the task".to_owned(),
        }],
        changed_files: vec!["src/lib.rs".to_owned(), "src/footer.rs".to_owned()],
        diff_stat: Some("2 files changed, 14 insertions(+)".to_owned()),
        diff_summary: Some("Implemented feature password=TEST_p06_diff_secret".to_owned()),
        verify: Some(VerifyEvidence {
            command: verify_command.to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 42,
            output: "all tests passed atr_pat_TEST_p06_verify_secret".to_owned(),
            output_truncated: false,
        }),
        agent: Some(AgentRunStats {
            session_id: Some("ses_p06".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(100),
            usage: sample_usage(),
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(ReviewerOutcome {
            verdict: Some(WireVerdict::Approve),
            findings: vec![WireFinding {
                file: "src/lib.rs".to_owned(),
                line: Some(1),
                severity: WireSeverity::Minor,
                message: "Looks good".to_owned(),
            }],
            feedback: Some("Approved password=TEST_p06_review_secret".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_p06".to_owned()),
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed feature".to_owned()),
        artifacts: vec![sample_artifact()],
        audit_report: None,
        orchestrator_plan: None,
    }
}

fn verify_failure_result(verify_command: &str, output: &str) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some("atrium/task-verify-fail".to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: Vec::new(),
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: None,
        diff_summary: None,
        verify: Some(VerifyEvidence {
            command: verify_command.to_owned(),
            exit_code: Some(1),
            timed_out: false,
            duration_ms: 10,
            output: output.to_owned(),
            output_truncated: false,
        }),
        agent: None,
        reviewer: None,
        failure: None,
        dirty_tree: false,
        summary: None,
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    }
}

fn reviewer_reject_result(
    branch: &str,
    verify_command: &str,
    findings: Vec<WireFinding>,
    feedback: &str,
) -> RunTaskResult {
    let mut result = approve_result(branch, verify_command);
    result.reviewer = Some(ReviewerOutcome {
        verdict: Some(WireVerdict::Reject),
        findings,
        feedback: Some(feedback.to_owned()),
        summary: Some("Changes requested".to_owned()),
        failure: None,
        session_id: Some("rev_p06".to_owned()),
    });
    result
}

#[allow(clippy::too_many_arguments)]
async fn complete_run_task(
    service: &QueueService,
    hook: &dyn CommandCompletionHook,
    claimed: &ClaimedCommand,
    status: CommandCompletionStatus,
    result: Option<RunTaskResult>,
    error: Option<CommandError>,
    usage: Option<TokenUsage>,
    artifacts: Vec<WorkerArtifactRef>,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let result_value = result.map(|result| serde_json::to_value(result).expect("run result json"));
    let error_value = error.map(|error| serde_json::to_value(error).expect("error json"));
    let artifacts_value = artifacts
        .into_iter()
        .map(|artifact| serde_json::to_value(artifact).expect("artifact json"))
        .collect();
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: claimed.command.worker_id.expect("worker id"),
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status,
                result: result_value,
                error: error_value,
                usage: usage.map(|usage| serde_json::to_value(usage).expect("usage json")),
                artifacts: artifacts_value,
                started_at: claimed.command.started_at.or(Some(at(1))),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
}

#[allow(clippy::too_many_arguments)]
async fn complete_merge_run(
    service: &QueueService,
    hook: &dyn CommandCompletionHook,
    claimed: &ClaimedCommand,
    status: CommandCompletionStatus,
    result: Option<MergeRunResult>,
    error: Option<CommandError>,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let result_value =
        result.map(|result| serde_json::to_value(result).expect("merge result json"));
    let error_value = error.map(|error| serde_json::to_value(error).expect("error json"));
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: claimed.command.worker_id.expect("worker id"),
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status,
                result: result_value,
                error: error_value,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed.command.started_at.or(Some(at(3))),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
}

async fn column_string(pool: &PgPool, sql: &'static str, id: Uuid) -> String {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("scalar")
}

async fn assert_no_secret_anywhere(pool: &PgPool, secret: &str) {
    let events: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM events")
        .fetch_all(pool)
        .await
        .expect("events");
    for row in events {
        assert!(!row.contains(secret), "event leaked secret: {row}");
    }
    let audits: Vec<String> = sqlx::query_scalar("SELECT metadata::text FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audit");
    for row in audits {
        assert!(!row.contains(secret), "audit leaked secret: {row}");
    }
    let results: Vec<String> =
        sqlx::query_scalar("SELECT result::text FROM worker_commands WHERE result IS NOT NULL")
            .fetch_all(pool)
            .await
            .expect("results");
    for row in results {
        assert!(!row.contains(secret), "stored result leaked secret: {row}");
    }
    let run_rows: Vec<String> = sqlx::query_scalar("SELECT COALESCE(verify_output, '') FROM runs")
        .fetch_all(pool)
        .await
        .expect("runs");
    for row in run_rows {
        assert!(!row.contains(secret), "run evidence leaked secret: {row}");
    }
    let feedback: Vec<String> =
        sqlx::query_scalar("SELECT COALESCE(feedback, '') FROM review_decisions")
            .fetch_all(pool)
            .await
            .expect("review feedback");
    for row in feedback {
        assert!(
            !row.contains(secret),
            "review feedback leaked secret: {row}"
        );
    }
}

#[tokio::test]
async fn full_autonomy_success_merge_evidence_and_replay_idempotency() {
    let Some(db) =
        migrated_test_db_or_skip("p206_full_autonomy_success_merge_evidence_and_replay").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-success@example.test").await;
    let project = seed_project(
        &pool,
        "p206-success",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-success-worker").await;
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Build feature",
        at(0),
    )
    .await;
    let claimed = claim_next(
        &service,
        worker,
        project,
        at(1),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    let run_id = claimed.run.as_ref().expect("run").id;
    let branch = format!("atrium/task-{task_id}");
    let result = approve_result(&branch, "verify.sh");
    let artifact = sample_artifact();
    let outcome = complete_run_task(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(result),
        None,
        Some(sample_usage()),
        vec![artifact],
        at(2),
    )
    .await
    .expect("complete run_task");
    assert!(!outcome.replayed);

    // Task waits in Review; run stays Running for the policy-authorized merge phase.
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "review"
    );
    let task_row = sqlx::query("SELECT attempts_used, branch_name FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("task row");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(
        task_row.get::<Option<String>, _>("branch_name").as_deref(),
        Some(branch.as_str())
    );
    let run_row = sqlx::query(
        "SELECT status, branch_name, base_branch, base_commit, head_commit, verify_command, \
         verify_exit_code, verify_output, tokens_in, tokens_out, \
         cost_usd::double precision AS cost_usd, merge_commit \
         FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await
    .expect("run row");
    assert_eq!(run_row.get::<String, _>("status"), "running");
    assert_eq!(
        run_row.get::<Option<String>, _>("branch_name").as_deref(),
        Some(branch.as_str())
    );
    assert_eq!(
        run_row.get::<Option<String>, _>("base_branch").as_deref(),
        Some("dev")
    );
    assert_eq!(
        run_row.get::<Option<String>, _>("base_commit").as_deref(),
        Some("base111")
    );
    assert_eq!(
        run_row.get::<Option<String>, _>("head_commit").as_deref(),
        Some("head222")
    );
    assert_eq!(
        run_row
            .get::<Option<String>, _>("verify_command")
            .as_deref(),
        Some("verify.sh")
    );
    assert_eq!(run_row.get::<Option<i32>, _>("verify_exit_code"), Some(0));
    let verify_output = run_row
        .get::<Option<String>, _>("verify_output")
        .expect("verify output");
    assert!(verify_output.contains("all tests passed"));
    assert!(verify_output.contains("[REDACTED]"));
    assert!(!verify_output.contains("TEST_p06_verify_secret"));
    assert_eq!(run_row.get::<Option<i64>, _>("tokens_in"), Some(10));
    assert_eq!(run_row.get::<Option<i64>, _>("tokens_out"), Some(5));
    let cost = run_row.get::<Option<f64>, _>("cost_usd").expect("cost");
    assert!((cost - 0.25).abs() < 0.000001, "cost {cost}");
    assert!(run_row.get::<Option<String>, _>("merge_commit").is_none());

    // Reviewer decision recorded as evidence; feedback redacted.
    let decisions: Vec<(String, String, Option<String>, Value, Value)> = sqlx::query_as(
        "SELECT source, verdict, feedback, findings, policy_snapshot FROM review_decisions \
         WHERE run_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(run_id)
    .fetch_all(&pool)
    .await
    .expect("review decisions");
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].0, "reviewer_agent");
    assert_eq!(decisions[0].1, "approve");
    assert_eq!(
        decisions[0].2.as_deref(),
        Some("Approved password=[REDACTED]")
    );
    assert_eq!(decisions[0].3[0]["file"], "src/lib.rs");
    assert_eq!(decisions[0].4["review_policy"], "full_autonomy");
    assert_eq!(decisions[0].4["task_kind"], "implementation");

    // Exactly one queued merge_run command targeting dev, never main/force, and it must outrank
    // planner-scheduled run_task commands so autonomous merges cannot starve.
    let merge_commands: Vec<(Uuid, String, i32, Value)> = sqlx::query_as(
        "SELECT id, status, priority, payload FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(run_id)
    .fetch_all(&pool)
    .await
    .expect("merge commands");
    assert_eq!(merge_commands.len(), 1);
    assert_eq!(merge_commands[0].1, "queued");
    assert_eq!(merge_commands[0].2, 1_000_000);
    assert_eq!(merge_commands[0].3["target_branch"], "dev");
    let merge_payload_text = merge_commands[0].3.to_string();
    assert!(!merge_payload_text.contains("main"));
    assert!(!merge_payload_text.contains("force"));

    // Evidence event persists redacted/bounded fields.
    let evidence: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.evidence_recorded' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("evidence event");
    let evidence = evidence.expect("evidence event stored");
    assert_eq!(evidence["agent"]["session_id"], "ses_p06");
    assert_eq!(evidence["agent"]["usage"]["input_tokens"], 10);
    assert_eq!(evidence["reviewer"]["verdict"], "approve");
    assert_eq!(evidence["reviewer"]["summary"], "Approved");
    assert_eq!(evidence["dirty_tree"], false);
    assert_eq!(evidence["verify"]["exit_code"], 0);
    assert_eq!(evidence["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(evidence["commits"][0]["sha"], "head222");
    let events_merge: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.enqueued' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("merge enqueued event");
    assert!(events_merge.is_some());
    let audit_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE project_id = $1 ORDER BY seq ASC",
    )
    .bind(project)
    .fetch_all(&pool)
    .await
    .expect("audit actions");
    for action in [
        "run.evidence_recorded",
        "review.decision_recorded",
        "review.merge_enqueued",
        "queue.command_completed",
    ] {
        assert!(
            audit_actions.iter().any(|value| value == action),
            "missing audit action {action}: {audit_actions:?}"
        );
    }
    for secret in [
        "TEST_p06_diff_secret",
        "TEST_p06_verify_secret",
        "TEST_p06_review_secret",
    ] {
        assert_no_secret_anywhere(&pool, secret).await;
    }

    // Claim and complete the merge_run command.
    let merge_claim = claim_next(
        &service,
        worker,
        project,
        at(3),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    assert_eq!(merge_claim.command.kind, CommandKind::MergeRun);
    assert_eq!(merge_claim.command.run_id, Some(run_id));
    let merge_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(branch.clone()),
        merge_commit: Some("merge333".to_owned()),
        target_head: Some("dev444".to_owned()),
        merged: true,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("merged".to_owned()),
    };
    let merge_outcome = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(merge_result),
        None,
        at(4),
    )
    .await
    .expect("complete merge");
    assert!(!merge_outcome.replayed);
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "done"
    );
    let final_run = sqlx::query("SELECT status, merge_commit, finished_at FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&pool)
        .await
        .expect("final run");
    assert_eq!(final_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some("merge333")
    );
    assert!(
        final_run
            .get::<Option<OffsetDateTime>, _>("finished_at")
            .is_some()
    );
    let merge_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.completed' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("merge completed event");
    let merge_event = merge_event.expect("merge completed event");
    assert_eq!(merge_event["merge_commit"], "merge333");
    assert_eq!(merge_event["target_head"], "dev444");
    assert_eq!(merge_event["target_branch"], "dev");
    assert!(
        sqlx::query_scalar::<_, String>(
            "SELECT action FROM audit_events WHERE action = 'merge.completed' AND target_id = $1",
        )
        .bind(run_id)
        .fetch_optional(&pool)
        .await
        .expect("merge audit")
        .is_some()
    );

    // Duplicate submissions replay without duplicate transitions/events/audits/decisions/merges.
    let event_count: i64 = sqlx::query_scalar("SELECT count(*) FROM events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let replay_run = complete_run_task(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&branch, "verify.sh")),
        None,
        Some(sample_usage()),
        vec![sample_artifact()],
        at(2),
    )
    .await
    .expect("replay run_task");
    assert!(replay_run.replayed);
    let replay_merge = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(branch.clone()),
            merge_commit: Some("merge333".to_owned()),
            target_head: Some("dev444".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        }),
        None,
        at(4),
    )
    .await
    .expect("replay merge");
    assert!(replay_merge.replayed);
    let event_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM events")
        .fetch_one(&pool)
        .await
        .unwrap();
    let audit_count_after: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(event_count_after, event_count);
    assert_eq!(audit_count_after, audit_count);
    let decisions_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE run_id = $1")
            .bind(run_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(decisions_count, 1);
    let merge_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(run_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(merge_count, 1);
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "done"
    );
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", run_id).await,
        "succeeded"
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn human_approval_design_study_and_visual_task_wait_for_human_without_auto_merge() {
    let Some(db) = migrated_test_db_or_skip("p206_wait_for_human_no_auto_merge").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-wait@example.test").await;
    let cases = [
        ("human_approval", TaskKind::Implementation, "human-impl"),
        ("full_autonomy", TaskKind::DesignStudy, "autonomy-design"),
        ("full_autonomy", TaskKind::VisualTask, "autonomy-visual"),
    ];
    for (index, (policy, kind, slug)) in cases.iter().enumerate() {
        let offset = i64::try_from(index).unwrap() * 10;
        let project = seed_project(&pool, slug, account, policy, Some("verify.sh"), "dev").await;
        let worker = seed_worker(&pool, &format!("p206-wait-worker-{slug}")).await;
        let task_id = create_task(
            &service,
            project,
            account,
            *kind,
            &format!("Task {slug}"),
            at(offset),
        )
        .await;
        let claimed = claim_next(
            &service,
            worker,
            project,
            at(offset + 1),
            &[CommandKind::RunTask, CommandKind::MergeRun],
        )
        .await;
        let branch = format!("atrium/task-{task_id}");
        complete_run_task(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(approve_result(&branch, "verify.sh")),
            None,
            Some(sample_usage()),
            Vec::new(),
            at(offset + 2),
        )
        .await
        .expect("complete run_task");
        assert_eq!(
            column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
            "review",
            "case {slug} task must wait in review"
        );
        assert_eq!(
            column_string(
                &pool,
                "SELECT status FROM runs WHERE id = $1",
                claimed.run.as_ref().expect("run").id
            )
            .await,
            "waiting_for_approval",
            "case {slug} run waits for explicit human decision"
        );
        let merge_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(merge_count, 0, "case {slug} must not auto-merge");
        let reviewer_approvals: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM review_decisions WHERE task_id = $1 \
             AND source = 'reviewer_agent' AND verdict = 'approve'",
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            reviewer_approvals, 1,
            "reviewer approval stored as evidence"
        );
        let awaiting_event: Option<Value> = sqlx::query_scalar(
            "SELECT payload FROM events WHERE task_id = $1 AND type = 'run.event' \
             AND payload->>'event_type' = 'review.awaiting_human' LIMIT 1",
        )
        .bind(task_id)
        .fetch_optional(&pool)
        .await
        .expect("awaiting event");
        assert!(awaiting_event.is_some(), "case {slug} awaits human event");
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn verify_failure_new_signature_retries_then_same_signature_blocks() {
    let Some(db) = migrated_test_db_or_skip("p206_verify_failure_feedback_gate").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-verify@example.test").await;
    let project = seed_project(
        &pool,
        "p206-verify",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-verify-worker").await;
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Verify gate",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 5, 5).await;
    let first = claim_next(
        &service,
        worker,
        project,
        at(1),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "assertion A failed")),
        None,
        None,
        Vec::new(),
        at(2),
    )
    .await
    .expect("first verify failure");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "ready"
    );
    let task_row = sqlx::query(
        "SELECT attempts_used, last_feedback_signature, same_signature_streak \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("task row");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 1);
    let signature1 = task_row
        .get::<Option<String>, _>("last_feedback_signature")
        .expect("signature");
    assert_eq!(signature1.len(), 64);
    assert_eq!(task_row.get::<i32, _>("same_signature_streak"), 1);
    let decision1: (String, String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT source, verdict, feedback, feedback_signature FROM review_decisions \
         WHERE run_id = $1",
    )
    .bind(first.run.as_ref().expect("run").id)
    .fetch_one(&pool)
    .await
    .expect("decision1");
    assert_eq!(decision1.0, "system");
    assert_eq!(decision1.1, "reject");
    assert_eq!(decision1.2.as_deref(), Some("assertion A failed"));
    assert_eq!(decision1.3.as_deref(), Some(signature1.as_str()));
    let first_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(first.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .expect("first run");
    assert_eq!(first_run.get::<String, _>("status"), "failed");
    assert_eq!(
        first_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("task_attributable")
    );
    assert_eq!(
        first_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_failed")
    );
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 1, "next run_task command enqueued");

    // Second attempt with the same verify feedback signature blocks immediately.
    let second = claim_next(
        &service,
        worker,
        project,
        at(3),
        &[CommandKind::RunTask, CommandKind::MergeRun],
    )
    .await;
    assert_eq!(second.command.kind, CommandKind::RunTask);
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "assertion A failed")),
        None,
        None,
        Vec::new(),
        at(4),
    )
    .await
    .expect("second verify failure");
    let blocked_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used, same_signature_streak \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("blocked task");
    assert_eq!(blocked_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        blocked_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("same_signature")
    );
    assert_eq!(blocked_row.get::<i32, _>("attempts_used"), 2);
    assert_eq!(blocked_row.get::<i32, _>("same_signature_streak"), 2);
    let active_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active_after, 0, "blocked task has no queued command");
    let decision2_signature: Option<String> =
        sqlx::query_scalar("SELECT feedback_signature FROM review_decisions WHERE run_id = $1")
            .bind(second.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(decision2_signature.as_deref(), Some(signature1.as_str()));
    let policy_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'review.feedback_policy' LIMIT 1",
    )
    .bind(second.run.as_ref().expect("run").id)
    .fetch_optional(&pool)
    .await
    .expect("policy event");
    let policy_event = policy_event.expect("policy event");
    assert_eq!(policy_event["reason"], "same_signature");
    assert_eq!(policy_event["action"], "split");
    assert_eq!(policy_event["next_status"], "blocked");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn progressing_feedback_retries_attempts_exhausted_multiple_blockers_and_distinct_limit() {
    let Some(db) = migrated_test_db_or_skip("p206_feedback_limits_and_exhaustion").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let account = seed_account(&pool, "p206-limits@example.test").await;
    let project = seed_project(
        &pool,
        "p206-limits",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-limits-worker").await;
    let hook = RunsCompletionHook::new();

    // Progressing new signature stays Ready; repeated signature code path covered elsewhere.
    let advancing_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Advancing feedback",
        at(0),
    )
    .await;
    set_task_limits(&pool, advancing_task, 5, 5).await;
    let advance1 = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &advance1,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "failure output A")),
        None,
        None,
        Vec::new(),
        at(2),
    )
    .await
    .expect("advance failure A");
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM tasks WHERE id = $1",
            advancing_task
        )
        .await,
        "ready"
    );
    let advance2 = claim_next(&service, worker, project, at(3), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &advance2,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "failure output B")),
        None,
        None,
        Vec::new(),
        at(4),
    )
    .await
    .expect("advance failure B");
    let advance_row = sqlx::query(
        "SELECT status, attempts_used, same_signature_streak, last_feedback_signature \
         FROM tasks WHERE id = $1",
    )
    .bind(advancing_task)
    .fetch_one(&pool)
    .await
    .expect("advance task");
    assert_eq!(advance_row.get::<String, _>("status"), "ready");
    assert_eq!(advance_row.get::<i32, _>("attempts_used"), 2);
    assert_eq!(advance_row.get::<i32, _>("same_signature_streak"), 1);
    assert!(
        advance_row
            .get::<Option<String>, _>("last_feedback_signature")
            .is_some()
    );
    let next_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(advancing_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(next_active, 1);
    sqlx::query(
        "UPDATE worker_commands SET status = 'cancelled' WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(advancing_task)
    .execute(&pool)
    .await
    .expect("cancel unused queued command");

    // Agent attempts exhausted on a new signature blocks with agent_budget.
    let exhausted_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Exhausted attempts",
        at(5),
    )
    .await;
    set_task_limits(&pool, exhausted_task, 1, 5).await;
    let exhausted_claim =
        claim_next(&service, worker, project, at(6), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &exhausted_claim,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("verify.sh", "fatal failure C")),
        None,
        None,
        Vec::new(),
        at(7),
    )
    .await
    .expect("exhausted failure");
    let exhausted_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(exhausted_task)
    .fetch_one(&pool)
    .await
    .expect("exhausted task");
    assert_eq!(exhausted_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        exhausted_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("agent_budget")
    );
    assert_eq!(exhausted_row.get::<i32, _>("attempts_used"), 1);
    let exhausted_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(exhausted_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(exhausted_active, 0);

    // Multiple independent blocker findings split/block immediately.
    let blockers_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Multiple blockers",
        at(8),
    )
    .await;
    set_task_limits(&pool, blockers_task, 5, 5).await;
    let blockers_claim =
        claim_next(&service, worker, project, at(9), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &blockers_claim,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &format!("atrium/task-{blockers_task}"),
            "verify.sh",
            vec![
                WireFinding {
                    file: "src/a.rs".to_owned(),
                    line: Some(1),
                    severity: WireSeverity::Blocker,
                    message: "blocker one".to_owned(),
                },
                WireFinding {
                    file: "src/b.rs".to_owned(),
                    line: None,
                    severity: WireSeverity::Blocker,
                    message: "blocker two".to_owned(),
                },
            ],
            "fix both blockers",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(10),
    )
    .await
    .expect("multiple blockers");
    let blockers_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(blockers_task)
    .fetch_one(&pool)
    .await
    .expect("blockers task");
    assert_eq!(blockers_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        blockers_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("multiple_blockers")
    );
    assert_eq!(blockers_row.get::<i32, _>("attempts_used"), 1);
    let blockers_decision: (String, String, Value) =
        sqlx::query_as("SELECT source, verdict, findings FROM review_decisions WHERE task_id = $1")
            .bind(blockers_task)
            .fetch_one(&pool)
            .await
            .expect("blockers decision");
    assert_eq!(blockers_decision.0, "reviewer_agent");
    assert_eq!(blockers_decision.1, "reject");
    assert_eq!(blockers_decision.2.as_array().unwrap().len(), 2);

    // Distinct-signature limit blocks after the configured number of distinct signatures.
    let distinct_hook = RunsCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
        same_signature_limit: 10,
        max_distinct_attempts: 2,
        multiple_blocker_limit: 2,
    });
    let distinct_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Distinct signatures",
        at(11),
    )
    .await;
    set_task_limits(&pool, distinct_task, 10, 5).await;
    for (index, output) in ["distinct A", "distinct B", "distinct C"]
        .iter()
        .enumerate()
    {
        let offset = 12 + i64::try_from(index).unwrap() * 2;
        let claimed = claim_next(
            &service,
            worker,
            project,
            at(offset),
            &[CommandKind::RunTask],
        )
        .await;
        complete_run_task(
            &service,
            &distinct_hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result("verify.sh", output)),
            None,
            None,
            Vec::new(),
            at(offset + 1),
        )
        .await
        .expect("distinct failure");
    }
    let distinct_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(distinct_task)
    .fetch_one(&pool)
    .await
    .expect("distinct task");
    assert_eq!(distinct_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        distinct_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("distinct_signature_limit")
    );
    assert_eq!(distinct_row.get::<i32, _>("attempts_used"), 3);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn reviewer_rejection_new_signature_retries_then_same_signature_blocks() {
    let Some(db) = migrated_test_db_or_skip("p206_reviewer_reject_feedback_gate").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-reviewer@example.test").await;
    let project = seed_project(
        &pool,
        "p206-reviewer",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-reviewer-worker").await;
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Reviewer rejection",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 5, 5).await;
    let branch = format!("atrium/task-{task_id}");
    let findings = vec![WireFinding {
        file: "src/lib.rs".to_owned(),
        line: Some(12),
        severity: WireSeverity::Major,
        message: "missing error handling".to_owned(),
    }];
    let first = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings.clone(),
            "Please add error handling",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("first rejection");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", task_id).await,
        "ready"
    );
    let first_run = first.run.as_ref().expect("run");
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", first_run.id).await,
        "failed"
    );
    let decision: (String, String, Option<String>, Value) = sqlx::query_as(
        "SELECT source, verdict, feedback, findings FROM review_decisions WHERE run_id = $1",
    )
    .bind(first_run.id)
    .fetch_one(&pool)
    .await
    .expect("decision");
    assert_eq!(decision.0, "reviewer_agent");
    assert_eq!(decision.1, "reject");
    assert_eq!(decision.2.as_deref(), Some("Please add error handling"));
    assert_eq!(decision.3[0]["severity"], "major");
    let second = claim_next(&service, worker, project, at(3), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_reject_result(
            &branch,
            "verify.sh",
            findings,
            "Please add error handling",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(4),
    )
    .await
    .expect("second rejection");
    let row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("blocked");
    assert_eq!(row.get::<String, _>("status"), "blocked");
    assert_eq!(
        row.get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("same_signature")
    );
    assert_eq!(row.get::<i32, _>("attempts_used"), 2);
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn infrastructure_failures_use_infra_budget_and_respect_core_classification() {
    let Some(db) = migrated_test_db_or_skip("p206_infrastructure_budget_and_classification").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-infra@example.test").await;
    let project = seed_project(
        &pool,
        "p206-infra",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-infra-worker").await;

    // Infrastructure error retries on the separate budget; attempts_used is refunded.
    let task_id = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "OpenCode offline",
        at(0),
    )
    .await;
    set_task_limits(&pool, task_id, 3, 2).await;
    let first = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let offline_error = CommandError {
        code: "opencode_offline".to_owned(),
        classification: ProtocolFailureClass::Infrastructure,
        retryable: true,
        message: "OpenCode unavailable atr_pat_TEST_p06_infra_secret".to_owned(),
        details: serde_json::Map::new(),
    };
    complete_run_task(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Failed,
        None,
        Some(offline_error.clone()),
        None,
        Vec::new(),
        at(2),
    )
    .await
    .expect("infra failure one");
    let row = sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("task");
    assert_eq!(row.get::<String, _>("status"), "ready");
    assert_eq!(
        row.get::<i32, _>("attempts_used"),
        0,
        "agent attempt refunded"
    );
    assert_eq!(row.get::<i32, _>("infra_attempts"), 1);
    let run1 = first.run.as_ref().expect("run");
    let run_row =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run1.id)
            .fetch_one(&pool)
            .await
            .expect("run1");
    assert_eq!(run_row.get::<String, _>("status"), "failed");
    assert_eq!(
        run_row.get::<Option<String>, _>("failure_class").as_deref(),
        Some("infrastructure")
    );
    assert_eq!(
        run_row
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("opencode_offline")
    );
    let decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        decisions, 0,
        "infrastructure failures bypass review feedback"
    );
    assert_no_secret_anywhere(&pool, "TEST_p06_infra_secret").await;
    let queued_again: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(queued_again, 1);

    let second = claim_next(&service, worker, project, at(3), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Failed,
        None,
        Some(CommandError {
            code: "timeout".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "Agent timed out".to_owned(),
            details: serde_json::Map::new(),
        }),
        None,
        Vec::new(),
        at(4),
    )
    .await
    .expect("infra failure two");
    let exhausted = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used, infra_attempts \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("exhausted");
    assert_eq!(exhausted.get::<String, _>("status"), "blocked");
    assert_eq!(
        exhausted
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("infrastructure_exhausted")
    );
    assert_eq!(exhausted.get::<i32, _>("attempts_used"), 0);
    assert_eq!(exhausted.get::<i32, _>("infra_attempts"), 2);
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active, 0);

    // MSB3026/MSB3027 verify failures classify as infrastructure via the shared core classifier.
    let msb_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "DLL lock failure",
        at(5),
    )
    .await;
    set_task_limits(&pool, msb_task, 3, 2).await;
    let msb_claim = claim_next(&service, worker, project, at(6), &[CommandKind::RunTask]).await;
    complete_run_task(
        &service,
        &hook,
        &msb_claim,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "verify.sh",
            "error MSB3026: could not copy file to bin/app.dll",
        )),
        None,
        None,
        Vec::new(),
        at(7),
    )
    .await
    .expect("msb verify failure");
    let msb_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(msb_task)
            .fetch_one(&pool)
            .await
            .expect("msb task");
    assert_eq!(msb_row.get::<String, _>("status"), "ready");
    assert_eq!(msb_row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(msb_row.get::<i32, _>("infra_attempts"), 1);
    let msb_run = sqlx::query("SELECT failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(msb_claim.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("msb run");
    assert_eq!(
        msb_run.get::<Option<String>, _>("failure_class").as_deref(),
        Some("infrastructure")
    );
    assert_eq!(
        msb_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_failed")
    );
    let msb_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(msb_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(msb_decisions, 0);
    sqlx::query(
        "UPDATE worker_commands SET status = 'cancelled' WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(msb_task)
    .execute(&pool)
    .await
    .expect("cancel msb retry command");

    // Worker proposing infrastructure for a real verify failure is reclassified as task-attributable.
    let reclass_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Worker reclassification",
        at(8),
    )
    .await;
    set_task_limits(&pool, reclass_task, 3, 2).await;
    let reclass_claim = claim_next(&service, worker, project, at(9), &[CommandKind::RunTask]).await;
    assert_eq!(reclass_claim.command.task_id, reclass_task);
    complete_run_task(
        &service,
        &hook,
        &reclass_claim,
        CommandCompletionStatus::Failed,
        None,
        Some(CommandError {
            code: "verify_failed".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "tests failed in checkout".to_owned(),
            details: serde_json::Map::new(),
        }),
        None,
        Vec::new(),
        at(10),
    )
    .await
    .expect("reclassification");
    let reclass_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(reclass_task)
            .fetch_one(&pool)
            .await
            .expect("reclass task");
    assert_eq!(reclass_row.get::<String, _>("status"), "ready");
    assert_eq!(reclass_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(reclass_row.get::<i32, _>("infra_attempts"), 0);
    let reclass_run = sqlx::query("SELECT failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(reclass_claim.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("reclass run");
    assert_eq!(
        reclass_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("task_attributable")
    );
    assert_eq!(
        reclass_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_failed")
    );
    let reclass_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(reclass_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reclass_decisions, 1);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn dirty_tree_missing_verify_config_reviewer_failure_and_malformed_result() {
    let Some(db) =
        migrated_test_db_or_skip("p206_blocks_dirty_missing_verify_reviewer_malformed").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-blocks@example.test").await;
    let worker = seed_worker(&pool, "p206-blocks-worker").await;

    // Missing project verify_command blocks without consuming the claimed attempt.
    let missing_project = seed_project(
        &pool,
        "p206-missing-verify",
        account,
        "full_autonomy",
        None,
        "dev",
    )
    .await;
    let missing_task = create_task(
        &service,
        missing_project,
        account,
        TaskKind::Implementation,
        "Missing verify config",
        at(0),
    )
    .await;
    let missing_claim = claim_next(
        &service,
        worker,
        missing_project,
        at(1),
        &[CommandKind::RunTask],
    )
    .await;
    let branch = format!("atrium/task-{missing_task}");
    complete_run_task(
        &service,
        &hook,
        &missing_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("missing verify config result");
    let missing_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(missing_task)
    .fetch_one(&pool)
    .await
    .expect("missing task");
    assert_eq!(missing_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        missing_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("configuration_failed")
    );
    assert_eq!(
        missing_row.get::<i32, _>("attempts_used"),
        0,
        "configuration failure consumes no attempt"
    );
    let missing_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(missing_claim.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .expect("missing run");
    assert_eq!(missing_run.get::<String, _>("status"), "failed");
    assert_eq!(
        missing_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("configuration")
    );
    assert_eq!(
        missing_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("configuration_failed")
    );
    let missing_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(missing_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(missing_merges, 0, "configuration failure never merges");
    let missing_approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE task_id = $1 AND verdict = 'approve'",
    )
    .bind(missing_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        missing_approvals, 0,
        "no fake approval on configuration failure"
    );

    // Reviewer malformed/mutated failure blocks without fake approval or consuming an attempt.
    let project = seed_project(
        &pool,
        "p206-reviewer-config",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let reviewer_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Reviewer failure",
        at(3),
    )
    .await;
    let reviewer_claim =
        claim_next(&service, worker, project, at(4), &[CommandKind::RunTask]).await;
    let mut reviewer_failure_result =
        approve_result(&format!("atrium/task-{reviewer_task}"), "verify.sh");
    // A reviewer that mutated the worktree reports both a dirty tree and the reviewer failure;
    // the configuration failure must win and block without consuming an attempt.
    reviewer_failure_result.dirty_tree = true;
    reviewer_failure_result.reviewer = Some(ReviewerOutcome {
        verdict: Some(WireVerdict::Approve),
        findings: Vec::new(),
        feedback: Some("Approved looks fine".to_owned()),
        summary: Some("Approved".to_owned()),
        failure: Some(CommandError {
            code: "reviewer_config_failed".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: "Reviewer modified worktree during review".to_owned(),
            details: serde_json::Map::new(),
        }),
        session_id: Some("rev_bad".to_owned()),
    });
    complete_run_task(
        &service,
        &hook,
        &reviewer_claim,
        CommandCompletionStatus::Succeeded,
        Some(reviewer_failure_result),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(5),
    )
    .await
    .expect("reviewer failure result");
    let reviewer_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(reviewer_task)
    .fetch_one(&pool)
    .await
    .expect("reviewer task");
    assert_eq!(reviewer_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        reviewer_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("reviewer_config_failed")
    );
    assert_eq!(reviewer_row.get::<i32, _>("attempts_used"), 0);
    let reviewer_run =
        sqlx::query("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(reviewer_claim.run.as_ref().expect("run").id)
            .fetch_one(&pool)
            .await
            .expect("reviewer run");
    assert_eq!(
        reviewer_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("configuration")
    );
    assert_eq!(
        reviewer_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("reviewer_config_failed")
    );
    let reviewer_approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE task_id = $1 AND verdict = 'approve'",
    )
    .bind(reviewer_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reviewer_approvals, 0);
    let reviewer_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(reviewer_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reviewer_merges, 0);
    let reviewer_evidence: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE task_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.evidence_recorded' LIMIT 1",
    )
    .bind(reviewer_task)
    .fetch_optional(&pool)
    .await
    .expect("reviewer evidence");
    let reviewer_evidence = reviewer_evidence.expect("reviewer evidence event");
    assert_eq!(
        reviewer_evidence["reviewer"]["failure"]["code"],
        "reviewer_config_failed"
    );

    // Reviewer outcome with no verdict and no failure (malformed output) also blocks safely.
    let malformed_reviewer_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Reviewer missing verdict",
        at(6),
    )
    .await;
    let malformed_reviewer_claim =
        claim_next(&service, worker, project, at(7), &[CommandKind::RunTask]).await;
    let mut missing_verdict_result = approve_result(
        &format!("atrium/task-{malformed_reviewer_task}"),
        "verify.sh",
    );
    missing_verdict_result.reviewer = Some(ReviewerOutcome {
        verdict: None,
        findings: Vec::new(),
        feedback: None,
        summary: None,
        failure: None,
        session_id: None,
    });
    complete_run_task(
        &service,
        &hook,
        &malformed_reviewer_claim,
        CommandCompletionStatus::Succeeded,
        Some(missing_verdict_result),
        None,
        None,
        Vec::new(),
        at(8),
    )
    .await
    .expect("missing verdict result");
    let mv_row = sqlx::query(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(malformed_reviewer_task)
    .fetch_one(&pool)
    .await
    .expect("missing verdict task");
    assert_eq!(mv_row.get::<String, _>("status"), "blocked");
    assert_eq!(
        mv_row
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("reviewer_config_failed")
    );
    assert_eq!(mv_row.get::<i32, _>("attempts_used"), 0);

    // Dirty tree is a task-attributable failure: consumes the attempt and returns Ready with feedback.
    let dirty_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Dirty tree",
        at(9),
    )
    .await;
    let dirty_claim = claim_next(&service, worker, project, at(10), &[CommandKind::RunTask]).await;
    let mut dirty_result = approve_result(&format!("atrium/task-{dirty_task}"), "verify.sh");
    dirty_result.dirty_tree = true;
    dirty_result.summary = Some("Untracked leftover file present".to_owned());
    complete_run_task(
        &service,
        &hook,
        &dirty_claim,
        CommandCompletionStatus::Succeeded,
        Some(dirty_result),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(11),
    )
    .await
    .expect("dirty tree result");
    let dirty_row = sqlx::query(
        "SELECT status, attempts_used, last_feedback_signature FROM tasks WHERE id = $1",
    )
    .bind(dirty_task)
    .fetch_one(&pool)
    .await
    .expect("dirty task");
    assert_eq!(dirty_row.get::<String, _>("status"), "ready");
    assert_eq!(dirty_row.get::<i32, _>("attempts_used"), 1);
    assert!(
        dirty_row
            .get::<Option<String>, _>("last_feedback_signature")
            .is_some()
    );
    let dirty_run = sqlx::query("SELECT failure_class, failure_reason FROM runs WHERE id = $1")
        .bind(dirty_claim.run.as_ref().expect("run").id)
        .fetch_one(&pool)
        .await
        .expect("dirty run");
    assert_eq!(
        dirty_run
            .get::<Option<String>, _>("failure_class")
            .as_deref(),
        Some("task_attributable")
    );
    assert_eq!(
        dirty_run
            .get::<Option<String>, _>("failure_reason")
            .as_deref(),
        Some("verify_dirty_tree")
    );
    let dirty_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(dirty_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(dirty_merges, 0);
    sqlx::query(
        "UPDATE worker_commands SET status = 'cancelled' WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(dirty_task)
    .execute(&pool)
    .await
    .expect("cancel dirty task retry command");

    // Malformed/mismatched result payload rolls back the command result without faking state.
    let malformed_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Malformed result",
        at(12),
    )
    .await;
    let malformed_claim =
        claim_next(&service, worker, project, at(13), &[CommandKind::RunTask]).await;
    let malformed_run = malformed_claim.run.as_ref().expect("run").id;
    let bad_result = service
        .complete_command(
            &CompleteCommandRequest {
                command_id: malformed_claim.command.id,
                worker_id: worker,
                lease_id: malformed_claim.lease_id,
                lease_token: malformed_claim.lease_token.clone(),
                idempotency_key: Some(malformed_claim.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(json!({
                    "target_branch": "dev",
                    "merged": true,
                    "merge_commit": "merge999"
                })),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: malformed_claim.command.started_at,
                finished_at: Some(at(14)),
                now: at(14),
            },
            &hook,
        )
        .await;
    assert!(matches!(bad_result, Err(QueueError::Validation(_))));
    let malformed_command = sqlx::query("SELECT status, result FROM worker_commands WHERE id = $1")
        .bind(malformed_claim.command.id)
        .fetch_one(&pool)
        .await
        .expect("malformed command");
    assert_eq!(malformed_command.get::<String, _>("status"), "running");
    assert!(
        malformed_command
            .get::<Option<Value>, _>("result")
            .is_none()
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM tasks WHERE id = $1",
            malformed_task
        )
        .await,
        "running"
    );
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM runs WHERE id = $1",
            malformed_run
        )
        .await,
        "starting"
    );
    let malformed_decisions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE task_id = $1")
            .bind(malformed_task)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(malformed_decisions, 0);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn merge_conflict_returns_task_ready_with_guidance_within_attempt_budget() {
    let Some(db) = migrated_test_db_or_skip("p206_merge_conflict_auto_retry").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-merge-auto@example.test").await;
    let project = seed_project(
        &pool,
        "p206-merge-auto",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-merge-auto-worker").await;
    let task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge conflict auto retry",
        at(0),
    )
    .await;
    let run_claim = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let branch = format!("atrium/task-{task}");
    complete_run_task(
        &service,
        &hook,
        &run_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("run_task success");
    let merge_claim = claim_next(&service, worker, project, at(3), &[CommandKind::MergeRun]).await;
    let run_id = run_claim.run.as_ref().expect("run").id;
    let conflict_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(branch.clone()),
        merge_commit: None,
        target_head: Some("devhead".to_owned()),
        merged: false,
        conflict: Some(GitConflictInfo {
            paths: vec!["src/lib.rs".to_owned()],
            message: Some("CONFLICT (content): Merge conflict in src/lib.rs".to_owned()),
        }),
        failure_reason: Some("merge_conflict".to_owned()),
        failure: None,
        post_merge_status: Some("target_unchanged".to_owned()),
    };
    complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Failed,
        Some(conflict_result),
        Some(CommandError {
            code: "merge_conflict".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: "Merge conflict in src/lib.rs".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(4),
    )
    .await
    .expect("merge conflict auto retry");
    let task_row = sqlx::query(
        "SELECT status, needs_attention_reason, retry_guidance FROM tasks WHERE id = $1",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .expect("task row");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert!(
        task_row
            .get::<Option<String>, _>("needs_attention_reason")
            .is_none()
    );
    let guidance = task_row
        .get::<Option<String>, _>("retry_guidance")
        .expect("retry guidance");
    assert!(guidance.contains("src/lib.rs"));
    let next_run_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task)
    .fetch_one(&pool)
    .await
    .expect("queued retry command");
    assert_eq!(next_run_commands, 1);
    let conflict_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.conflict' LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(&pool)
    .await
    .expect("conflict event");
    let conflict_event = conflict_event.expect("merge conflict event");
    assert_eq!(conflict_event["task_status"], "ready");
    assert!(conflict_event["next_command_id"].is_string());
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn merge_conflict_blocks_target_unchanged_and_merge_infra_retries() {
    let Some(db) = migrated_test_db_or_skip("p206_merge_conflict_and_infra_retry").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let hook = RunsCompletionHook::new();
    let account = seed_account(&pool, "p206-merge@example.test").await;
    let project = seed_project(
        &pool,
        "p206-merge",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p206-merge-worker").await;

    // Helper closure-like block to prepare an approved merge_run claim.
    let first_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge conflict",
        at(0),
    )
    .await;
    let first_claim = claim_next(&service, worker, project, at(1), &[CommandKind::RunTask]).await;
    let first_branch = format!("atrium/task-{first_task}");
    complete_run_task(
        &service,
        &hook,
        &first_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&first_branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(2),
    )
    .await
    .expect("run_task success");
    let merge_claim = claim_next(&service, worker, project, at(3), &[CommandKind::MergeRun]).await;
    assert_eq!(merge_claim.command.kind, CommandKind::MergeRun);
    let first_run_id = first_claim.run.as_ref().expect("run").id;

    // Succeeded merge result without merged=true/merge_commit is rejected and rolled back.
    let invalid_success = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(first_branch.clone()),
        merge_commit: None,
        target_head: Some("devhead".to_owned()),
        merged: false,
        conflict: None,
        failure_reason: None,
        failure: None,
        post_merge_status: Some("target_unchanged".to_owned()),
    };
    let rejected = complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Succeeded,
        Some(invalid_success),
        None,
        at(4),
    )
    .await;
    assert!(matches!(rejected, Err(QueueError::Validation(_))));
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", first_task).await,
        "review"
    );
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", first_run_id).await,
        "running"
    );
    let command_after_reject =
        sqlx::query("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(merge_claim.command.id)
            .fetch_one(&pool)
            .await
            .expect("merge command");
    assert_eq!(command_after_reject.get::<String, _>("status"), "running");
    assert!(
        command_after_reject
            .get::<Option<Value>, _>("result")
            .is_none()
    );

    // With the agent attempt budget already exhausted (attempts_used=1, max_attempts=1), a merge
    // conflict blocks the task and leaves the target branch state unchanged.
    set_task_limits(&pool, first_task, 1, 5).await;
    let conflict_result = MergeRunResult {
        target_branch: "dev".to_owned(),
        task_branch: Some(first_branch.clone()),
        merge_commit: None,
        target_head: Some("devhead".to_owned()),
        merged: false,
        conflict: Some(GitConflictInfo {
            paths: vec!["src/lib.rs".to_owned()],
            message: Some("CONFLICT (content): Merge conflict in src/lib.rs".to_owned()),
        }),
        failure_reason: Some("merge_conflict".to_owned()),
        failure: None,
        post_merge_status: Some("target_unchanged".to_owned()),
    };
    complete_merge_run(
        &service,
        &hook,
        &merge_claim,
        CommandCompletionStatus::Failed,
        Some(conflict_result),
        Some(CommandError {
            code: "merge_conflict".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: false,
            message: "Merge conflict in src/lib.rs".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(5),
    )
    .await
    .expect("merge conflict");
    let blocked = sqlx::query("SELECT status, needs_attention_reason FROM tasks WHERE id = $1")
        .bind(first_task)
        .fetch_one(&pool)
        .await
        .expect("blocked task");
    assert_eq!(blocked.get::<String, _>("status"), "blocked");
    assert_eq!(
        blocked
            .get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("merge_conflict")
    );
    let conflict_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(first_run_id)
        .fetch_one(&pool)
        .await
        .expect("conflict run");
    assert_eq!(conflict_run.get::<String, _>("status"), "failed");
    assert!(
        conflict_run
            .get::<Option<String>, _>("merge_commit")
            .is_none()
    );
    let conflict_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(first_run_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(conflict_merges, 1, "conflict does not enqueue a retry");
    let conflict_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.conflict' LIMIT 1",
    )
    .bind(first_run_id)
    .fetch_optional(&pool)
    .await
    .expect("conflict event");
    let conflict_event = conflict_event.expect("merge conflict event");
    assert_eq!(conflict_event["target_unchanged"], true);
    assert_eq!(conflict_event["conflict_paths"][0], "src/lib.rs");
    assert_eq!(
        column_string(
            &pool,
            "SELECT default_branch FROM projects WHERE id = $1",
            project
        )
        .await,
        "dev"
    );

    // Merge infrastructure failure retries on the infra budget without consuming an attempt.
    let retry_task = create_task(
        &service,
        project,
        account,
        TaskKind::Implementation,
        "Merge retry",
        at(6),
    )
    .await;
    set_task_limits(&pool, retry_task, 3, 2).await;
    let retry_run_claim =
        claim_next(&service, worker, project, at(7), &[CommandKind::RunTask]).await;
    let retry_branch = format!("atrium/task-{retry_task}");
    complete_run_task(
        &service,
        &hook,
        &retry_run_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(&retry_branch, "verify.sh")),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(8),
    )
    .await
    .expect("retry run_task success");
    let retry_run_id = retry_run_claim.run.as_ref().expect("run").id;
    let merge_retry_claim =
        claim_next(&service, worker, project, at(9), &[CommandKind::MergeRun]).await;
    complete_merge_run(
        &service,
        &hook,
        &merge_retry_claim,
        CommandCompletionStatus::Failed,
        None,
        Some(CommandError {
            code: "timeout".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "Merge command timed out".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(10),
    )
    .await
    .expect("merge infra failure");
    let retry_row =
        sqlx::query("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(retry_task)
            .fetch_one(&pool)
            .await
            .expect("retry task");
    assert_eq!(retry_row.get::<String, _>("status"), "review");
    assert_eq!(retry_row.get::<i32, _>("attempts_used"), 1);
    assert_eq!(retry_row.get::<i32, _>("infra_attempts"), 1);
    assert_eq!(
        column_string(&pool, "SELECT status FROM runs WHERE id = $1", retry_run_id).await,
        "running"
    );
    let retry_commands: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, status, idempotency_key FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run' ORDER BY created_at ASC, id ASC",
    )
    .bind(retry_run_id)
    .fetch_all(&pool)
    .await
    .expect("retry commands");
    assert_eq!(retry_commands.len(), 2);
    assert_eq!(retry_commands[0].1, "failed");
    assert_eq!(retry_commands[1].1, "queued");
    assert!(retry_commands[1].2.contains(":retry:"));
    let retry_claim = claim_next(&service, worker, project, at(11), &[CommandKind::MergeRun]).await;
    assert_eq!(retry_claim.command.id, retry_commands[1].0);
    complete_merge_run(
        &service,
        &hook,
        &retry_claim,
        CommandCompletionStatus::Succeeded,
        Some(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(retry_branch),
            merge_commit: Some("merge555".to_owned()),
            target_head: Some("dev666".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        }),
        None,
        at(12),
    )
    .await
    .expect("merge retry success");
    assert_eq!(
        column_string(&pool, "SELECT status FROM tasks WHERE id = $1", retry_task).await,
        "done"
    );
    let final_retry_run = sqlx::query("SELECT status, merge_commit FROM runs WHERE id = $1")
        .bind(retry_run_id)
        .fetch_one(&pool)
        .await
        .expect("final retry run");
    assert_eq!(final_retry_run.get::<String, _>("status"), "succeeded");
    assert_eq!(
        final_retry_run
            .get::<Option<String>, _>("merge_commit")
            .as_deref(),
        Some("merge555")
    );
    let retry_event: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'merge.retry_scheduled' LIMIT 1",
    )
    .bind(retry_run_id)
    .fetch_optional(&pool)
    .await
    .expect("retry event");
    assert!(retry_event.is_some());

    // Protected default branch (main) never auto-merges; task blocks for a human.
    let protected_project = seed_project(
        &pool,
        "p206-protected",
        account,
        "full_autonomy",
        Some("verify.sh"),
        "main",
    )
    .await;
    let protected_task = create_task(
        &service,
        protected_project,
        account,
        TaskKind::Implementation,
        "Protected target",
        at(13),
    )
    .await;
    let protected_claim = claim_next(
        &service,
        worker,
        protected_project,
        at(14),
        &[CommandKind::RunTask],
    )
    .await;
    complete_run_task(
        &service,
        &hook,
        &protected_claim,
        CommandCompletionStatus::Succeeded,
        Some(approve_result(
            &format!("atrium/task-{protected_task}"),
            "verify.sh",
        )),
        None,
        Some(sample_usage()),
        Vec::new(),
        at(15),
    )
    .await
    .expect("protected target result");
    assert_eq!(
        column_string(
            &pool,
            "SELECT status FROM tasks WHERE id = $1",
            protected_task
        )
        .await,
        "blocked"
    );
    let protected_merges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'merge_run'",
    )
    .bind(protected_task)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(protected_merges, 0, "main is never a merge target");
    db.cleanup().await.expect("cleanup");
}
