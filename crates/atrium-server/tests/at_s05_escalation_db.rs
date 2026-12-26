//! AT-S05 real-Postgres integration tests for optional bounded escalation:
//! disabled default, one transition persisted across restarts, repeated feedback, infrastructure
//! failure, unavailable model and insufficient remaining budget.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

mod p2_07_support;
mod support;

use atrium_contracts::domain::{
    FailureReason as WireFailureReason, ProtocolFailureClass, TaskKind as WireTaskKind,
};
use atrium_contracts::worker::{CommandError, RunTaskFailure, RunTaskResult, VerifyEvidence};
use atrium_core::{FailureReason, ReviewFeedbackLimits, TaskKind, TaskStatus};
use atrium_server::budgets::BudgetSpendCompletionHook;
use atrium_server::queue::{
    ClaimContext, ClaimedCommand, CommandCompletionHook, CommandCompletionStatus, CommandKind,
    CompleteCommandRequest, CompletionOutcome, CreateTaskInput, QueueActor, QueueService,
    QueueTaskRequest,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{seed_account, seed_project, seed_worker_at};
use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;
const ESCALATION_MODEL: &str = "anthropic/claude-opus-4";

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

// Establish both participants before taking a row lock or racing claims. A lazy
// connection handshake under load must not decide the order of the transactions.
async fn concurrent_claim_pool(url: &str) -> PgPool {
    sqlx::postgres::PgPoolOptions::new()
        .min_connections(2)
        .max_connections(2)
        .acquire_timeout(std::time::Duration::from_secs(5))
        .connect(url)
        .await
        .expect("establish both claim connections")
}

fn enabled_settings() -> Value {
    json!({
        "escalation": {
            "enabled": true,
            "model": ESCALATION_MODEL,
            "approved_models": [ESCALATION_MODEL],
            "estimated_cost_micros": 500_000
        }
    })
}

async fn configure_project(
    pool: &PgPool,
    project: Uuid,
    verify_command: Option<&str>,
    settings: Value,
) {
    sqlx::query("UPDATE projects SET verify_command = $2, settings = $3 WHERE id = $1")
        .bind(project)
        .bind(verify_command)
        .bind(Json(settings))
        .execute(pool)
        .await
        .expect("configure project");
}

async fn insert_budget_limit(
    pool: &PgPool,
    project: Uuid,
    task_id: Option<Uuid>,
    scope: &str,
    limit_micros: Option<i64>,
    limit_tokens: Option<i64>,
) {
    sqlx::query(
        "INSERT INTO budget_limits \
         (id, project_id, task_id, scope, limit_micros, limit_tokens) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task_id)
    .bind(scope)
    .bind(limit_micros)
    .bind(limit_tokens)
    .execute(pool)
    .await
    .expect("insert budget limit");
}

async fn insert_token_spend(
    pool: &PgPool,
    project: Uuid,
    task_id: Uuid,
    tokens_in: i64,
    tokens_out: i64,
    at: OffsetDateTime,
    label: &str,
) {
    sqlx::query(
        "INSERT INTO spend_ledger \
         (id, project_id, task_id, source, idempotency_key, bucket_date, cost_micros, \
          tokens_in, tokens_out, cost_known, tokens_known, occurred_at) \
         VALUES ($1, $2, $3, 'adjustment', $4, $5, 0, $6, $7, true, true, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task_id)
    .bind(format!("ats05-{label}-{}", Uuid::now_v7()))
    .bind(at.date())
    .bind(tokens_in)
    .bind(tokens_out)
    .bind(at)
    .execute(pool)
    .await
    .expect("insert token spend");
}

async fn priced_reservation_count(pool: &PgPool, project: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND cost_micros > 0",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("budget reservation count")
}

async fn bind_worker_to_project(pool: &PgPool, worker: Uuid, project: Uuid, owner: Uuid) {
    let token_id = Uuid::now_v7();
    let prefix = format!("atr_agt_{}", &token_id.simple().to_string()[..8]);
    sqlx::query(
        "INSERT INTO agent_tokens \
         (id, name, token_hash, token_prefix, scopes, created_by, worker_id, created_at, updated_at) \
         VALUES ($1, 'AT-S05 escalation worker token', $2, $3, $4, $5, $6, now(), now())",
    )
    .bind(token_id)
    .bind(format!("ats05-hash-{token_id}"))
    .bind(prefix)
    .bind(vec!["worker:claim".to_owned()])
    .bind(owner)
    .bind(worker)
    .execute(pool)
    .await
    .expect("insert worker agent token");
    sqlx::query(
        "INSERT INTO agent_token_projects (token_id, project_id, created_at) \
         VALUES ($1, $2, now())",
    )
    .bind(token_id)
    .bind(project)
    .execute(pool)
    .await
    .expect("bind worker token to project");
}

async fn seed_model_worker(
    pool: &PgPool,
    key: &str,
    project: Uuid,
    owner: Uuid,
    models: &[&str],
) -> Uuid {
    let worker = seed_worker_at(pool, key, at(0)).await;
    // Every test worker can execute the normal phases. The fixture parameter
    // varies the additional models available for an approved escalation.
    let mut models = models.to_vec();
    for default in ["deepseek/deepseek-flash", "openai/gpt-6.3-astra#high"] {
        if !models.contains(&default) {
            models.push(default);
        }
    }
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(Json(json!({
            "command_kinds": ["run_task"],
            "opencode": {
                "version": "0.15.2",
                "models": models,
            }
        })))
        .execute(pool)
        .await
        .expect("update worker model capabilities");
    bind_worker_to_project(pool, worker, project, owner).await;
    worker
}

// Two simultaneous tasks require independent programmer desks as well as worker slots.
async fn add_second_desk(pool: &PgPool, project: Uuid) {
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status)
                 VALUES ($1, $2, 'programmer', 'Second programmer', 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
}

async fn create_queued_task(
    service: &QueueService,
    project: Uuid,
    owner: Uuid,
    title: &str,
    now: OffsetDateTime,
) -> Uuid {
    let task = service
        .create_task(&CreateTaskInput {
            project_id: project,
            parent_id: None,
            team_id: None,
            required_capabilities: Vec::new(),
            title: title.to_owned(),
            description: Some("AT-S05 escalation test task".to_owned()),
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Verify passes and reviewer approves.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create task");
    service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("queue task");
    task.id
}

async fn try_claim_next(
    service: &QueueService,
    worker: Uuid,
    project: Uuid,
    now: OffsetDateTime,
) -> Option<ClaimedCommand> {
    service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now,
        })
        .await
        .expect("claim")
}

async fn claim_next(
    service: &QueueService,
    worker: Uuid,
    project: Uuid,
    now: OffsetDateTime,
) -> ClaimedCommand {
    try_claim_next(service, worker, project, now)
        .await
        .expect("claimed command")
}

async fn unconsumed_escalated_run_id(pool: &PgPool, task_id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT escalated_run_id FROM task_escalations WHERE task_id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("escalation consumption state")
}

async fn queued_run_task_count(pool: &PgPool, task_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands \
         WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("queued run_task count")
}

fn verify_failure_result(output: &str) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some("atrium/task-escalation".to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: Vec::new(),
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: None,
        verify: Some(VerifyEvidence {
            command: "cargo test".to_owned(),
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
        summary: Some("Verify failed".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    }
}

async fn complete_result(
    service: &QueueService,
    hook: &dyn CommandCompletionHook,
    claimed: &ClaimedCommand,
    status: CommandCompletionStatus,
    result: Option<RunTaskResult>,
    error: Option<CommandError>,
    now: OffsetDateTime,
) -> CompletionOutcome {
    let result_value = result.map(|value| serde_json::to_value(value).expect("result json"));
    let error_value = error.map(|value| serde_json::to_value(value).expect("error json"));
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
                started_at: claimed.command.started_at.or(Some(now)),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
        .expect("complete command")
}

async fn task_status(pool: &PgPool, task_id: Uuid) -> TaskStatus {
    let raw: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("task status");
    match raw.as_str() {
        "ready" => TaskStatus::Ready,
        "blocked" => TaskStatus::Blocked,
        "running" => TaskStatus::Running,
        other => panic!("unexpected task status {other}"),
    }
}

async fn escalation_count(pool: &PgPool, task_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM task_escalations WHERE task_id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("escalation count")
}

async fn skip_event_reason(pool: &PgPool, run_id: Uuid) -> Option<String> {
    sqlx::query_scalar(
        "SELECT payload->>'reason' FROM events \
         WHERE run_id = $1 AND type = 'run.event' \
           AND payload->>'event_type' = 'run.escalation_skipped' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await
    .expect("skip event")
    .flatten()
}

async fn run_escalation(
    pool: &PgPool,
    run_id: Uuid,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<Uuid>,
) {
    let row = sqlx::query(
        "SELECT escalation_reason, escalation_failure_reason, escalation_hypothesis, \
         escalation_model, escalation_estimated_cost_micros, escalation_trigger_run_id \
         FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(pool)
    .await
    .expect("run escalation columns");
    (
        row.try_get("escalation_reason").expect("reason"),
        row.try_get("escalation_failure_reason")
            .expect("failure reason"),
        row.try_get("escalation_hypothesis").expect("hypothesis"),
        row.try_get("escalation_model").expect("model"),
        row.try_get("escalation_estimated_cost_micros")
            .expect("cost"),
        row.try_get("escalation_trigger_run_id").expect("trigger"),
    )
}

/// verifies legacy `RunTaskResult` construction compiles with the current contract; also guards
/// against accidentally dropping the additive model override field from `RunTaskTask`.
#[test]
fn run_task_task_contract_carries_optional_model_override() {
    let task = atrium_contracts::worker::RunTaskTask {
        title: "Escalated".to_owned(),
        description: String::new(),
        kind: WireTaskKind::Implementation,
        priority: 0,
        role_key: None,
        acceptance_criteria: None,
        retry_guidance: None,
        model: Some(ESCALATION_MODEL.to_owned()),
        run_attempt: 2,
        attempts_used: 1,
        max_attempts: 3,
    };
    assert_eq!(task.model.as_deref(), Some(ESCALATION_MODEL));
    assert_eq!(
        atrium_contracts::validation::Validate::validation_issues(&task),
        Vec::new()
    );
}

#[tokio::test]
async fn reviewer_rejection_after_successful_verify_stays_on_normal_model() {
    let Some(db) = migrated_test_db_or_skip("ats05_review_reject").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-review@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-review", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker =
        seed_model_worker(&pool, "review-worker", project, owner, &[ESCALATION_MODEL]).await;
    let service = QueueService::new(pool.clone());
    let task = create_queued_task(&service, project, owner, "Review rejected", at(0)).await;
    let first = claim_next(&service, worker, project, at(1)).await;
    let mut result = verify_failure_result("all tests passed");
    result.verify.as_mut().unwrap().exit_code = Some(0);
    result.reviewer = Some(atrium_contracts::worker::ReviewerOutcome {
        verdict: Some(atrium_contracts::domain::ReviewVerdict::Reject),
        feedback: Some("parser drops the last token in a quoted string".to_owned()),
        findings: vec![],
        summary: None,
        failure: None,
        session_id: None,
        model: None,
    });
    complete_result(
        &service,
        &BudgetSpendCompletionHook::new(),
        &first,
        CommandCompletionStatus::Succeeded,
        Some(result),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task).await, 0);
    let reason: String = sqlx::query_scalar("SELECT failure_reason FROM runs WHERE id=$1")
        .bind(first.run.unwrap().id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(reason, "review_rejected");
    assert!(
        claim_next(&service, worker, project, at(3))
            .await
            .run
            .unwrap()
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn disabled_policy_keeps_normal_retry_without_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_disabled_policy").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-disabled@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-disabled", owner).await;
    configure_project(&pool, project, Some("cargo test"), json!({})).await;
    let worker = seed_worker_at(&pool, "ats05-disabled-worker", at(0)).await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Disabled policy task", at(0)).await;

    let claimed = claim_next(&service, worker, project, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("assertion failed: parser")),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, failure, hypothesis, model, cost, trigger) = run_escalation(&pool, run_id).await;
    assert!(reason.is_none());
    assert!(failure.is_none());
    assert!(hypothesis.is_none());
    assert!(model.is_none());
    assert!(cost.is_none());
    assert!(trigger.is_none());

    let next = claim_next(&service, worker, project, at(3)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.attempt_number, 2);
    assert!(next_run.escalation_model.is_none());
}

#[tokio::test]
async fn verify_existing_does_not_consume_or_replace_a_pending_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_adopt_pending").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "ats05-pending@example.test", "owner").await;
    let project = seed_project(pool, "ats05-adopt-pending", owner).await;
    configure_project(pool, project, Some("cargo test"), enabled_settings()).await;
    let worker =
        seed_model_worker(pool, "adopt-pending", project, owner, &[ESCALATION_MODEL]).await;
    let service = QueueService::new(pool.clone());
    let task = create_queued_task(&service, project, owner, "Waiting for escalation", at(0)).await;
    let first = claim_next(&service, worker, project, at(1)).await;
    let mut failure = verify_failure_result("assertion failed at src/parser.rs:42: left != right");
    failure.branch_name = Some(format!("atrium/task-{task}"));
    complete_result(
        &service,
        &BudgetSpendCompletionHook::new(),
        &first,
        CommandCompletionStatus::Succeeded,
        Some(failure),
        None,
        at(2),
    )
    .await;
    let (retry, revision): (Uuid, i64) = sqlx::query_as(
        "SELECT retry_command_id, retry_revision FROM task_escalations WHERE task_id=$1
         AND escalated_run_id IS NULL AND invalidated_at IS NULL",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    // Let even the previous command's recorded lease deadline pass. Only the
    // pending escalation should prevent adoption here.
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(at(180)));
    let app = p2_07_support::TestApp::with_clock(&db, 1024 * 1024, clock);
    let session = p2_07_support::login(&app, "ats05-pending@example.test").await;
    let response = p2_07_support::send_json(
        &app, axum::http::Method::POST, &format!("/api/v1/tasks/{task}/verify-existing"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":revision,"commit_sha":"a".repeat(40),"evidence_ref":"ticket:12"})),
    ).await;
    assert_eq!(response.status, 409, "{}", response.text);
    let second = claim_next(&service, worker, project, at(181)).await;
    assert_eq!(second.command.id, retry);
    assert!(second.command.payload.get("verify_existing_sha").is_none());
    assert_eq!(
        second.run.unwrap().escalation_model.as_deref(),
        Some(ESCALATION_MODEL)
    );
}

#[tokio::test]
async fn enabled_policy_escalates_once_persists_reason_cost_and_survives_restart() {
    let Some(db) = migrated_test_db_or_skip("ats05_enabled_one_transition").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-once@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-once", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-once-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Escalating task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "assertion failed at src/parser.rs:42: left != right",
        )),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let escalation = sqlx::query(
        "SELECT reason, failure_reason, hypothesis, to_model, estimated_cost_micros, trigger_run_id \
         FROM task_escalations WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("escalation row");
    let reason: String = escalation.try_get("reason").expect("reason");
    let failure_reason: String = escalation.try_get("failure_reason").expect("failure");
    let hypothesis: String = escalation.try_get("hypothesis").expect("hypothesis");
    let to_model: String = escalation.try_get("to_model").expect("model");
    let estimated_cost: i64 = escalation.try_get("estimated_cost_micros").expect("cost");
    let trigger_run_id: Uuid = escalation.try_get("trigger_run_id").expect("trigger");
    assert_eq!(reason, "new_hypothesis_after_substantive_failure");
    assert_eq!(failure_reason, FailureReason::VerifyFailed.as_str());
    assert_ne!(hypothesis, "");
    assert_eq!(to_model, ESCALATION_MODEL);
    assert_eq!(estimated_cost, 500_000);
    assert_eq!(trigger_run_id, first_run_id);

    let (run_reason, run_failure, run_hypothesis, run_model, run_cost, run_trigger) =
        run_escalation(&pool, first_run_id).await;
    assert_eq!(run_reason.as_deref(), Some(reason.as_str()));
    assert_eq!(run_failure.as_deref(), Some("verify_failed"));
    assert_eq!(run_hypothesis.as_deref(), Some(hypothesis.as_str()));
    assert_eq!(run_model.as_deref(), Some(ESCALATION_MODEL));
    assert_eq!(run_cost, Some(500_000));
    assert_eq!(run_trigger, Some(first_run_id));

    let escalated_event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'run.event' \
         AND payload->>'event_type' = 'run.escalated'",
    )
    .bind(first_run_id)
    .fetch_one(&pool)
    .await
    .expect("escalated event count");
    assert_eq!(escalated_event_count, 1);
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'run.escalation_recorded' \
         AND target_id = $1",
    )
    .bind(first_run_id)
    .fetch_one(&pool)
    .await
    .expect("audit count");
    assert_eq!(audit_count, 1);

    // Simulate a server restart: fresh service and hook instances over the same durable database.
    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook = BudgetSpendCompletionHook::new();
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert_eq!(
        second_run.escalation_model.as_deref(),
        Some(ESCALATION_MODEL)
    );
    assert_eq!(
        second_run.escalation_reason.as_deref(),
        Some(reason.as_str())
    );
    assert_eq!(
        second_run.escalation_failure_reason,
        Some(FailureReason::VerifyFailed)
    );
    assert_eq!(
        second_run.escalation_hypothesis.as_deref(),
        Some(hypothesis.as_str())
    );
    assert_eq!(second_run.escalation_estimated_cost_micros, Some(500_000));
    assert_eq!(second_run.escalation_trigger_run_id, Some(first_run_id));
    let escalated_run_id: Option<Uuid> =
        sqlx::query_scalar("SELECT escalated_run_id FROM task_escalations WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .expect("escalated run id");
    assert_eq!(escalated_run_id, Some(second_run.id));

    let reservations: Vec<(Option<Uuid>,String,i64)> = sqlx::query_as(
        "SELECT run_id, phase, cost_micros FROM budget_reservations WHERE task_id = $1 AND status = 'active'",
    ).bind(task_id).fetch_all(&pool).await.unwrap();
    assert_eq!(
        reservations,
        vec![(Some(second_run.id), "run".to_owned(), 500_000)]
    );

    // A second substantive failure after restart with a new hypothesis must never create a second
    // escalation row or transition; the normal review/attempt policy still applies.
    let mut result = verify_failure_result("different failure: src/lexer.rs:7 missing token");
    result.agent = Some(atrium_contracts::worker::AgentRunStats {
        session_id: None,
        model: Some(ESCALATION_MODEL.to_owned()),
        duration_ms: Some(5),
        usage: atrium_contracts::common::TokenUsage {
            input_tokens: 60,
            output_tokens: 40,
            cost_micros: 123_456,
        },
        stats: serde_json::Map::new(),
    });
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(result),
        None,
        at(4),
    )
    .await;
    let settled: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger WHERE run_id=$1",
    )
    .bind(second_run.id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(settled, vec![(123_456, 60, 40)]);
    let status: String =
        sqlx::query_scalar("SELECT status FROM budget_reservations WHERE run_id=$1")
            .bind(second_run.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "consumed");
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(
        skip_event_reason(&pool, second_run.id).await.as_deref(),
        Some("already_escalated")
    );

    // One-time consumption: the following normal attempt must not inherit the escalated model or
    // escalation context again.
    let third = claim_next(&restarted_service, worker, project, at(5)).await;
    let third_run = third.run.as_ref().expect("third run");
    assert_eq!(third_run.attempt_number, 3);
    assert!(third_run.escalation_model.is_none());
    assert!(third_run.escalation_reason.is_none());
    assert!(third_run.escalation_failure_reason.is_none());
    assert!(third_run.escalation_hypothesis.is_none());
    assert!(third_run.escalation_estimated_cost_micros.is_none());
    assert!(third_run.escalation_trigger_run_id.is_none());
    let escalated_run_id_after: Option<Uuid> =
        sqlx::query_scalar("SELECT escalated_run_id FROM task_escalations WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .expect("escalated run id after third claim");
    assert_eq!(escalated_run_id_after, Some(second_run.id));
}

#[tokio::test]
async fn heterogeneous_workers_route_escalation_only_to_compatible_claim_once() {
    let Some(db) = migrated_test_db_or_skip("ats05_heterogeneous_workers").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-het@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-het", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;

    // A busy model-capable worker (its only slot is held by an unrelated run), an idle worker that
    // cannot run the approved stronger model, and an idle compatible worker that claims after a
    // simulated server restart.
    let busy_capable = seed_model_worker(
        &pool,
        "ats05-het-busy-capable",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let idle_incompatible = seed_model_worker(
        &pool,
        "ats05-het-idle-incompatible",
        project,
        owner,
        &["anthropic/claude-sonnet-4"],
    )
    .await;
    let compatible = seed_model_worker(
        &pool,
        "ats05-het-compatible",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    add_second_desk(&pool, project).await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();

    let filler_task_id =
        create_queued_task(&service, project, owner, "Busy filler task", at(0)).await;
    let filler = claim_next(&service, busy_capable, project, at(1)).await;
    assert_eq!(filler.command.task_id, Some(filler_task_id));

    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Heterogeneous escalation task",
        at(1),
    )
    .await;
    let first = claim_next(&service, idle_incompatible, project, at(2)).await;
    assert_eq!(first.command.task_id, Some(task_id));
    let first_run_id = first.run.as_ref().expect("first run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "heterogeneous failure: src/parser.rs:9 unexpected token",
        )),
        None,
        at(3),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);
    let (_, _, _, model, _, _) = run_escalation(&pool, first_run_id).await;
    assert_eq!(model.as_deref(), Some(ESCALATION_MODEL));

    // The idle incompatible worker must not claim the escalated retry or consume the durable
    // escalation marker; the command stays queued for an eligible worker.
    let incompatible_claim = try_claim_next(&service, idle_incompatible, project, at(4)).await;
    assert!(
        incompatible_claim.is_none(),
        "incompatible worker claimed the escalated command"
    );
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);
    assert_eq!(queued_run_task_count(&pool, task_id).await, 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM runs WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .expect("run count"),
        1
    );

    // The model-capable worker is still busy with its active lease (expires at at(1) + lease TTL),
    // so it cannot claim or consume the escalation either.
    let busy_claim = try_claim_next(&service, busy_capable, project, at(5)).await;
    assert!(busy_claim.is_none(), "busy worker exceeded its capacity");
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);
    assert_eq!(queued_run_task_count(&pool, task_id).await, 1);

    // Fresh service instances simulate a server restart; the compatible worker claims the single
    // escalated transition exactly once.
    let restarted_service = QueueService::new(pool.clone());
    let escalated = claim_next(&restarted_service, compatible, project, at(6)).await;
    assert_eq!(escalated.command.task_id, Some(task_id));
    let escalated_run = escalated.run.as_ref().expect("escalated run");
    assert_eq!(escalated_run.attempt_number, 2);
    assert_eq!(
        escalated_run.escalation_model.as_deref(),
        Some(ESCALATION_MODEL)
    );
    assert_eq!(
        escalated_run.escalation_reason.as_deref(),
        Some("new_hypothesis_after_substantive_failure")
    );
    assert_eq!(
        escalated_run.escalation_failure_reason,
        Some(FailureReason::VerifyFailed)
    );
    assert_eq!(
        escalated_run.escalation_estimated_cost_micros,
        Some(500_000)
    );
    assert_eq!(escalated_run.escalation_trigger_run_id, Some(first_run_id));
    assert_eq!(
        unconsumed_escalated_run_id(&pool, task_id).await,
        Some(escalated_run.id)
    );
    assert_eq!(queued_run_task_count(&pool, task_id).await, 0);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM runs WHERE task_id = $1 AND escalation_model = $2 \
             AND id <> escalation_trigger_run_id"
        )
        .bind(task_id)
        .bind(ESCALATION_MODEL)
        .fetch_one(&pool)
        .await
        .expect("escalated run count"),
        1
    );

    // Even another compatible worker cannot receive a second escalated copy after the restart.
    let other_compatible = seed_model_worker(
        &pool,
        "ats05-het-other-compatible",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    assert!(
        try_claim_next(&restarted_service, other_compatible, project, at(7))
            .await
            .is_none()
    );
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM runs WHERE task_id = $1 AND escalation_model = $2 \
             AND id <> escalation_trigger_run_id"
        )
        .bind(task_id)
        .bind(ESCALATION_MODEL)
        .fetch_one(&pool)
        .await
        .expect("escalated run count after second claim"),
        1
    );
}

#[tokio::test]
async fn busy_model_worker_with_idle_incompatible_worker_skips_for_capacity() {
    check_busy_model_capacity(false).await;
}

#[tokio::test]
async fn expired_inflated_lease_releases_escalation_capacity_before_recovery() {
    check_busy_model_capacity(true).await;
}

async fn check_busy_model_capacity(expired: bool) {
    let Some(db) = migrated_test_db_or_skip("ats05_capacity_heterogeneous").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-capacity@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-capacity", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;

    let busy_capable = seed_model_worker(
        &pool,
        "ats05-capacity-busy-capable",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let idle_incompatible = seed_model_worker(
        &pool,
        "ats05-capacity-idle-incompatible",
        project,
        owner,
        &["anthropic/claude-sonnet-4"],
    )
    .await;
    add_second_desk(&pool, project).await;
    let service = QueueService::with_config(
        pool.clone(),
        atrium_server::queue::QueueConfig {
            lease_ttl: time::Duration::seconds(30),
            recover_expired_before_claim: false,
            ..Default::default()
        },
    );
    let hook = BudgetSpendCompletionHook::new();

    let filler_task_id =
        create_queued_task(&service, project, owner, "Busy capable filler", at(0)).await;
    let filler = claim_next(&service, busy_capable, project, at(1)).await;
    assert_eq!(filler.command.task_id, Some(filler_task_id));
    if expired {
        let changed = sqlx::query(
            "UPDATE worker_commands SET updated_at = $1::timestamptz - interval '31 seconds',
             lease_expires_at = $1::timestamptz + interval '1 day' WHERE id = $2",
        )
        .bind(at(3))
        .bind(filler.command.id)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(changed.rows_affected(), 1);
    }

    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "No compatible capacity task",
        at(1),
    )
    .await;
    let first = claim_next(&service, idle_incompatible, project, at(2)).await;
    assert_eq!(first.command.task_id, Some(task_id));
    let first_run_id = first.run.as_ref().expect("first run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "parser failure while model-capable worker is busy",
        )),
        None,
        at(3),
    )
    .await;

    if expired {
        assert_eq!(escalation_count(&pool, task_id).await, 1);
        let next = claim_next(&service, busy_capable, project, at(4)).await;
        assert_eq!(next.command.task_id, Some(task_id));
        assert_eq!(
            next.run.unwrap().escalation_model.as_deref(),
            Some(ESCALATION_MODEL)
        );
        return;
    }
    // The idle incompatible worker cannot execute the approved stronger model, so the only
    // model-capable worker's occupied slot means there is no escalation capacity.
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, _, _, model, _, _) = run_escalation(&pool, first_run_id).await;
    assert!(reason.is_none());
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("capacity_unavailable")
    );

    let next = claim_next(&service, idle_incompatible, project, at(4)).await;
    assert!(
        next.run
            .as_ref()
            .expect("next run")
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn repeated_feedback_is_still_blocked_by_review_policy_without_second_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_repeated_feedback").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-repeat@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-repeat", owner).await;
    // First failure happens while escalation is still disabled so the repeated feedback itself is
    // what is being tested against the review limits once the policy is enabled.
    configure_project(&pool, project, Some("cargo test"), json!({})).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-repeat-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Repeated feedback task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("same verify failure text")),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);

    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let second = claim_next(&service, worker, project, at(3)).await;
    let second_run_id = second.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("same verify failure text")),
        None,
        at(4),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Blocked);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    assert_eq!(
        skip_event_reason(&pool, second_run_id).await.as_deref(),
        Some("retry_limit_exhausted")
    );
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("active commands");
    assert_eq!(active_commands, 0);
}

#[tokio::test]
async fn infrastructure_failure_does_not_escalate() {
    let Some(db) = migrated_test_db_or_skip("ats05_infrastructure").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-infra@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-infra", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-infra-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Infra failure task", at(0)).await;

    let claimed = claim_next(&service, worker, project, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Failed,
        None,
        Some(CommandError {
            code: "timeout".to_owned(),
            classification: ProtocolFailureClass::Infrastructure,
            retryable: true,
            message: "worker timed out".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, _, _, model, _, _) = run_escalation(&pool, run_id).await;
    assert!(reason.is_none());
    assert!(model.is_none());

    let next = claim_next(&service, worker, project, at(3)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert!(next_run.escalation_model.is_none());
}

#[tokio::test]
async fn timed_out_verification_with_substantive_partial_output_never_escalates_and_preserves_infrastructure_accounting()
 {
    for label in [
        "failed_result_timeout",
        "succeeded_envelope_timeout",
        "mislabeled_verify_failed_timeout",
    ] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_verify_timeout_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-timeout-{label}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-timeout-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-timeout-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id =
            create_queued_task(&service, project, owner, "Verify timeout task", at(0)).await;

        let claimed = claim_next(&service, worker, project, at(1)).await;
        let run_id = claimed.run.as_ref().expect("run").id;
        // Timed-out verification may contain substantive partial output. It is still an
        // infrastructure timeout: it must never trigger escalation or spend a task attempt.
        let mut timed_out = verify_failure_result(
            "thread 'parser_tests' panicked: assertion failed while parsing dotted keys",
        );
        let verify = timed_out.verify.as_mut().expect("verify evidence");
        verify.timed_out = true;
        verify.exit_code = None;
        let (status, failure, error) = match label {
            "failed_result_timeout" => {
                timed_out.failure = Some(RunTaskFailure {
                    reason: WireFailureReason::Timeout,
                    classification: ProtocolFailureClass::Infrastructure,
                    message: "Project verify command timed out after 120000 ms.".to_owned(),
                    diagnostics: serde_json::Map::new(),
                    retryable: true,
                });
                (
                    CommandCompletionStatus::Failed,
                    Some(timed_out),
                    Some(CommandError {
                        code: "timeout".to_owned(),
                        classification: ProtocolFailureClass::Infrastructure,
                        retryable: true,
                        message: "Project verify command timed out after 120000 ms.".to_owned(),
                        details: serde_json::Map::new(),
                    }),
                )
            }
            "succeeded_envelope_timeout" => {
                (CommandCompletionStatus::Succeeded, Some(timed_out), None)
            }
            "mislabeled_verify_failed_timeout" => {
                timed_out.failure = Some(RunTaskFailure {
                    reason: WireFailureReason::VerifyFailed,
                    classification: ProtocolFailureClass::Task,
                    message: "verify failed".to_owned(),
                    diagnostics: serde_json::Map::new(),
                    retryable: true,
                });
                (
                    CommandCompletionStatus::Failed,
                    Some(timed_out),
                    Some(CommandError {
                        code: "verify_failed".to_owned(),
                        classification: ProtocolFailureClass::Task,
                        retryable: true,
                        message: "verify failed".to_owned(),
                        details: serde_json::Map::new(),
                    }),
                )
            }
            other => panic!("unexpected verify timeout variant {other}"),
        };
        complete_result(&service, &hook, &claimed, status, failure, error, at(2)).await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 0);
        let (reason, failure_reason, hypothesis, model, cost, trigger) =
            run_escalation(&pool, run_id).await;
        assert!(reason.is_none(), "timeout must not escalate ({label})");
        assert!(failure_reason.is_none());
        assert!(hypothesis.is_none());
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, run_id).await,
            None,
            "infrastructure timeout must not emit an escalation skip ({label})"
        );
        let (attempts_used, infra_attempts): (i32, i32) =
            sqlx::query_as("SELECT attempts_used, infra_attempts FROM tasks WHERE id = $1")
                .bind(task_id)
                .fetch_one(&pool)
                .await
                .expect("task attempt accounting");
        assert_eq!(
            attempts_used, 0,
            "verify timeout must preserve the refunded task attempt ({label})"
        );
        assert_eq!(
            infra_attempts, 1,
            "verify timeout must consume the infrastructure retry budget ({label})"
        );
        let run_reason: Option<String> =
            sqlx::query_scalar("SELECT failure_reason FROM runs WHERE id = $1")
                .bind(run_id)
                .fetch_one(&pool)
                .await
                .expect("run failure reason");
        assert_eq!(run_reason.as_deref(), Some("timeout"), "{label}");

        let next = claim_next(&service, worker, project, at(3)).await;
        let next_run = next.run.as_ref().expect("next run");
        // The replacement run is the second run ordinal, while the task-level attempts_used
        // counter stays refunded and only infra_attempts advances.
        assert_eq!(next_run.attempt_number, 2, "{label}");
        assert!(next_run.escalation_model.is_none());
    }
}

#[tokio::test]
async fn repeated_failed_verification_evidence_on_non_verification_task_failures_never_escalates() {
    let Some(db) = migrated_test_db_or_skip("ats05_repeated_verify_evidence_nonverify").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-nonverify-repeat@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-nonverify-repeat", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-nonverify-repeat-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Non-verification failure with repeated verify evidence task",
        at(0),
    )
    .await;

    let repeated_verify_output =
        "assertion failed: repeated verification evidence attached to an agent failure";
    let mut first_run_id = None;
    for (index, message) in [
        "agent failed while applying the first implementation patch",
        "agent failed while applying the second implementation patch",
    ]
    .into_iter()
    .enumerate()
    {
        let now = at(1 + i64::try_from(index).expect("index") * 2);
        let claimed = claim_next(&service, worker, project, now).await;
        let run_id = claimed.run.as_ref().expect("run").id;
        if index == 0 {
            first_run_id = Some(run_id);
        }
        let mut failed = verify_failure_result(repeated_verify_output);
        // The verification failed, but the run failure itself is a non-verification task failure
        // (agent/OpenCode error). Failed verification evidence attached to that unrelated failure
        // must never become an escalation hypothesis, including when the exact same evidence is
        // attached repeatedly across attempts.
        failed.failure = Some(RunTaskFailure {
            reason: WireFailureReason::OpencodeFailed,
            classification: ProtocolFailureClass::Task,
            message: message.to_owned(),
            diagnostics: serde_json::Map::new(),
            retryable: true,
        });
        complete_result(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(failed),
            None,
            now + time::Duration::seconds(1),
        )
        .await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 0);
        let (reason, failure_reason, hypothesis, model, cost, trigger) =
            run_escalation(&pool, run_id).await;
        assert!(reason.is_none());
        assert!(failure_reason.is_none());
        assert!(hypothesis.is_none());
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, run_id).await.as_deref(),
            Some("hypothesis_missing"),
            "non-verification failure must not escalate from attached verify evidence (attempt {})",
            index + 1
        );
    }
    let first_run_id = first_run_id.expect("first run id");
    assert!(first_run_id != Uuid::nil());
    let next = claim_next(&service, worker, project, at(6)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.attempt_number, 3);
    assert!(next_run.escalation_model.is_none());
}

#[tokio::test]
async fn approved_but_unavailable_model_skips_escalation_with_reason() {
    let Some(db) = migrated_test_db_or_skip("ats05_model_unavailable").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-model@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-model", owner).await;
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "model": ESCALATION_MODEL,
                "approved_models": [ESCALATION_MODEL],
                "estimated_cost_micros": 0
            }
        }),
    )
    .await;
    // The target model is approved by policy, but the active worker only advertises another model.
    // Availability is independent from project approval and fails closed.
    let worker = seed_model_worker(
        &pool,
        "ats05-model-worker",
        project,
        owner,
        &["anthropic/claude-sonnet-4"],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Unavailable model task", at(0)).await;

    let claimed = claim_next(&service, worker, project, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("lexer failure")),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (_, _, _, model, _, _) = run_escalation(&pool, run_id).await;
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, run_id).await.as_deref(),
        Some("model_unavailable")
    );

    let next = claim_next(&service, worker, project, at(3)).await;
    assert!(
        next.run
            .as_ref()
            .expect("next run")
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn unapproved_model_skips_escalation_even_when_worker_advertises_it() {
    let Some(db) = migrated_test_db_or_skip("ats05_model_unapproved").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-unapproved@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-unapproved", owner).await;
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "model": ESCALATION_MODEL,
                "approved_models": ["anthropic/claude-sonnet-4"],
                "estimated_cost_micros": 0
            }
        }),
    )
    .await;
    let worker = seed_model_worker(
        &pool,
        "ats05-unapproved-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Unapproved model task", at(0)).await;

    let claimed = claim_next(&service, worker, project, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("lexer failure")),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    assert_eq!(
        skip_event_reason(&pool, run_id).await.as_deref(),
        Some("model_unavailable")
    );
}

#[tokio::test]
async fn persisted_non_consecutive_repeated_hypothesis_skips_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_hypothesis_novelty").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-novelty@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-novelty", owner).await;
    // Seed persisted feedback history A, B while escalation is disabled, then enable the policy
    // before repeating A. A is not consecutive (streak 1) so the normal review policy still
    // permits a retry, but persisted hypothesis novelty must reject A as already seen.
    configure_project(&pool, project, Some("cargo test"), json!({})).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-novelty-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Persisted novelty task", at(0)).await;
    sqlx::query("UPDATE tasks SET max_attempts = 8 WHERE id = $1")
        .bind(task_id)
        .execute(&pool)
        .await
        .expect("raise attempt budget for novelty regression");

    let first = claim_next(&service, worker, project, at(1)).await;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("alpha parser failure")),
        None,
        at(2),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);

    let second = claim_next(&service, worker, project, at(3)).await;
    complete_result(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("beta lexer failure")),
        None,
        at(4),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);

    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    // Fresh service/hook instances simulate a restart; novelty must come from persisted history.
    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook = BudgetSpendCompletionHook::new();
    let third = claim_next(&restarted_service, worker, project, at(5)).await;
    let third_run_id = third.run.as_ref().expect("run").id;
    // Formatting-only differences normalize to the same feedback signature, so this is still the
    // already-seen hypothesis A and must not escalate.
    complete_result(
        &restarted_service,
        &restarted_hook,
        &third,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("  alpha   parser failure  ")),
        None,
        at(6),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, _, _, model, _, _) = run_escalation(&pool, third_run_id).await;
    assert!(reason.is_none());
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, third_run_id).await.as_deref(),
        Some("hypothesis_repeated")
    );

    // A genuinely new hypothesis C after the repeated A is accepted exactly once.
    let fourth = claim_next(&restarted_service, worker, project, at(7)).await;
    let fourth_run_id = fourth.run.as_ref().expect("run").id;
    assert!(
        fourth
            .run
            .as_ref()
            .expect("fourth run")
            .escalation_model
            .is_none()
    );
    complete_result(
        &restarted_service,
        &restarted_hook,
        &fourth,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "gamma runtime failure in src/lexer.rs",
        )),
        None,
        at(8),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let escalation_hypothesis: String =
        sqlx::query_scalar("SELECT hypothesis FROM task_escalations WHERE task_id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .expect("escalation hypothesis");
    assert_ne!(escalation_hypothesis, "");
    assert_eq!(
        run_escalation(&pool, fourth_run_id).await.2.as_deref(),
        Some(escalation_hypothesis.as_str())
    );

    let next = claim_next(&restarted_service, worker, project, at(9)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.escalation_model.as_deref(), Some(ESCALATION_MODEL));
    assert_eq!(
        next_run.escalation_hypothesis.as_deref(),
        Some(escalation_hypothesis.as_str())
    );
}

#[tokio::test]
async fn generic_failure_without_substantive_hypothesis_never_escalates() {
    let Some(db) = migrated_test_db_or_skip("ats05_generic_hypothesis").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-generic@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-generic", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-generic-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Generic failure task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    // Empty verify output produces only the synthetic generic exit-code message. Its review
    // feedback signature is non-empty, but it is not a substantive escalation hypothesis.
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("")),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, failure, hypothesis, model, cost, trigger) =
        run_escalation(&pool, first_run_id).await;
    assert!(reason.is_none());
    assert!(failure.is_none());
    assert!(hypothesis.is_none());
    assert!(model.is_none());
    assert!(cost.is_none());
    assert!(trigger.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("hypothesis_missing")
    );

    let next = claim_next(&service, worker, project, at(3)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.attempt_number, 2);
    assert!(next_run.escalation_model.is_none());
}

#[tokio::test]
async fn multiline_generic_verification_output_never_escalates() {
    let Some(db) = migrated_test_db_or_skip("ats05_multiline_generic_hypothesis").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-multiline-generic@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-multiline-generic", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-multiline-generic-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Multiline generic failure task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    // Multiline output made only of generic fragments must not concatenate into a "new"
    // hypothesis that consumes the task's single escalation transition.
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "failed\nno details\nVerify command exited with Some(1).",
        )),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, failure, hypothesis, model, cost, trigger) =
        run_escalation(&pool, first_run_id).await;
    assert!(reason.is_none());
    assert!(failure.is_none());
    assert!(hypothesis.is_none());
    assert!(model.is_none());
    assert!(cost.is_none());
    assert!(trigger.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("hypothesis_missing")
    );

    let next = claim_next(&service, worker, project, at(3)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.attempt_number, 2);
    assert!(next_run.escalation_model.is_none());
}

#[tokio::test]
async fn actual_failed_run_task_result_with_empty_verify_output_and_worker_error_never_escalates() {
    let Some(db) = migrated_test_db_or_skip("ats05_failed_result_no_verify_output").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-failed-result@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-failed-result", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-failed-result-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Failed result task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    // An actual failed RunTaskResult whose verification output is empty must fail closed even when
    // the worker attaches a concrete-looking free-text error message. Escalation requires
    // substantive verification evidence independently of generic worker error messages.
    let mut failed = verify_failure_result("");
    failed.summary = Some("Run failed while executing the implementation agent.".to_owned());
    failed.failure = Some(RunTaskFailure {
        reason: WireFailureReason::VerifyFailed,
        classification: ProtocolFailureClass::Task,
        message: "worker reported an unclassified failure without verification evidence".to_owned(),
        diagnostics: serde_json::Map::new(),
        retryable: false,
    });
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Failed,
        Some(failed),
        Some(CommandError {
            code: "worker_failure".to_owned(),
            classification: ProtocolFailureClass::Task,
            retryable: true,
            message: "worker reported a generic failure".to_owned(),
            details: serde_json::Map::new(),
        }),
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, failure, hypothesis, model, cost, trigger) =
        run_escalation(&pool, first_run_id).await;
    assert!(reason.is_none());
    assert!(failure.is_none());
    assert!(hypothesis.is_none());
    assert!(model.is_none());
    assert!(cost.is_none());
    assert!(trigger.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("hypothesis_missing")
    );

    let next = claim_next(&service, worker, project, at(3)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.attempt_number, 2);
    assert!(next_run.escalation_model.is_none());
}

#[tokio::test]
async fn successful_verify_output_with_unrelated_failure_never_escalates() {
    for label in ["failed_result_unrelated", "command_error_unrelated"] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_success_verify_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-success-verify-{label}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-success-verify-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-success-verify-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Successful verify with unrelated failure task",
            at(0),
        )
        .await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        // Verification succeeded with substantive-looking output, but the run failed for an
        // unrelated task-attributable reason. Successful verification output must never qualify
        // as a failure hypothesis or trigger escalation.
        let mut successful_verify = verify_failure_result("all tests passed: 42 passed; 0 failed");
        successful_verify
            .verify
            .as_mut()
            .expect("verify evidence")
            .exit_code = Some(0);
        successful_verify.summary =
            Some("Verification passed, but the agent failed before finalizing.".to_owned());
        if label == "failed_result_unrelated" {
            successful_verify.failure = Some(RunTaskFailure {
                reason: WireFailureReason::OpencodeFailed,
                classification: ProtocolFailureClass::Task,
                message: "agent failed while applying the implementation patch".to_owned(),
                diagnostics: serde_json::Map::new(),
                retryable: true,
            });
        }
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Failed,
            Some(successful_verify),
            Some(CommandError {
                code: "opencode_failed".to_owned(),
                classification: ProtocolFailureClass::Task,
                retryable: true,
                message: "agent failed with an unrelated non-verification error".to_owned(),
                details: serde_json::Map::new(),
            }),
            at(2),
        )
        .await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 0);
        let (reason, failure, hypothesis, model, cost, trigger) =
            run_escalation(&pool, first_run_id).await;
        assert!(reason.is_none());
        assert!(failure.is_none());
        assert!(hypothesis.is_none());
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("hypothesis_missing"),
            "successful verification output must fail closed ({label})"
        );

        let next = claim_next(&service, worker, project, at(3)).await;
        let next_run = next.run.as_ref().expect("next run");
        assert_eq!(next_run.attempt_number, 2);
        assert!(next_run.escalation_model.is_none());
    }
}

#[tokio::test]
async fn mismatched_verify_command_never_consumes_escalation() {
    for label in ["failed_result_mismatch", "command_error_mismatch"] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_verify_mismatch_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-verify-mismatch-{label}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-verify-mismatch-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-verify-mismatch-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Mismatched verify command task",
            at(0),
        )
        .await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        let mismatch_output =
            "thread 'parser_tests' panicked: assertion failed while parsing dotted keys";
        let mut mismatched = verify_failure_result(mismatch_output);
        mismatched.verify.as_mut().expect("verify evidence").command =
            "cargo test --all-targets".to_owned();
        if label == "failed_result_mismatch" {
            mismatched.failure = Some(RunTaskFailure {
                reason: WireFailureReason::VerifyFailed,
                classification: ProtocolFailureClass::Task,
                message: "verify failed".to_owned(),
                diagnostics: serde_json::Map::new(),
                retryable: true,
            });
        }
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Failed,
            Some(mismatched),
            Some(CommandError {
                code: "verify_failed".to_owned(),
                classification: ProtocolFailureClass::Task,
                retryable: true,
                message: "verify failed".to_owned(),
                details: serde_json::Map::new(),
            }),
            at(2),
        )
        .await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 0);
        let (reason, failure_reason, hypothesis, model, cost, trigger) =
            run_escalation(&pool, first_run_id).await;
        assert!(reason.is_none());
        assert!(failure_reason.is_none());
        assert!(hypothesis.is_none());
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("hypothesis_missing"),
            "mismatched verify command evidence must fail closed ({label})"
        );

        // The skipped evidence must not consume the task's single escalation: even the same
        // diagnostic later submitted for the configured command still escalates exactly once.
        let second = claim_next(&service, worker, project, at(3)).await;
        complete_result(
            &service,
            &hook,
            &second,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(mismatch_output)),
            None,
            at(4),
        )
        .await;
        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 1);
        let next = claim_next(&service, worker, project, at(5)).await;
        assert_eq!(
            next.run
                .as_ref()
                .expect("escalated run")
                .escalation_model
                .as_deref(),
            Some(ESCALATION_MODEL),
            "genuine failure after mismatched command must still escalate ({label})"
        );
    }
}

#[tokio::test]
async fn progress_only_verify_output_never_consumes_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_progress_only_output").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-progress-only@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-progress-only", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-progress-only-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Progress-only verify task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    let progress_only = "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\nRunning unittests src/lib.rs\nrunning 1 test\ntest parser::tests::dotted_keys ... FAILED\n\nfailures:\ntest result: FAILED. 0 passed; 1 failed";
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(progress_only)),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, failure_reason, hypothesis, model, cost, trigger) =
        run_escalation(&pool, first_run_id).await;
    assert!(reason.is_none());
    assert!(failure_reason.is_none());
    assert!(hypothesis.is_none());
    assert!(model.is_none());
    assert!(cost.is_none());
    assert!(trigger.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("hypothesis_missing")
    );

    // Progress-only output must not consume the single escalation transition.
    let second = claim_next(&service, worker, project, at(3)).await;
    complete_result(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed",
        )),
        None,
        at(4),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let next = claim_next(&service, worker, project, at(5)).await;
    assert_eq!(
        next.run
            .as_ref()
            .expect("escalated run")
            .escalation_model
            .as_deref(),
        Some(ESCALATION_MODEL)
    );
}

#[tokio::test]
async fn quiet_test_progress_never_persists_escalation_until_a_substantive_diagnostic() {
    check_progress_before_diagnostic("running 2 tests\n..F.\n\nfailures:\n\n---- parser::tests::dotted_keys stdout ----\n\nfailures:\n\n    parser::tests::dotted_keys\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored\n[truncated]").await;
}

#[tokio::test]
async fn successful_vitest_summary_never_consumes_the_only_escalation() {
    check_progress_before_diagnostic("✓ tests/parser.test.ts (12 tests) 43ms\n[truncated]").await;
}

async fn check_progress_before_diagnostic(quiet_progress: &str) {
    let Some(db) = migrated_test_db_or_skip("ats05_quiet_progress_output").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-quiet-progress@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-quiet-progress", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-quiet-progress-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Quiet progress verify task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    let mut result = verify_failure_result(quiet_progress);
    result
        .verify
        .as_mut()
        .expect("verify evidence")
        .output_truncated = true;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(result),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(
        escalation_count(&pool, task_id).await,
        0,
        "quiet-test progress alone must persist no escalation"
    );
    let (reason, failure_reason, hypothesis, model, cost, trigger) =
        run_escalation(&pool, first_run_id).await;
    assert!(reason.is_none());
    assert!(failure_reason.is_none());
    assert!(hypothesis.is_none());
    assert!(model.is_none());
    assert!(cost.is_none());
    assert!(trigger.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("hypothesis_missing")
    );

    let second = claim_next(&service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("normal retry");
    assert_eq!(second_run.attempt_number, 2);
    assert!(second_run.escalation_model.is_none());
    assert!(second_run.escalation_reason.is_none());

    complete_result(
        &service,
        &hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys",
        )),
        None,
        at(4),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let second_run_id = second_run.id;
    let (reason, failure_reason, hypothesis, model, cost, trigger) =
        run_escalation(&pool, second_run_id).await;
    assert_eq!(
        reason.as_deref(),
        Some("new_hypothesis_after_substantive_failure")
    );
    assert_eq!(failure_reason.as_deref(), Some("verify_failed"));
    assert_eq!(
        hypothesis.as_deref(),
        Some("thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys")
    );
    assert_eq!(model.as_deref(), Some(ESCALATION_MODEL));
    assert_eq!(cost, Some(500_000));
    assert_eq!(trigger, Some(second_run_id));

    let escalated = claim_next(&service, worker, project, at(5)).await;
    assert_eq!(
        escalated
            .run
            .as_ref()
            .expect("escalated run")
            .escalation_model
            .as_deref(),
        Some(ESCALATION_MODEL)
    );
}

#[tokio::test]
async fn truncated_progress_only_verify_output_never_escalates_and_retries_normally() {
    let progress = "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\nRunning unittests src/lib.rs\nrunning 1 test\ntest parser::tests::dotted_keys ... FAILED\n\nfailures:\ntest result: FAILED. 0 passed; 1 failed";
    for (label, output) in [
        ("worker_marker", format!("{progress}\n[truncated]")),
        (
            "redaction_marker",
            format!("{progress}\n\u{2026}[truncated]"),
        ),
    ] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_truncated_progress_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-truncated-progress-{label}@example.test"),
            "owner",
        )
        .await;
        let project =
            seed_project(&pool, &format!("ats05-truncated-progress-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-truncated-progress-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Truncated progress-only verify task",
            at(0),
        )
        .await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        let mut result = verify_failure_result(&output);
        result
            .verify
            .as_mut()
            .expect("verify evidence")
            .output_truncated = true;
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Succeeded,
            Some(result),
            None,
            at(2),
        )
        .await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 0);
        let (reason, failure_reason, hypothesis, model, cost, trigger) =
            run_escalation(&pool, first_run_id).await;
        assert!(reason.is_none());
        assert!(failure_reason.is_none());
        assert!(hypothesis.is_none());
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("hypothesis_missing"),
            "truncated progress-only output must fail closed ({label})"
        );

        let next = claim_next(&service, worker, project, at(3)).await;
        let next_run = next.run.as_ref().expect("next run");
        assert_eq!(next_run.attempt_number, 2);
        assert!(
            next_run.escalation_model.is_none(),
            "normal-model retry after discarded truncated progress output ({label})"
        );
    }
}

#[tokio::test]
async fn substantive_diagnostic_followed_by_truncation_marker_still_escalates() {
    let Some(db) = migrated_test_db_or_skip("ats05_diagnostic_with_truncation_marker").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-diagnostic-truncated@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-diagnostic-truncated", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-diagnostic-truncated-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Truncated substantive diagnostic task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys\n\u{2026}[truncated]",
        )),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let (reason, _, hypothesis, model, cost, _) = run_escalation(&pool, first_run_id).await;
    assert!(reason.is_some());
    assert_eq!(
        hypothesis.as_deref(),
        Some("thread 'parser_tests' panicked at src/parser.rs:42: assertion failed: dotted keys")
    );
    assert_eq!(model.as_deref(), Some(ESCALATION_MODEL));
    assert_eq!(cost, Some(500_000));
    let next = claim_next(&service, worker, project, at(3)).await;
    assert_eq!(
        next.run
            .as_ref()
            .expect("escalated run")
            .escalation_model
            .as_deref(),
        Some(ESCALATION_MODEL)
    );
}

#[tokio::test]
async fn truncated_test_progress_inside_name_or_status_never_escalates_and_retries_normally() {
    let progress = "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\nRunning unittests src/lib.rs\nrunning 1 test";
    for (label, output) in [
        (
            "worker_marker_inside_test_name",
            format!("{progress}\ntest parser::tests::dotted_keys_long_na\n[truncated]"),
        ),
        (
            "redaction_marker_inside_test_name",
            format!("{progress}\ntest parser::tests::dotted_keys_long_na\u{2026}[truncated]"),
        ),
        (
            "worker_marker_inside_status_suffix",
            format!("{progress}\ntest parser::tests::dotted_keys ... FAI\n[truncated]"),
        ),
        (
            "redaction_marker_inside_status_suffix",
            format!("{progress}\ntest parser::tests::dotted_keys ... FAI\u{2026}[truncated]"),
        ),
    ] {
        let Some(db) =
            migrated_test_db_or_skip(&format!("ats05_truncated_test_line_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-truncated-test-line-{label}@example.test"),
            "owner",
        )
        .await;
        let project =
            seed_project(&pool, &format!("ats05-truncated-test-line-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-truncated-test-line-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Truncated test progress line task",
            at(0),
        )
        .await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        let mut result = verify_failure_result(&output);
        result
            .verify
            .as_mut()
            .expect("verify evidence")
            .output_truncated = true;
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Succeeded,
            Some(result),
            None,
            at(2),
        )
        .await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(
            escalation_count(&pool, task_id).await,
            0,
            "truncated test progress line must persist no escalation ({label})"
        );
        let (reason, failure_reason, hypothesis, model, cost, trigger) =
            run_escalation(&pool, first_run_id).await;
        assert!(reason.is_none());
        assert!(failure_reason.is_none());
        assert!(hypothesis.is_none());
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("hypothesis_missing"),
            "truncated test progress line must fail closed ({label})"
        );

        let next = claim_next(&service, worker, project, at(3)).await;
        let next_run = next.run.as_ref().expect("next run");
        assert_eq!(next_run.attempt_number, 2);
        assert!(
            next_run.escalation_model.is_none(),
            "normal-model retry after truncated test progress line ({label})"
        );
    }
}

#[tokio::test]
async fn ignored_tests_with_reasons_and_long_running_notices_never_escalate_and_retry_normally() {
    let progress = "Compiling parser v0.1.0\nFinished `test` profile in 0.42s\nRunning unittests src/lib.rs\nrunning 1 test";
    for (label, output) in [
        (
            "ignored_with_reason",
            format!("{progress}\ntest parser::tests::slow_parse ... ignored, requires fixture"),
        ),
        (
            "ignored_with_reason_worker_truncation",
            format!(
                "{progress}\ntest parser::tests::slow_parse ... ignored, requires fixture\n[truncated]"
            ),
        ),
        (
            "ignored_with_cut_reason_redaction_truncation",
            format!(
                "{progress}\ntest parser::tests::slow_parse ... ignored, requires fixt\u{2026}[truncated]\n[truncated]"
            ),
        ),
        (
            "long_running_notice_worker_truncation",
            format!(
                "{progress}\ntest parser::tests::slow_parse has been running for over 60 seconds\n[truncated]"
            ),
        ),
        (
            "long_running_notice_redaction_truncation",
            format!(
                "{progress}\ntest parser::tests::slow_parse has been running for over 60 sec\u{2026}[truncated]"
            ),
        ),
        (
            "long_running_notice_cut_mid_phrase",
            format!("{progress}\ntest parser::tests::slow_parse has been runn\n[truncated]"),
        ),
    ] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_test_notice_{label}")).await else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-test-notice-{label}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-test-notice-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-test-notice-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Ignored test reason or long-running notice task",
            at(0),
        )
        .await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        let mut result = verify_failure_result(&output);
        result
            .verify
            .as_mut()
            .expect("verify evidence")
            .output_truncated = true;
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Succeeded,
            Some(result),
            None,
            at(2),
        )
        .await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(
            escalation_count(&pool, task_id).await,
            0,
            "ignored test reason or long-running notice must persist no escalation ({label})"
        );
        let (reason, failure_reason, hypothesis, model, cost, trigger) =
            run_escalation(&pool, first_run_id).await;
        assert!(reason.is_none());
        assert!(failure_reason.is_none());
        assert!(hypothesis.is_none());
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("hypothesis_missing"),
            "ignored test reason or long-running notice must fail closed ({label})"
        );

        let next = claim_next(&service, worker, project, at(3)).await;
        let next_run = next.run.as_ref().expect("next run");
        assert_eq!(next_run.attempt_number, 2);
        assert!(
            next_run.escalation_model.is_none(),
            "normal-model retry after ignored test reason or long-running notice ({label})"
        );
    }
}

#[tokio::test]
async fn repeated_diagnostic_with_volatile_prefixes_never_consumes_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_volatile_prefix_repeat").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-volatile-prefix@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-volatile-prefix", owner).await;
    // Seed the canonical diagnostic while escalation is disabled, then enable the policy and
    // replay the same diagnostic with changing timestamp/attempt prefixes across a restart.
    configure_project(&pool, project, Some("cargo test"), json!({})).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-volatile-prefix-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
        same_signature_limit: 1,
        max_distinct_attempts: 10,
        multiple_blocker_limit: 2,
    });
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Volatile prefix repeated diagnostic task",
        at(0),
    )
    .await;
    sqlx::query("UPDATE tasks SET max_attempts = 8 WHERE id = $1")
        .bind(task_id)
        .execute(&pool)
        .await
        .expect("raise attempt budget for volatile prefix regression");

    let first = claim_next(&service, worker, project, at(1)).await;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "assertion failed: parser dotted keys",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);

    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook =
        BudgetSpendCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
            same_signature_limit: 1,
            max_distinct_attempts: 10,
            multiple_blocker_limit: 2,
        });
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run_id = second.run.as_ref().expect("run").id;
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "[2026-12-24T08:00:01.500Z] assertion failed: parser dotted keys\nFinished `test` profile in 0.31s",
        )),
        None,
        at(4),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, _, _, model, _, _) = run_escalation(&pool, second_run_id).await;
    assert!(reason.is_none());
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, second_run_id).await.as_deref(),
        Some("hypothesis_repeated")
    );

    let third = claim_next(&restarted_service, worker, project, at(5)).await;
    let third_run_id = third.run.as_ref().expect("run").id;
    complete_result(
        &restarted_service,
        &restarted_hook,
        &third,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "[pid 4321] attempt 3: assertion failed: parser dotted keys",
        )),
        None,
        at(6),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    assert_eq!(
        skip_event_reason(&pool, third_run_id).await.as_deref(),
        Some("hypothesis_repeated")
    );

    // A genuinely new diagnostic still consumes the single escalation exactly once.
    let fourth = claim_next(&restarted_service, worker, project, at(7)).await;
    complete_result(
        &restarted_service,
        &restarted_hook,
        &fourth,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "assertion failed: lexer tokenizer rejected dotted key",
        )),
        None,
        at(8),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let next = claim_next(&restarted_service, worker, project, at(9)).await;
    assert_eq!(
        next.run
            .as_ref()
            .expect("escalated run")
            .escalation_model
            .as_deref(),
        Some(ESCALATION_MODEL)
    );
}

#[tokio::test]
async fn credential_bearing_escalation_policy_fails_closed_without_leak() {
    let Some(db) = migrated_test_db_or_skip("ats05_credential_policy").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-credential@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-credential", owner).await;
    let secret_model = "https://alice:hunter2@models.example.test/anthropic/claude-opus-4";
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "model": secret_model,
                "approved_models": [secret_model],
                "estimated_cost_micros": 500_000
            }
        }),
    )
    .await;
    let worker = seed_model_worker(
        &pool,
        "ats05-credential-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Credential policy task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("assertion failed: parser")),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let next = claim_next(&service, worker, project, at(3)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.attempt_number, 2);
    assert!(next_run.escalation_model.is_none());
    let leaked_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events \
         WHERE run_id = $1 AND payload::text LIKE '%hunter2%'",
    )
    .bind(first_run_id)
    .fetch_one(&pool)
    .await
    .expect("event leak check");
    assert_eq!(leaked_events, 0);
    let leaked_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE target_id = $1 AND metadata::text LIKE '%hunter2%'",
    )
    .bind(first_run_id)
    .fetch_one(&pool)
    .await
    .expect("audit leak check");
    assert_eq!(leaked_audit, 0);
}

#[tokio::test]
async fn insufficient_remaining_budget_skips_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_budget_insufficient").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-budget@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-budget", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    sqlx::query(
        "INSERT INTO budget_limits (id, project_id, scope, limit_micros) \
         VALUES ($1, $2, 'project', 100000)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(&pool)
    .await
    .expect("insert budget limit");
    let worker = seed_model_worker(
        &pool,
        "ats05-budget-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Budget short task", at(0)).await;

    let claimed = claim_next(&service, worker, project, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("parser failure with tight budget")),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (_, _, _, model, _, _) = run_escalation(&pool, run_id).await;
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, run_id).await.as_deref(),
        Some("budget_insufficient")
    );

    let next = claim_next(&service, worker, project, at(3)).await;
    assert!(
        next.run
            .as_ref()
            .expect("next run")
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn zero_cost_or_omitted_estimate_cannot_bypass_exhausted_budget() {
    for (label, estimated_cost) in [("explicit-zero", Some(0)), ("omitted", None)] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_zero_cost_budget_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(&pool, &format!("ats05-zero-{label}@example.test"), "owner").await;
        let project = seed_project(&pool, &format!("ats05-zero-{label}"), owner).await;
        let mut escalation = json!({
            "enabled": true,
            "model": ESCALATION_MODEL,
            "approved_models": [ESCALATION_MODEL]
        });
        if let Some(cost) = estimated_cost {
            escalation["estimated_cost_micros"] = json!(cost);
        }
        configure_project(
            &pool,
            project,
            Some("cargo test"),
            json!({ "escalation": escalation }),
        )
        .await;
        // Exhaust the entire project budget exactly to zero remaining micros.
        sqlx::query(
            "INSERT INTO budget_limits (id, project_id, scope, limit_micros) \
             VALUES ($1, $2, 'project', 100000)",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .execute(&pool)
        .await
        .expect("insert budget limit");
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-zero-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id =
            create_queued_task(&service, project, owner, "Zero cost budget task", at(0)).await;
        let claimed = claim_next(&service, worker, project, at(1)).await;
        let run_id = claimed.run.as_ref().expect("run").id;
        let spend_time = at(2);
        sqlx::query(
            "INSERT INTO spend_ledger \
             (id, project_id, task_id, run_id, attempt, source, idempotency_key, bucket_date, \
              cost_micros, tokens_in, tokens_out, cost_known, tokens_known, occurred_at) \
             VALUES ($1, $2, $3, $4, 1, 'adjustment', $5, $6, 100000, 0, 0, true, true, $7)",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .bind(task_id)
        .bind(run_id)
        .bind(format!("ats05-zero-cost-{label}-{}", Uuid::now_v7()))
        .bind(spend_time.date())
        .bind(spend_time)
        .execute(&pool)
        .await
        .expect("exhaust project budget");
        complete_result(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "substantive failure with zero-cost policy",
            )),
            None,
            at(2),
        )
        .await;
        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 0);
        assert_eq!(
            skip_event_reason(&pool, run_id).await.as_deref(),
            Some("budget_insufficient"),
            "zero-cost estimate must never admit an escalation with exhausted budget ({label})"
        );
        let next = claim_next(&service, worker, project, at(3)).await;
        assert!(
            next.run
                .as_ref()
                .expect("next run")
                .escalation_model
                .is_none()
        );
    }
}

#[tokio::test]
async fn zero_or_omitted_estimate_fails_closed_even_with_unlimited_budget() {
    for (label, estimated_cost) in [("explicit-zero", Some(0)), ("omitted", None)] {
        let Some(db) =
            migrated_test_db_or_skip(&format!("ats05_zero_cost_unlimited_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-zero-unlimited-{label}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-zero-unlimited-{label}"), owner).await;
        let mut escalation = json!({
            "enabled": true,
            "model": ESCALATION_MODEL,
            "approved_models": [ESCALATION_MODEL]
        });
        if let Some(cost) = estimated_cost {
            escalation["estimated_cost_micros"] = json!(cost);
        }
        configure_project(
            &pool,
            project,
            Some("cargo test"),
            json!({ "escalation": escalation }),
        )
        .await;
        // No budget limit is configured: remaining budget is unlimited. A zero or omitted cost
        // estimate must still fail closed instead of bypassing the budget guard.
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-zero-unlimited-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Zero cost unlimited budget task",
            at(0),
        )
        .await;
        let claimed = claim_next(&service, worker, project, at(1)).await;
        let run_id = claimed.run.as_ref().expect("run").id;
        complete_result(
            &service,
            &hook,
            &claimed,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "substantive failure with zero cost and unlimited budget",
            )),
            None,
            at(2),
        )
        .await;

        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 0);
        assert_eq!(
            skip_event_reason(&pool, run_id).await.as_deref(),
            Some("budget_insufficient"),
            "zero-cost estimate must fail closed even with unlimited budget ({label})"
        );
        let active_reservations: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND status = 'active'",
        )
        .bind(project)
        .fetch_one(&pool)
        .await
        .expect("active reservations");
        assert_eq!(
            active_reservations, 1,
            "only the standard whole-run admission"
        );
        assert_eq!(priced_reservation_count(&pool, project).await, 0);
        let next = claim_next(&service, worker, project, at(3)).await;
        assert!(
            next.run
                .as_ref()
                .expect("next run")
                .escalation_model
                .is_none()
        );
    }
}

#[tokio::test]
async fn exhausted_token_only_limits_skip_escalation_without_reservation() {
    for scope in ["project", "daily", "task"] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_token_only_{scope}")).await else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-token-only-{scope}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-token-only-{scope}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-token-only-{scope}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Token-only exhausted budget task",
            at(0),
        )
        .await;
        // No monetary limit exists at all; only a token limit bounds this scope.
        insert_budget_limit(
            &pool,
            project,
            (scope == "task").then_some(task_id),
            scope,
            None,
            Some(20_000),
        )
        .await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        // Exhaust the token-only limit before the failure completion records escalation.
        insert_token_spend(
            &pool,
            project,
            task_id,
            12_000,
            8_000,
            at(2),
            &format!("token-only-{scope}"),
        )
        .await;
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "substantive failure with exhausted token-only budget",
            )),
            None,
            at(2),
        )
        .await;

        assert_eq!(
            task_status(&pool, task_id).await,
            if scope == "task" {
                TaskStatus::Blocked
            } else {
                TaskStatus::Ready
            }
        );
        assert_eq!(
            escalation_count(&pool, task_id).await,
            0,
            "exhausted token-only {scope} limit must persist no escalation"
        );
        let (_, _, _, model, cost, trigger) = run_escalation(&pool, first_run_id).await;
        assert!(model.is_none(), "no stronger model on token-only skip");
        assert!(cost.is_none(), "no escalation cost on token-only skip");
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("budget_insufficient"),
            "exhausted token-only {scope} limit must skip with budget_insufficient"
        );
        assert_eq!(
            priced_reservation_count(&pool, project).await,
            0,
            "no escalation reservation may be created when token-only budget is exhausted"
        );

        // S02 does not admit a fresh run when the whole-run token estimate no longer fits.
        assert_eq!(queued_run_task_count(&pool, task_id).await, 0);
        assert!(
            try_claim_next(&service, worker, project, at(3))
                .await
                .is_none()
        );
    }
}

#[tokio::test]
async fn exhausted_token_limit_with_monetary_headroom_skips_escalation_without_reservation() {
    for scope in ["project", "daily", "task"] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_token_headroom_{scope}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-token-headroom-{scope}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-token-headroom-{scope}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-token-headroom-{scope}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Token exhausted with monetary headroom task",
            at(0),
        )
        .await;
        // Plenty of monetary headroom (10M micros against a 500k estimate), but the token limit is
        // the binding constraint in this scope.
        insert_budget_limit(
            &pool,
            project,
            (scope == "task").then_some(task_id),
            scope,
            Some(10_000_000),
            Some(20_000),
        )
        .await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        insert_token_spend(
            &pool,
            project,
            task_id,
            12_000,
            8_000,
            at(2),
            &format!("token-headroom-{scope}"),
        )
        .await;
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "substantive failure with exhausted token limit under monetary headroom",
            )),
            None,
            at(2),
        )
        .await;

        assert_eq!(
            task_status(&pool, task_id).await,
            if scope == "task" {
                TaskStatus::Blocked
            } else {
                TaskStatus::Ready
            }
        );
        assert_eq!(
            escalation_count(&pool, task_id).await,
            0,
            "exhausted token {scope} limit must persist no escalation despite monetary headroom"
        );
        let (_, _, _, model, cost, trigger) = run_escalation(&pool, first_run_id).await;
        assert!(model.is_none());
        assert!(cost.is_none());
        assert!(trigger.is_none());
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("budget_insufficient"),
            "exhausted token {scope} limit must skip with budget_insufficient"
        );
        assert_eq!(
            priced_reservation_count(&pool, project).await,
            0,
            "no escalation reservation may be created when token budget is exhausted"
        );

        // S02 does not admit a fresh run when the whole-run token estimate no longer fits.
        assert_eq!(queued_run_task_count(&pool, task_id).await, 0);
        assert!(
            try_claim_next(&service, worker, project, at(3))
                .await
                .is_none()
        );
    }
}

#[tokio::test]
async fn omitted_target_model_never_falls_back_to_approved_list_or_worker_default() {
    let Some(db) = migrated_test_db_or_skip("ats05_omitted_model").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-omitted-model@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-omitted-model", owner).await;
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "approved_models": [ESCALATION_MODEL],
                "estimated_cost_micros": 500_000
            }
        }),
    )
    .await;
    let worker = seed_model_worker(
        &pool,
        "ats05-omitted-model-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Omitted model task", at(0)).await;
    let claimed = claim_next(&service, worker, project, at(1)).await;
    let run_id = claimed.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &claimed,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("lexer failure")),
        None,
        at(2),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (_, _, _, model, _, _) = run_escalation(&pool, run_id).await;
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, run_id).await.as_deref(),
        Some("model_unavailable")
    );
    let next = claim_next(&service, worker, project, at(3)).await;
    assert!(
        next.run
            .as_ref()
            .expect("next run")
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn omitted_policy_model_invalidates_pending_escalation_at_dispatch() {
    let Some(db) = migrated_test_db_or_skip("ats05_omitted_model_dispatch").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-omitted-dispatch@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-omitted-dispatch", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-omitted-dispatch-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Omitted model dispatch task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "substantive failure before target model omitted",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);

    // The target model is omitted from the policy after recording while the approved list still
    // contains the worker-advertised model. There must be no fallback to the approved list or a
    // worker default; dispatch revalidation invalidates the pending escalation.
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "approved_models": [ESCALATION_MODEL],
                "estimated_cost_micros": 500_000
            }
        }),
    )
    .await;

    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook = BudgetSpendCompletionHook::new();
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert!(second_run.escalation_model.is_none());
    assert!(second_run.escalation_reason.is_none());
    assert!(second_run.escalation_failure_reason.is_none());
    assert!(second_run.escalation_hypothesis.is_none());
    assert!(second_run.escalation_estimated_cost_micros.is_none());
    assert!(second_run.escalation_trigger_run_id.is_none());

    let row = sqlx::query(
        "SELECT escalated_run_id, invalidated_at, invalidation_reason \
         FROM task_escalations WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("escalation row");
    let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
    let invalidated_at: Option<OffsetDateTime> =
        row.try_get("invalidated_at").expect("invalidated at");
    let invalidation_reason: Option<String> = row
        .try_get("invalidation_reason")
        .expect("invalidation reason");
    assert_eq!(escalated_run_id, None);
    assert!(invalidated_at.is_some());
    assert_eq!(invalidation_reason.as_deref(), Some("model_unavailable"));
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );
    let phase: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'phase' FROM events \
         WHERE run_id = $1 AND type = 'run.event' \
           AND payload->>'event_type' = 'run.escalation_skipped' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(first_run_id)
    .fetch_optional(&pool)
    .await
    .expect("skip event phase")
    .flatten();
    assert_eq!(phase.as_deref(), Some("dispatch_revalidation"));
    assert_eq!(escalation_count(&pool, task_id).await, 1);

    // The durable invalidated row still prevents a second escalation across a restart.
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "different failure after target model was omitted",
        )),
        None,
        at(4),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let third = claim_next(&restarted_service, worker, project, at(5)).await;
    assert!(
        third
            .run
            .as_ref()
            .expect("third run")
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn cross_project_model_availability_does_not_satisfy_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_cross_project_model").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-cross-model@example.test", "owner").await;
    let project_a = seed_project(&pool, "ats05-cross-model-a", owner).await;
    let project_b = seed_project(&pool, "ats05-cross-model-b", owner).await;
    configure_project(&pool, project_b, Some("cargo test"), enabled_settings()).await;

    // Only project A has an idle worker advertising the approved stronger model. That worker is
    // not bound to project B through any agent-token allowlist, so it must not satisfy project
    // B's model availability guard.
    let worker_a = seed_model_worker(
        &pool,
        "ats05-cross-model-worker-a",
        project_a,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let worker_b = seed_model_worker(
        &pool,
        "ats05-cross-model-worker-b",
        project_b,
        owner,
        &["anthropic/claude-sonnet-4"],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project_b,
        owner,
        "Cross-project availability task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker_b, project_b, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("cross-project availability failure")),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (_, _, _, model, _, _) = run_escalation(&pool, first_run_id).await;
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );
    // The project A worker was never involved in claiming or escalating project B's task.
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM runs WHERE worker_id = $1")
            .bind(worker_a)
            .fetch_one(&pool)
            .await
            .expect("project A worker runs"),
        0
    );

    let next = claim_next(&service, worker_b, project_b, at(3)).await;
    assert_eq!(next.command.task_id, Some(task_id));
    assert!(
        next.run
            .as_ref()
            .expect("next run")
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn cross_project_capacity_does_not_satisfy_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_cross_project_capacity").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-cross-capacity@example.test", "owner").await;
    let project_a = seed_project(&pool, "ats05-cross-capacity-a", owner).await;
    let project_b = seed_project(&pool, "ats05-cross-capacity-b", owner).await;
    configure_project(&pool, project_b, Some("cargo test"), enabled_settings()).await;

    // Project A has an idle model-capable worker, but project B's only model-capable worker is
    // busy. Capacity from the unrelated project A worker must not count for project B.
    let worker_a = seed_model_worker(
        &pool,
        "ats05-cross-capacity-idle-a",
        project_a,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let busy_capable_b = seed_model_worker(
        &pool,
        "ats05-cross-capacity-busy-b",
        project_b,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let runner_b = seed_model_worker(
        &pool,
        "ats05-cross-capacity-runner-b",
        project_b,
        owner,
        &["anthropic/claude-sonnet-4"],
    )
    .await;
    add_second_desk(&pool, project_b).await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();

    let filler_task_id = create_queued_task(
        &service,
        project_b,
        owner,
        "Cross-project capacity filler",
        at(0),
    )
    .await;
    let filler = claim_next(&service, busy_capable_b, project_b, at(1)).await;
    assert_eq!(filler.command.task_id, Some(filler_task_id));

    let task_id = create_queued_task(
        &service,
        project_b,
        owner,
        "Cross-project capacity task",
        at(1),
    )
    .await;
    let first = claim_next(&service, runner_b, project_b, at(2)).await;
    assert_eq!(first.command.task_id, Some(task_id));
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("cross-project capacity failure")),
        None,
        at(3),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (_, _, _, model, _, _) = run_escalation(&pool, first_run_id).await;
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("capacity_unavailable")
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM runs WHERE worker_id = $1")
            .bind(worker_a)
            .fetch_one(&pool)
            .await
            .expect("project A worker runs"),
        0
    );
}

#[tokio::test]
async fn revoked_approval_invalidates_pending_escalation_before_dispatch() {
    let Some(db) = migrated_test_db_or_skip("ats05_revoked_approval").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-revoked@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-revoked", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-revoked-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Revoked approval task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "substantive failure before revocation",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);

    // Approval is revoked after the failure completed but before the queued retry is dispatched.
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "model": ESCALATION_MODEL,
                "approved_models": [],
                "estimated_cost_micros": 500_000
            }
        }),
    )
    .await;

    // Fresh service/hook simulate a restart between escalation recording and dispatch.
    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook = BudgetSpendCompletionHook::new();
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert!(second_run.escalation_model.is_none());
    assert!(second_run.escalation_reason.is_none());
    assert!(second_run.escalation_failure_reason.is_none());
    assert!(second_run.escalation_hypothesis.is_none());
    assert!(second_run.escalation_estimated_cost_micros.is_none());
    assert!(second_run.escalation_trigger_run_id.is_none());

    let row = sqlx::query(
        "SELECT escalated_run_id, invalidated_at, invalidation_reason \
         FROM task_escalations WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("escalation row");
    let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
    let invalidated_at: Option<OffsetDateTime> =
        row.try_get("invalidated_at").expect("invalidated at");
    let invalidation_reason: Option<String> = row
        .try_get("invalidation_reason")
        .expect("invalidation reason");
    assert_eq!(escalated_run_id, None);
    assert!(invalidated_at.is_some());
    assert_eq!(invalidation_reason.as_deref(), Some("model_unavailable"));
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );
    let phase: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'phase' FROM events \
         WHERE run_id = $1 AND type = 'run.event' \
           AND payload->>'event_type' = 'run.escalation_skipped' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(first_run_id)
    .fetch_optional(&pool)
    .await
    .expect("skip event phase")
    .flatten();
    assert_eq!(phase.as_deref(), Some("dispatch_revalidation"));
    assert_eq!(escalation_count(&pool, task_id).await, 1);

    // Later attempts stay on the normal model even after another substantive failure.
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "different failure after revoked approval",
        )),
        None,
        at(4),
    )
    .await;
    let third = claim_next(&restarted_service, worker, project, at(5)).await;
    let third_run = third.run.as_ref().expect("third run");
    assert_eq!(third_run.attempt_number, 3);
    assert!(third_run.escalation_model.is_none());
    assert_eq!(escalation_count(&pool, task_id).await, 1);
}

#[tokio::test]
async fn concurrent_approval_revocation_prevents_escalated_dispatch() {
    let Some(db) = migrated_test_db_or_skip("ats05_concurrent_revoked_approval").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-concurrent-revoked@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-concurrent-revoked", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-concurrent-revoked-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Concurrent revoked approval task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "substantive failure before concurrent revocation",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);

    // Keep an independent observer for the full lock wait. Do not borrow
    // connections from the competing transactions on every probe.
    let mut observer = pool.acquire().await.expect("project lock observer");
    let participants = concurrent_claim_pool(db.url()).await;
    // Transaction one stages an approval revocation and keeps the project row locked without
    // committing yet.
    let mut revocation = participants
        .begin()
        .await
        .expect("begin revocation transaction");
    sqlx::query("UPDATE projects SET settings = $2 WHERE id = $1")
        .bind(project)
        .bind(Json(json!({
            "escalation": {
                "enabled": true,
                "model": ESCALATION_MODEL,
                "approved_models": [],
                "estimated_cost_micros": 500_000
            }
        })))
        .execute(revocation.as_mut())
        .await
        .expect("stage concurrent approval revocation");

    // Transaction two (the claim) must serialize on the project row before re-reading the
    // escalation policy. If it read the old approved-model snapshot first, it would dispatch the
    // stronger model after revocation commits.
    let claim_service = QueueService::new(participants.clone());
    let claim_task = tokio::spawn(async move {
        claim_service
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![project],
                supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
                available_slots: 1,
                now: at(3),
            })
            .await
            .expect("concurrent claim")
    });

    let mut observed_project_lock_waiter = false;
    for _ in 0..500 {
        let waiting: bool = sqlx::query_scalar(
            "SELECT EXISTS(\
                 SELECT 1 FROM pg_stat_activity \
                 WHERE datname = current_database() \
                   AND pid <> pg_backend_pid() \
                   AND wait_event_type = 'Lock' \
                   AND state = 'active' \
                   AND query ILIKE '%FROM projects%'\
             )",
        )
        .fetch_one(&mut *observer)
        .await
        .expect("project lock waiter probe");
        if waiting {
            observed_project_lock_waiter = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(
        observed_project_lock_waiter,
        "claim must block on the project row lock before revalidating approval"
    );

    revocation
        .commit()
        .await
        .expect("commit approval revocation");
    let second = claim_task
        .await
        .expect("concurrent claim task should not panic")
        .expect("concurrent retry should be claimed");
    drop(observer);
    participants.close().await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert!(second_run.escalation_model.is_none());
    assert!(second_run.escalation_reason.is_none());
    assert!(second_run.escalation_failure_reason.is_none());
    assert!(second_run.escalation_hypothesis.is_none());
    assert!(second_run.escalation_estimated_cost_micros.is_none());
    assert!(second_run.escalation_trigger_run_id.is_none());

    let row = sqlx::query(
        "SELECT escalated_run_id, invalidated_at, invalidation_reason \
         FROM task_escalations WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("escalation row");
    let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
    let invalidated_at: Option<OffsetDateTime> =
        row.try_get("invalidated_at").expect("invalidated at");
    let invalidation_reason: Option<String> = row
        .try_get("invalidation_reason")
        .expect("invalidation reason");
    assert_eq!(escalated_run_id, None);
    assert!(invalidated_at.is_some());
    assert_eq!(invalidation_reason.as_deref(), Some("model_unavailable"));
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );
    let phase: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'phase' FROM events \
         WHERE run_id = $1 AND type = 'run.event' \
           AND payload->>'event_type' = 'run.escalation_skipped' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(first_run_id)
    .fetch_optional(&pool)
    .await
    .expect("skip event phase")
    .flatten();
    assert_eq!(phase.as_deref(), Some("dispatch_revalidation"));
    assert_eq!(escalation_count(&pool, task_id).await, 1);
}

#[tokio::test]
async fn intervening_budget_consumption_invalidates_pending_escalation_before_dispatch() {
    let Some(db) = migrated_test_db_or_skip("ats05_intervening_budget").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-intervening@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-intervening", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    sqlx::query(
        "INSERT INTO budget_limits (id, project_id, scope, limit_micros) \
         VALUES ($1, $2, 'project', 1000000)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(&pool)
    .await
    .expect("insert budget limit");
    let worker = seed_model_worker(
        &pool,
        "ats05-intervening-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Intervening budget task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "substantive failure before budget consumption",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);

    // Other project spend lands after the escalation was recorded, leaving only 300000 micros
    // against the 500000 micros escalation estimate before the retry is dispatched.
    let spend_time = at(2);
    sqlx::query(
        "INSERT INTO spend_ledger \
         (id, project_id, task_id, source, idempotency_key, bucket_date, cost_micros, \
          tokens_in, tokens_out, cost_known, tokens_known, occurred_at) \
         VALUES ($1, $2, $3, 'adjustment', $4, $5, 700000, 0, 0, true, true, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task_id)
    .bind(format!("ats05-intervening-{}", Uuid::now_v7()))
    .bind(spend_time.date())
    .bind(spend_time)
    .execute(&pool)
    .await
    .expect("insert intervening spend");

    let restarted_service = QueueService::new(pool.clone());
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert!(second_run.escalation_model.is_none());
    assert!(second_run.escalation_reason.is_none());
    assert!(second_run.escalation_estimated_cost_micros.is_none());
    assert!(second_run.escalation_trigger_run_id.is_none());

    let row = sqlx::query(
        "SELECT escalated_run_id, invalidated_at, invalidation_reason \
         FROM task_escalations WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("escalation row");
    let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
    let invalidated_at: Option<OffsetDateTime> =
        row.try_get("invalidated_at").expect("invalidated at");
    let invalidation_reason: Option<String> = row
        .try_get("invalidation_reason")
        .expect("invalidation reason");
    assert_eq!(escalated_run_id, None);
    assert!(invalidated_at.is_some());
    assert_eq!(invalidation_reason.as_deref(), Some("budget_insufficient"));
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("budget_insufficient")
    );
    assert_eq!(escalation_count(&pool, task_id).await, 1);
}

#[tokio::test]
async fn intervening_token_exhaustion_invalidates_pending_escalation_before_dispatch() {
    for (label, limit_micros) in [
        ("token_only", None),
        ("monetary_headroom", Some(10_000_000)),
    ] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_intervening_tokens_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-intervening-tokens-{label}@example.test"),
            "owner",
        )
        .await;
        let project =
            seed_project(&pool, &format!("ats05-intervening-tokens-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-intervening-tokens-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id = create_queued_task(
            &service,
            project,
            owner,
            "Intervening token exhaustion task",
            at(0),
        )
        .await;
        insert_budget_limit(&pool, project, None, "project", limit_micros, Some(20_000)).await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "substantive failure before intervening token exhaustion",
            )),
            None,
            at(2),
        )
        .await;
        assert_eq!(
            escalation_count(&pool, task_id).await,
            1,
            "escalation records while token budget still has headroom ({label})"
        );
        assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);
        assert_eq!(
            priced_reservation_count(&pool, project).await,
            0,
            "recording the escalation must not reserve budget ({label})"
        );

        // Spend exactly the headroom *above* the normal retry's reservation.
        // This leaves no room for escalation, but the normal retry still fits.
        let held: i64 = sqlx::query_scalar(
            "SELECT tokens FROM budget_reservations WHERE task_id=$1 AND status='active' AND phase='run'"
        ).bind(task_id).fetch_one(&pool).await.unwrap();
        assert!(held > 0 && held < 20_000);
        insert_token_spend(
            &pool,
            project,
            task_id,
            20_000 - held,
            0,
            at(2),
            &format!("intervening-tokens-{label}"),
        )
        .await;

        let restarted_service = QueueService::new(pool.clone());
        let restarted_hook = BudgetSpendCompletionHook::new();
        let second = claim_next(&restarted_service, worker, project, at(3)).await;
        let second_run = second.run.as_ref().expect("second run");
        assert_eq!(second_run.attempt_number, 2);
        assert!(
            second_run.escalation_model.is_none(),
            "exhausted token limit must dispatch the normal model ({label})"
        );
        assert!(second_run.escalation_reason.is_none());
        assert!(second_run.escalation_failure_reason.is_none());
        assert!(second_run.escalation_hypothesis.is_none());
        assert!(second_run.escalation_estimated_cost_micros.is_none());
        assert!(second_run.escalation_trigger_run_id.is_none());

        let row = sqlx::query(
            "SELECT escalated_run_id, invalidated_at, invalidation_reason \
             FROM task_escalations WHERE task_id = $1",
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("escalation row");
        let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
        let invalidated_at: Option<OffsetDateTime> =
            row.try_get("invalidated_at").expect("invalidated at");
        let invalidation_reason: Option<String> = row
            .try_get("invalidation_reason")
            .expect("invalidation reason");
        assert_eq!(escalated_run_id, None);
        assert!(invalidated_at.is_some());
        assert_eq!(
            invalidation_reason.as_deref(),
            Some("budget_insufficient"),
            "dispatch revalidation must invalidate with budget_insufficient ({label})"
        );
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("budget_insufficient")
        );
        let phase: Option<String> = sqlx::query_scalar(
            "SELECT payload->>'phase' FROM events \
             WHERE run_id = $1 AND type = 'run.event' \
               AND payload->>'event_type' = 'run.escalation_skipped' \
             ORDER BY seq DESC LIMIT 1",
        )
        .bind(first_run_id)
        .fetch_optional(&pool)
        .await
        .expect("skip event phase")
        .flatten();
        assert_eq!(phase.as_deref(), Some("dispatch_revalidation"));
        assert_eq!(
            priced_reservation_count(&pool, project).await,
            0,
            "exhausted token budget must not create an escalation reservation ({label})"
        );
        assert_eq!(escalation_count(&pool, task_id).await, 1);

        // The durable invalidated row still blocks a second escalation across a restart.
        insert_token_spend(&pool, project, task_id, held, 0, at(4), "remaining").await;
        complete_result(
            &restarted_service,
            &restarted_hook,
            &second,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "different failure after intervening token exhaustion",
            )),
            None,
            at(4),
        )
        .await;
        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 1);

        let restarted_again = QueueService::new(pool.clone());
        assert_eq!(queued_run_task_count(&pool, task_id).await, 0);
        assert!(
            try_claim_next(&restarted_again, worker, project, at(5))
                .await
                .is_none()
        );
        // S02 can re-admit only after budget is restored. The previous override remains invalid.
        sqlx::query("UPDATE budget_limits SET limit_tokens=50000 WHERE project_id=$1")
            .bind(project)
            .execute(&pool)
            .await
            .unwrap();
        restarted_again
            .queue_task(&QueueTaskRequest {
                task_id,
                expected_revision: None,
                payload: Some(json!({})),
                priority: None,
                actor: QueueActor::User(owner),
                now: at(5),
            })
            .await
            .unwrap();
        let third = claim_next(&restarted_again, worker, project, at(5)).await;
        let third_run = third.run.as_ref().expect("third run");
        assert_eq!(third_run.attempt_number, 3);
        assert!(third_run.escalation_model.is_none());
        assert!(third_run.escalation_reason.is_none());
    }
}

#[tokio::test]
async fn unfunded_retry_invalidates_its_escalation_before_fresh_admission() {
    for route in ["claim", "supervisor", "task_cap", "expiry"] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_reconcile_{route}")).await else {
            return;
        };
        let pool = db.pool();
        let owner = seed_account(pool, "reconcile@example.test", "owner").await;
        let project = seed_project(pool, "escalation-reconcile", owner).await;
        configure_project(pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            pool,
            "reconcile-worker",
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let task = create_queued_task(
            &service,
            project,
            owner,
            "Budget changes before retry",
            at(0),
        )
        .await;
        let first = claim_next(&service, worker, project, at(1)).await;
        complete_result(
            &service,
            &BudgetSpendCompletionHook::new(),
            &first,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "assertion failed: output differs from expected report",
            )),
            None,
            at(2),
        )
        .await;
        let retry: Uuid = sqlx::query_scalar(
            "SELECT retry_command_id FROM task_escalations WHERE task_id=$1 AND invalidated_at IS NULL"
        ).bind(task).fetch_one(pool).await.unwrap();
        let blocked = route == "task_cap";
        if route == "expiry" {
            sqlx::query(
                "UPDATE budget_reservations SET expires_at=$2 WHERE task_id=$1 AND status='active'",
            )
            .bind(task)
            .bind(at(3))
            .execute(pool)
            .await
            .unwrap();
        } else {
            insert_budget_limit(
                pool,
                project,
                blocked.then_some(task),
                if blocked { "task" } else { "project" },
                None,
                Some(20_000),
            )
            .await;
            insert_token_spend(pool, project, task, 12_000, 8_000, at(2), "intervening").await;
        }
        let restarted = QueueService::new(pool.clone());
        if route == "supervisor" {
            atrium_server::supervisor::SupervisorService::new(pool.clone())
                .tick(at(3))
                .await
                .unwrap();
        } else {
            assert!(
                try_claim_next(&restarted, worker, project, at(3))
                    .await
                    .is_none(),
                "a normal retry also needs funding: {route}"
            );
        }
        let reconciled: (String, i32, bool, bool, bool, i64) = sqlx::query_as(
            "SELECT t.status,t.attempts_used,c.status='cancelled' AND c.attempt=0,
               NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active'),
               EXISTS(SELECT FROM budget_waits WHERE task_id=t.id AND cleared_at IS NULL),
               (SELECT count(*) FROM runs WHERE task_id=t.id)
             FROM tasks t JOIN worker_commands c ON c.task_id=t.id WHERE t.id=$1 AND c.id=$2",
        )
        .bind(task)
        .bind(retry)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            reconciled,
            (
                (if blocked { "blocked" } else { "ready" }).into(),
                1,
                true,
                true,
                !blocked && route != "expiry",
                1
            ),
            "{route}"
        );
        let reason: Option<String> = sqlx::query_scalar(
            "SELECT invalidation_reason FROM task_escalations WHERE task_id=$1
               AND escalated_run_id IS NULL AND invalidated_at IS NOT NULL",
        )
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            reason.as_deref(),
            Some("budget_insufficient"),
            "{route}: stale model override"
        );
        assert_eq!(
            skip_event_reason(pool, first.command.run_id.unwrap())
                .await
                .as_deref(),
            Some("budget_insufficient")
        );
        sqlx::query("UPDATE budget_limits SET limit_tokens=50000 WHERE project_id=$1")
            .bind(project)
            .execute(pool)
            .await
            .unwrap();
        let readmitted = restarted
            .queue_task(&QueueTaskRequest {
                task_id: task,
                expected_revision: None,
                payload: Some(json!({})),
                priority: None,
                actor: QueueActor::User(owner),
                now: at(4),
            })
            .await
            .unwrap();
        assert_ne!(readmitted.command.id, retry);
        let second = claim_next(&restarted, worker, project, at(5))
            .await
            .run
            .unwrap();
        assert_eq!(second.attempt_number, 2);
        assert!(second.escalation_model.is_none());
        assert_eq!(escalation_count(pool, task).await, 1);
        let events: (i64, Option<bool>) = sqlx::query_as(
            "SELECT count(*),bool_and(e.payload->>'phase'='dispatch_revalidation'
                AND e.resource_revision=r.revision)
             FROM events e JOIN runs r ON r.id=e.run_id
             WHERE e.run_id=$1 AND e.payload->>'event_type'='run.escalation_skipped'",
        )
        .bind(first.command.run_id)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(events, (1, Some(true)), "{route}");
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn model_disappearance_invalidates_pending_escalation_before_dispatch() {
    let Some(db) = migrated_test_db_or_skip("ats05_model_disappearance").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-disappear@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-disappear", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-disappear-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Model disappearance task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "substantive failure before model disappeared",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);

    // The approved stronger model disappears from every project-eligible worker before the retry
    // is dispatched. The queued retry must still be claimable so dispatch revalidation can
    // invalidate the pending escalation and run the normal model instead of stranding the task.
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(Json(json!({
            "command_kinds": ["run_task"],
            "opencode": {
                "version": "0.15.2",
                "models": ["anthropic/claude-sonnet-4", "deepseek/deepseek-flash", "openai/gpt-6.3-astra#high"],
            }
        })))
        .execute(&pool)
        .await
        .expect("remove stronger model capability");

    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook = BudgetSpendCompletionHook::new();
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert!(second_run.escalation_model.is_none());
    assert!(second_run.escalation_reason.is_none());
    assert!(second_run.escalation_estimated_cost_micros.is_none());
    assert!(second_run.escalation_trigger_run_id.is_none());

    let row = sqlx::query(
        "SELECT escalated_run_id, invalidated_at, invalidation_reason \
         FROM task_escalations WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("escalation row");
    let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
    let invalidated_at: Option<OffsetDateTime> =
        row.try_get("invalidated_at").expect("invalidated at");
    let invalidation_reason: Option<String> = row
        .try_get("invalidation_reason")
        .expect("invalidation reason");
    assert_eq!(escalated_run_id, None);
    assert!(invalidated_at.is_some());
    assert_eq!(invalidation_reason.as_deref(), Some("model_unavailable"));
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );
    let phase: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'phase' FROM events \
         WHERE run_id = $1 AND type = 'run.event' \
           AND payload->>'event_type' = 'run.escalation_skipped' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(first_run_id)
    .fetch_optional(&pool)
    .await
    .expect("skip event phase")
    .flatten();
    assert_eq!(phase.as_deref(), Some("dispatch_revalidation"));
    assert_eq!(escalation_count(&pool, task_id).await, 1);

    // The durable row still blocks a second escalation after the model comes back.
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(Json(json!({
            "command_kinds": ["run_task"],
            "opencode": {
                "version": "0.15.2",
                "models": [ESCALATION_MODEL, "deepseek/deepseek-flash", "openai/gpt-6.3-astra#high"],
            }
        })))
        .execute(&pool)
        .await
        .expect("restore stronger model capability");
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("new failure after model disappeared")),
        None,
        at(4),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let third = claim_next(&restarted_service, worker, project, at(5)).await;
    assert!(
        third
            .run
            .as_ref()
            .expect("third run")
            .escalation_model
            .is_none()
    );
}

#[tokio::test]
async fn omitted_worker_model_advertisement_skips_escalation_and_falls_back_after_recording() {
    let Some(db) = migrated_test_db_or_skip("ats05_omitted_worker_models").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-omitted-worker@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-omitted-worker", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-omitted-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Omitted worker models task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "substantive failure before worker omits model advertisement",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);

    // The worker stops advertising an `opencode.models` list altogether (the key is omitted, not
    // merely empty or missing the approved model). It must not strand the pending escalation: the
    // retry remains claimable, revalidation invalidates the escalation and the normal model runs.
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(Json(json!({
            "command_kinds": ["run_task"],
            "opencode": {
                "version": "0.15.2",
            }
        })))
        .execute(&pool)
        .await
        .expect("omit worker model advertisement");

    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook = BudgetSpendCompletionHook::new();
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert!(second_run.escalation_model.is_none());
    assert!(second_run.escalation_reason.is_none());
    assert!(second_run.escalation_failure_reason.is_none());
    assert!(second_run.escalation_hypothesis.is_none());
    assert!(second_run.escalation_estimated_cost_micros.is_none());
    assert!(second_run.escalation_trigger_run_id.is_none());

    let row = sqlx::query(
        "SELECT escalated_run_id, invalidated_at, invalidation_reason \
         FROM task_escalations WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(&pool)
    .await
    .expect("escalation row");
    let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
    let invalidated_at: Option<OffsetDateTime> =
        row.try_get("invalidated_at").expect("invalidated at");
    let invalidation_reason: Option<String> = row
        .try_get("invalidation_reason")
        .expect("invalidation reason");
    assert_eq!(escalated_run_id, None);
    assert!(invalidated_at.is_some());
    assert_eq!(invalidation_reason.as_deref(), Some("model_unavailable"));
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );
    let phase: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'phase' FROM events \
         WHERE run_id = $1 AND type = 'run.event' \
           AND payload->>'event_type' = 'run.escalation_skipped' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(first_run_id)
    .fetch_optional(&pool)
    .await
    .expect("skip event phase")
    .flatten();
    assert_eq!(phase.as_deref(), Some("dispatch_revalidation"));
    assert_eq!(escalation_count(&pool, task_id).await, 1);

    // A later substantive failure across another simulated restart still cannot escalate twice.
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "different failure after omitted worker model advertisement",
        )),
        None,
        at(4),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);

    let restarted_again = QueueService::new(pool.clone());
    let third = claim_next(&restarted_again, worker, project, at(5)).await;
    let third_run = third.run.as_ref().expect("third run");
    assert_eq!(third_run.attempt_number, 3);
    assert!(third_run.escalation_model.is_none());
    assert!(third_run.escalation_reason.is_none());
    assert_eq!(escalation_count(&pool, task_id).await, 1);
}

#[tokio::test]
async fn worker_with_omitted_models_is_still_claimable_for_normal_model_fallback() {
    let Some(db) = migrated_test_db_or_skip("ats05_omitted_worker_models_recording").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-omitted-record@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-omitted-record", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-omitted-record-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(Json(json!({
            "command_kinds": ["run_task"],
            "opencode": {
                "version": "0.15.2",
            }
        })))
        .execute(&pool)
        .await
        .expect("omit worker model advertisement");
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Omitted model recording task",
        at(0),
    )
    .await;

    // Normal first attempt is claimable even though the worker caps advertise no model list.
    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "failure while worker omits model advertisement",
        )),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (_, _, _, model, _, _) = run_escalation(&pool, first_run_id).await;
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );

    let restarted_service = QueueService::new(pool.clone());
    let next = claim_next(&restarted_service, worker, project, at(3)).await;
    let next_run = next.run.as_ref().expect("next run");
    assert_eq!(next_run.attempt_number, 2);
    assert!(next_run.escalation_model.is_none());
}

#[tokio::test]
async fn zeroed_or_removed_policy_estimate_invalidates_pending_escalation_at_dispatch() {
    for (label, estimate) in [("zeroed", Some(0)), ("removed", None)] {
        let Some(db) = migrated_test_db_or_skip(&format!("ats05_dispatch_estimate_{label}")).await
        else {
            return;
        };
        let pool = db.pool().clone();
        let owner = seed_account(
            &pool,
            &format!("ats05-estimate-{label}@example.test"),
            "owner",
        )
        .await;
        let project = seed_project(&pool, &format!("ats05-estimate-{label}"), owner).await;
        configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
        let worker = seed_model_worker(
            &pool,
            &format!("ats05-estimate-{label}-worker"),
            project,
            owner,
            &[ESCALATION_MODEL],
        )
        .await;
        let service = QueueService::new(pool.clone());
        let hook = BudgetSpendCompletionHook::new();
        let task_id =
            create_queued_task(&service, project, owner, "Dispatch estimate task", at(0)).await;

        let first = claim_next(&service, worker, project, at(1)).await;
        let first_run_id = first.run.as_ref().expect("run").id;
        complete_result(
            &service,
            &hook,
            &first,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "substantive failure before policy estimate changed",
            )),
            None,
            at(2),
        )
        .await;
        assert_eq!(escalation_count(&pool, task_id).await, 1);
        assert_eq!(unconsumed_escalated_run_id(&pool, task_id).await, None);

        // The policy estimate is zeroed or removed after the escalation was recorded. With no
        // budget limit configured remaining budget is unlimited; the zero/omitted estimate itself
        // must still fail closed instead of bypassing the budget guard.
        let mut escalation = json!({
            "enabled": true,
            "model": ESCALATION_MODEL,
            "approved_models": [ESCALATION_MODEL]
        });
        if let Some(cost) = estimate {
            escalation["estimated_cost_micros"] = json!(cost);
        }
        configure_project(
            &pool,
            project,
            Some("cargo test"),
            json!({ "escalation": escalation }),
        )
        .await;

        let restarted_service = QueueService::new(pool.clone());
        let restarted_hook = BudgetSpendCompletionHook::new();
        let second = claim_next(&restarted_service, worker, project, at(3)).await;
        let second_run = second.run.as_ref().expect("second run");
        assert_eq!(second_run.attempt_number, 2);
        assert!(second_run.escalation_model.is_none());
        assert!(second_run.escalation_reason.is_none());
        assert!(second_run.escalation_failure_reason.is_none());
        assert!(second_run.escalation_hypothesis.is_none());
        assert!(second_run.escalation_estimated_cost_micros.is_none());
        assert!(second_run.escalation_trigger_run_id.is_none());

        let row = sqlx::query(
            "SELECT escalated_run_id, invalidated_at, invalidation_reason \
             FROM task_escalations WHERE task_id = $1",
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("escalation row");
        let escalated_run_id: Option<Uuid> = row.try_get("escalated_run_id").expect("run id");
        let invalidated_at: Option<OffsetDateTime> =
            row.try_get("invalidated_at").expect("invalidated at");
        let invalidation_reason: Option<String> = row
            .try_get("invalidation_reason")
            .expect("invalidation reason");
        assert_eq!(escalated_run_id, None);
        assert!(invalidated_at.is_some());
        assert_eq!(
            invalidation_reason.as_deref(),
            Some("budget_insufficient"),
            "policy estimate {label} must fail closed at dispatch ({label})"
        );
        assert_eq!(
            skip_event_reason(&pool, first_run_id).await.as_deref(),
            Some("budget_insufficient")
        );
        let phase: Option<String> = sqlx::query_scalar(
            "SELECT payload->>'phase' FROM events \
             WHERE run_id = $1 AND type = 'run.event' \
               AND payload->>'event_type' = 'run.escalation_skipped' \
             ORDER BY seq DESC LIMIT 1",
        )
        .bind(first_run_id)
        .fetch_optional(&pool)
        .await
        .expect("skip event phase")
        .flatten();
        assert_eq!(phase.as_deref(), Some("dispatch_revalidation"));
        assert_eq!(escalation_count(&pool, task_id).await, 1);

        // The durable invalidated row blocks a second escalation across a restart.
        complete_result(
            &restarted_service,
            &restarted_hook,
            &second,
            CommandCompletionStatus::Succeeded,
            Some(verify_failure_result(
                "different failure after policy estimate changed",
            )),
            None,
            at(4),
        )
        .await;
        assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
        assert_eq!(escalation_count(&pool, task_id).await, 1);

        let restarted_again = QueueService::new(pool.clone());
        let third = claim_next(&restarted_again, worker, project, at(5)).await;
        let third_run = third.run.as_ref().expect("third run");
        assert_eq!(third_run.attempt_number, 3);
        assert!(third_run.escalation_model.is_none());
        assert!(third_run.escalation_reason.is_none());
        assert_eq!(escalation_count(&pool, task_id).await, 1);
    }
}

#[tokio::test]
async fn stale_heartbeat_worker_does_not_satisfy_model_availability() {
    let Some(db) = migrated_test_db_or_skip("ats05_stale_heartbeat").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-stale@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-stale", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-stale-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(&service, project, owner, "Stale worker task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    // The worker stops heartbeating before the failure completion; its advertised model must not
    // count as available even though the row has not yet been swept offline.
    sqlx::query(
        "UPDATE workers SET last_heartbeat_at = '2000-01-01T00:00:00Z'::timestamptz WHERE id = $1",
    )
    .bind(worker)
    .execute(&pool)
    .await
    .expect("age worker heartbeat");
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "failure while worker heartbeat is stale",
        )),
        None,
        at(2),
    )
    .await;

    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );
}

#[tokio::test]
async fn dispatch_policy_estimate_increase_reserves_and_displays_new_estimate() {
    let Some(db) = migrated_test_db_or_skip("ats05_estimate_increase_dispatch").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-estimate-increase@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-estimate-increase", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    sqlx::query(
        "INSERT INTO budget_limits (id, project_id, scope, limit_micros) \
         VALUES ($1, $2, 'project', 1200000)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(&pool)
    .await
    .expect("insert budget limit");
    let worker = seed_model_worker(
        &pool,
        "ats05-estimate-increase-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id =
        create_queued_task(&service, project, owner, "Estimate increase task", at(0)).await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "substantive failure before policy estimate increase",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    assert_eq!(run_escalation(&pool, first_run_id).await.4, Some(500_000));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT estimated_cost_micros FROM task_escalations WHERE task_id = $1"
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("recorded estimate"),
        500_000
    );

    let before: i64 = sqlx::query_scalar("SELECT revision FROM runs WHERE id = $1")
        .bind(first_run_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    // Increase the policy estimate after the escalation was recorded. Dispatch must reserve the
    // new higher amount and the displayed estimate on every escalation view must match it.
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "model": ESCALATION_MODEL,
                "approved_models": [ESCALATION_MODEL],
                "estimated_cost_micros": 800_000
            }
        }),
    )
    .await;

    let restarted_service = QueueService::new(pool.clone());
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run = second.run.as_ref().expect("second run");
    assert_eq!(second_run.attempt_number, 2);
    assert_eq!(
        second_run.escalation_model.as_deref(),
        Some(ESCALATION_MODEL)
    );
    assert_eq!(
        second_run.escalation_estimated_cost_micros,
        Some(800_000),
        "escalated run must display the amount actually reserved after a policy increase"
    );
    assert_eq!(run_escalation(&pool, second_run.id).await.4, Some(800_000));
    assert_eq!(
        run_escalation(&pool, first_run_id).await.4,
        Some(800_000),
        "triggering run display must stay consistent with the reserved estimate"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT estimated_cost_micros FROM task_escalations WHERE task_id = $1"
        )
        .bind(task_id)
        .fetch_one(&pool)
        .await
        .expect("revalidated estimate"),
        800_000
    );
    let (active_reservations, reserved_cost): (i64, i64) = sqlx::query_as(
        "SELECT count(*), COALESCE(SUM(cost_micros), 0)::bigint \
         FROM budget_reservations WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("escalation reservation");
    assert_eq!(active_reservations, 1);
    assert_eq!(reserved_cost, 800_000);
    let revised: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM runs r JOIN events e ON e.run_id=r.id
        AND e.resource_revision=r.revision WHERE r.id=$1 AND r.revision=$2
        AND e.payload->>'event_type'='run.escalation_revalidated'
        AND e.payload->>'estimated_cost_micros'='800000')",
    )
    .bind(first_run_id)
    .bind(before + 1)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(revised);
}

#[tokio::test]
async fn revised_task_cannot_inherit_a_pending_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_revision").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-revised@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-revised", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let worker =
        seed_model_worker(&pool, "revised-worker", project, owner, &[ESCALATION_MODEL]).await;
    let service = QueueService::new(pool.clone());
    let task = create_queued_task(&service, project, owner, "Revised retry", at(0)).await;
    let first = claim_next(&service, worker, project, at(1)).await;
    complete_result(
        &service,
        &BudgetSpendCompletionHook::new(),
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "assertion failed at parser.rs:42: left != right",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task).await, 1);
    sqlx::query(
        "UPDATE tasks SET description='Changed requirements', revision=revision+1 WHERE id=$1",
    )
    .bind(task)
    .execute(&pool)
    .await
    .unwrap();
    let next = claim_next(&service, worker, project, at(4)).await;
    assert!(next.run.unwrap().escalation_model.is_none());
    let invalidated: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM runs r JOIN events e ON e.run_id=r.id
        JOIN task_escalations te ON te.trigger_run_id=r.id
        WHERE r.id=$1 AND e.resource_revision=r.revision AND te.invalidated_at IS NOT NULL
        AND e.payload->>'event_type'='run.escalation_skipped')",
    )
    .bind(first.run.unwrap().id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(invalidated);
}

#[tokio::test]
async fn incompatible_model_worker_cannot_strand_a_tagged_retry() {
    let Some(db) = migrated_test_db_or_skip("ats05_worker_tags").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-tags@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-tags", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let builder = seed_model_worker(&pool, "builder", project, owner, &[]).await;
    let specialist =
        seed_model_worker(&pool, "specialist", project, owner, &[ESCALATION_MODEL]).await;
    sqlx::query("UPDATE workers SET capability_tags=ARRAY['linux'] WHERE id IN ($1,$2)")
        .bind(builder)
        .bind(specialist)
        .execute(&pool)
        .await
        .unwrap();
    let service = QueueService::new(pool.clone());
    let task = create_queued_task(&service, project, owner, "Tagged retry", at(0)).await;
    sqlx::query("UPDATE tasks SET required_capabilities=ARRAY['linux'] WHERE id=$1")
        .bind(task)
        .execute(&pool)
        .await
        .unwrap();
    let first = claim_next(&service, builder, project, at(1)).await;
    complete_result(
        &service,
        &BudgetSpendCompletionHook::new(),
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "assertion failed at parser.rs:42: left != right",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task).await, 1);
    sqlx::query("UPDATE workers SET capability_tags='{}' WHERE id=$1")
        .bind(specialist)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        try_claim_next(&service, specialist, project, at(3))
            .await
            .is_none()
    );
    let next = claim_next(&service, builder, project, at(4)).await;
    assert!(next.run.unwrap().escalation_model.is_none());
    assert_eq!(
        skip_event_reason(&pool, first.run.unwrap().id)
            .await
            .as_deref(),
        Some("model_unavailable")
    );
}

#[tokio::test]
async fn competing_escalation_claims_reserve_budget_and_only_one_applies() {
    let Some(db) = migrated_test_db_or_skip("ats05_competing_budget").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-competing@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-competing", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    sqlx::query(
        "INSERT INTO budget_limits (id, project_id, scope, limit_micros) \
         VALUES ($1, $2, 'project', 900000)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(&pool)
    .await
    .expect("insert budget limit");
    let worker_a = seed_model_worker(
        &pool,
        "ats05-competing-worker-a",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let worker_b = seed_model_worker(
        &pool,
        "ats05-competing-worker-b",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    add_second_desk(&pool, project).await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_a =
        create_queued_task(&service, project, owner, "Competing budget task A", at(0)).await;
    let task_b =
        create_queued_task(&service, project, owner, "Competing budget task B", at(0)).await;

    let first_a = claim_next(&service, worker_a, project, at(1)).await;
    let first_b = claim_next(&service, worker_b, project, at(1)).await;
    assert_ne!(
        first_a.command.task_id.expect("task a"),
        first_b.command.task_id.expect("task b")
    );
    complete_result(
        &service,
        &hook,
        &first_a,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("task A substantive failure")),
        None,
        at(2),
    )
    .await;
    complete_result(
        &service,
        &hook,
        &first_b,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result("task B substantive failure")),
        None,
        at(2),
    )
    .await;
    assert_eq!(escalation_count(&pool, task_a).await, 1);
    assert_eq!(escalation_count(&pool, task_b).await, 1);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_a).await, None);
    assert_eq!(unconsumed_escalated_run_id(&pool, task_b).await, None);

    // Both retries are claimable concurrently. The project budget covers only one 500000-micro
    // escalation, so the claim transaction must reserve it and invalidate the competing claim.
    let participants = concurrent_claim_pool(db.url()).await;
    let service = QueueService::new(participants.clone());
    let (claimed_a, claimed_b) = tokio::join!(
        try_claim_next(&service, worker_a, project, at(3)),
        try_claim_next(&service, worker_b, project, at(3)),
    );
    participants.close().await;
    let claimed_a = claimed_a.expect("worker A should claim one retry");
    let claimed_b = claimed_b.expect("worker B should claim one retry");
    assert_ne!(
        claimed_a.command.task_id.expect("claimed task a"),
        claimed_b.command.task_id.expect("claimed task b")
    );

    let task_ids = vec![task_a, task_b];
    let escalated_retries: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runs \
         WHERE task_id = ANY($1) AND attempt_number = 2 AND escalation_model IS NOT NULL",
    )
    .bind(&task_ids)
    .fetch_one(&pool)
    .await
    .expect("escalated retry count");
    assert_eq!(escalated_retries, 1);
    let normal_retries: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runs \
         WHERE task_id = ANY($1) AND attempt_number = 2 AND escalation_model IS NULL",
    )
    .bind(&task_ids)
    .fetch_one(&pool)
    .await
    .expect("normal retry count");
    assert_eq!(normal_retries, 1);
    let applied_escalations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM task_escalations \
         WHERE task_id = ANY($1) AND escalated_run_id IS NOT NULL AND invalidated_at IS NULL",
    )
    .bind(&task_ids)
    .fetch_one(&pool)
    .await
    .expect("applied escalation count");
    assert_eq!(applied_escalations, 1);
    let invalidated_task: Uuid = sqlx::query_scalar(
        "SELECT task_id FROM task_escalations \
         WHERE task_id = ANY($1) AND invalidated_at IS NOT NULL \
           AND invalidation_reason = 'budget_insufficient'",
    )
    .bind(&task_ids)
    .fetch_one(&pool)
    .await
    .expect("invalidated budget escalation");
    let trigger_run_id: Uuid =
        sqlx::query_scalar("SELECT trigger_run_id FROM task_escalations WHERE task_id = $1")
            .bind(invalidated_task)
            .fetch_one(&pool)
            .await
            .expect("invalidated trigger run");
    assert_eq!(
        skip_event_reason(&pool, trigger_run_id).await.as_deref(),
        Some("budget_insufficient")
    );
    let (active_reservations, reserved_cost): (i64, i64) = sqlx::query_as(
        "SELECT count(*), COALESCE(SUM(cost_micros), 0)::bigint \
         FROM budget_reservations WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("escalation reservation");
    assert_eq!(active_reservations, 2, "one reservation for each retry");
    assert_eq!(priced_reservation_count(&pool, project).await, 1);
    assert_eq!(reserved_cost, 500_000);
    assert_eq!(escalation_count(&pool, task_a).await, 1);
    assert_eq!(escalation_count(&pool, task_b).await, 1);
}

#[tokio::test]
async fn repeated_rust_panic_with_changing_thread_ids_never_consumes_escalation() {
    let Some(db) = migrated_test_db_or_skip("ats05_panic_thread_id_repeat").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-panic-thread@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-panic-thread", owner).await;
    configure_project(&pool, project, Some("cargo test"), json!({})).await;
    let worker = seed_model_worker(
        &pool,
        "ats05-panic-thread-worker",
        project,
        owner,
        &[ESCALATION_MODEL],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
        same_signature_limit: 1,
        max_distinct_attempts: 10,
        multiple_blocker_limit: 2,
    });
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Repeated Rust panic with changing thread ids",
        at(0),
    )
    .await;
    sqlx::query("UPDATE tasks SET max_attempts = 8 WHERE id = $1")
        .bind(task_id)
        .execute(&pool)
        .await
        .expect("raise attempt budget for panic regression");

    let panic_with_thread_id = |thread_id: u64| {
        format!(
            "thread 'parser_tests' ({thread_id}) panicked at src/parser.rs:42:5:\n\
             assertion failed: parser dotted keys\n\
             note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace"
        )
    };

    let first = claim_next(&service, worker, project, at(1)).await;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(&panic_with_thread_id(3_593_979))),
        None,
        at(2),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);

    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook =
        BudgetSpendCompletionHook::new().with_review_limits(ReviewFeedbackLimits {
            same_signature_limit: 1,
            max_distinct_attempts: 10,
            multiple_blocker_limit: 2,
        });
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run_id = second.run.as_ref().expect("run").id;
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(&panic_with_thread_id(87_123))),
        None,
        at(4),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, _, _, model, _, _) = run_escalation(&pool, second_run_id).await;
    assert!(reason.is_none());
    assert!(model.is_none());
    assert_eq!(
        skip_event_reason(&pool, second_run_id).await.as_deref(),
        Some("hypothesis_repeated")
    );

    // A genuinely new panic diagnostic still uses the task's single available transition once.
    let third = claim_next(&restarted_service, worker, project, at(5)).await;
    complete_result(
        &restarted_service,
        &restarted_hook,
        &third,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "thread 'lexer_tests' (99123) panicked at src/lexer.rs:17:9:\nassertion failed: unknown token",
        )),
        None,
        at(6),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let next = claim_next(&restarted_service, worker, project, at(7)).await;
    assert_eq!(
        next.run
            .as_ref()
            .expect("escalated run")
            .escalation_model
            .as_deref(),
        Some(ESCALATION_MODEL)
    );
}

#[tokio::test]
async fn approved_target_identical_to_current_implementation_model_keeps_transition() {
    let Some(db) = migrated_test_db_or_skip("ats05_identical_target_model").await else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "ats05-identical-model@example.test", "owner").await;
    let project = seed_project(&pool, "ats05-identical-model", owner).await;
    configure_project(&pool, project, Some("cargo test"), enabled_settings()).await;
    // The programmer implementation model is the same as the approved escalation target.
    sqlx::query(
        "UPDATE instance_role_model_defaults SET model = $1, variant = NULL \
         WHERE role_key = 'programmer'",
    )
    .bind(ESCALATION_MODEL)
    .execute(&pool)
    .await
    .expect("set programmer model to escalation target");
    let stronger_model = "openai/gpt-6.3-astra";
    let worker = seed_model_worker(
        &pool,
        "ats05-identical-model-worker",
        project,
        owner,
        &[ESCALATION_MODEL, stronger_model],
    )
    .await;
    let service = QueueService::new(pool.clone());
    let hook = BudgetSpendCompletionHook::new();
    let task_id = create_queued_task(
        &service,
        project,
        owner,
        "Identical target model task",
        at(0),
    )
    .await;

    let first = claim_next(&service, worker, project, at(1)).await;
    let first_run_id = first.run.as_ref().expect("run").id;
    complete_result(
        &service,
        &hook,
        &first,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "assertion failed: parser dotted keys",
        )),
        None,
        at(2),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 0);
    let (reason, failure, hypothesis, model, cost, trigger) =
        run_escalation(&pool, first_run_id).await;
    assert!(reason.is_none());
    assert!(failure.is_none());
    assert!(hypothesis.is_none());
    assert!(model.is_none());
    assert!(cost.is_none());
    assert!(trigger.is_none());
    assert_eq!(
        skip_event_reason(&pool, first_run_id).await.as_deref(),
        Some("model_unavailable")
    );

    // Switching to a genuinely stronger approved target preserves the unconsumed transition.
    configure_project(
        &pool,
        project,
        Some("cargo test"),
        json!({
            "escalation": {
                "enabled": true,
                "model": stronger_model,
                "approved_models": [stronger_model],
                "estimated_cost_micros": 500_000
            }
        }),
    )
    .await;
    let restarted_service = QueueService::new(pool.clone());
    let restarted_hook = BudgetSpendCompletionHook::new();
    let second = claim_next(&restarted_service, worker, project, at(3)).await;
    let second_run_id = second.run.as_ref().expect("run").id;
    complete_result(
        &restarted_service,
        &restarted_hook,
        &second,
        CommandCompletionStatus::Succeeded,
        Some(verify_failure_result(
            "assertion failed: lexer tokenizer rejected dotted key",
        )),
        None,
        at(4),
    )
    .await;
    assert_eq!(task_status(&pool, task_id).await, TaskStatus::Ready);
    assert_eq!(escalation_count(&pool, task_id).await, 1);
    let (reason, _, _, model, cost, trigger) = run_escalation(&pool, second_run_id).await;
    assert_eq!(
        reason.as_deref(),
        Some("new_hypothesis_after_substantive_failure")
    );
    assert_eq!(model.as_deref(), Some(stronger_model));
    assert_eq!(cost, Some(500_000));
    assert_eq!(trigger, Some(second_run_id));
    let next = claim_next(&restarted_service, worker, project, at(5)).await;
    let next_run = next.run.as_ref().expect("escalated run");
    assert_eq!(next_run.escalation_model.as_deref(), Some(stronger_model));
}
