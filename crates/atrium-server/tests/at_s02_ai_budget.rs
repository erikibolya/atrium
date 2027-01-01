//! AT-S02 real-Postgres tests: deterministic AI estimate (including review), atomic last-capacity
//! reservation, success/cancel/timeout/missing-data/repeated-delivery semantics, zero-vs-unknown
//! price preservation, and read-only Hub budget status with waiting reasons.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p3_04_support;
mod support;

use std::sync::Arc;

use atrium_contracts::budgets::{
    BudgetGateDecision as WireDecision, BudgetGateReasonCode as WireReason,
};
use atrium_contracts::domain::ReviewVerdict as WireVerdict;
use atrium_contracts::worker::{
    AgentRunStats, CommitSummary, ReviewerOutcome, RunTaskResult, VerifyEvidence,
};
use atrium_core::budget::{
    BudgetGateDecision as CoreDecision, BudgetLimit, DEFAULT_AGENT_TOKEN_ESTIMATE, ModelCallPhase,
    ModelPrice, ReportedUsage, TokenEstimate, UnknownCostPolicy, estimate_model_call,
    estimate_run_budget,
};
use atrium_server::budgets::{
    BudgetActor, BudgetError, BudgetGateService, BudgetLimitService, BudgetSpendCompletionHook,
    BudgetStatusService, GateRequest, ModelCallReservationRequest, ModelCallSettlementReport,
    ModelCallSettlementRequest, ReplaceBudgetLimitsInput, RunPhaseUsage, TaskBudgetLimitRecord,
    cancel_model_call_in_tx, ensure_run_admission_reservation_in_tx,
    estimate_and_reserve_run_in_tx, estimate_design_generation_in_tx, estimate_run_in_tx,
    gate_and_reserve_in_tx, model_call_reservation_valid_in_tx, record_run_phase_usage_in_tx,
    release_expired_reservations, reserve_model_call_in_tx, run_phase_reservation_valid_in_tx,
    settle_model_call_in_tx, settle_model_call_report_in_tx,
};
use atrium_server::queue::{
    CancelTaskRequest, ClaimContext, CommandCompletionHook, CommandCompletionStatus, CommandKind,
    CompleteCommandRequest, CompletionContext, CompletionHookFuture, EnqueueRunTaskRequest,
    QueueActor, QueueError, QueueService, QueueTaskRequest, RenewLeaseRequest, cancel_task_in_tx,
};
use atrium_server::supervisor::SupervisorService;
use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::{Duration, Month, OffsetDateTime};
use tokio::sync::{Barrier, Notify};
use uuid::Uuid;

use p3_04_support::{
    TestApp, login, seed_account, seed_project, seed_task, seed_worker, send_json,
};
use support::db::{
    acquire_advisory_lock, install_reservation_consumption_pause_trigger,
    install_reservation_expiry_pause_trigger, migrated_test_db_or_skip, release_advisory_lock,
    wait_for_lock_wait,
};

type ReleasedReservationRow = (
    String,
    String,
    Option<String>,
    Option<OffsetDateTime>,
    Option<Uuid>,
);
type ReservationReplayState = (
    String,
    String,
    Option<String>,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
    Option<Uuid>,
);

type BetweenReservationState = (
    String,
    String,
    Option<String>,
    Option<OffsetDateTime>,
    Option<Uuid>,
);

fn fixed_now() -> OffsetDateTime {
    time::Date::from_calendar_date(2026, Month::December, 15)
        .expect("date")
        .with_hms(12, 0, 0)
        .expect("time")
        .assume_utc()
}

async fn seed_project_task(pool: &PgPool, slug: &str) -> (Uuid, Uuid, Uuid) {
    let owner = seed_account(pool, &format!("{slug}@at-s02.test"), "member").await;
    let project = seed_project(pool, slug, owner).await;
    let task = seed_task(pool, project, &format!("Task {slug}")).await;
    (owner, project, task)
}

async fn seed_run(pool: &PgPool, task_id: Uuid, attempt: i32) -> Uuid {
    let run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, $3, 'running')",
    )
    .bind(run)
    .bind(task_id)
    .bind(attempt)
    .execute(pool)
    .await
    .expect("run");
    run
}

async fn set_limits(
    pool: &PgPool,
    project: Uuid,
    project_micros: Option<u64>,
    now: OffsetDateTime,
) {
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(project_micros, None),
                daily_limit: BudgetLimit::new(project_micros, None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            now,
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("limits");
}

async fn set_limits_with_task(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    project_micros: Option<u64>,
    task_micros: Option<u64>,
    now: OffsetDateTime,
) {
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(project_micros, None),
                daily_limit: BudgetLimit::new(project_micros, None),
                task_limits: vec![TaskBudgetLimitRecord {
                    task_id: task,
                    limit: BudgetLimit::new(task_micros, None),
                }],
                expected_revision: None,
                if_match: None,
            },
            now,
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("limits with task");
}

fn priced_agent_estimate() -> atrium_core::budget::ModelCallEstimate {
    estimate_model_call(
        ModelCallPhase::Agent,
        TokenEstimate::new(40, 20),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    )
}

fn priced_reviewer_estimate() -> atrium_core::budget::ModelCallEstimate {
    estimate_model_call(
        ModelCallPhase::Reviewer,
        TokenEstimate::new(20, 10),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    )
}

async fn seed_worker_at(pool: &PgPool, key: &str, now: OffsetDateTime) -> Uuid {
    let worker = seed_worker(pool, key).await;
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2 WHERE id = $1")
        .bind(worker)
        .bind(now)
        .execute(pool)
        .await
        .expect("worker heartbeat");
    worker
}

async fn configure_priced_ai_budget(pool: &PgPool, project: Uuid) {
    sqlx::query(
        "UPDATE projects SET verify_command = 'verify.sh', settings = $1::jsonb WHERE id = $2",
    )
    .bind(
        json!({
            "ai_budget": {
                "agent_input_tokens": 40,
                "agent_output_tokens": 20,
                "reviewer_input_tokens": 20,
                "reviewer_output_tokens": 10,
                "pricing": {
                    "input_micros_per_million_tokens": 1_000_000,
                    "output_micros_per_million_tokens": 1_000_000
                }
            }
        })
        .to_string(),
    )
    .bind(project)
    .execute(pool)
    .await
    .expect("ai budget settings");
}

fn approved_result_with_ai_usage(agent_cost: u64, reviewer_cost: u64) -> serde_json::Value {
    let mut stats = serde_json::Map::new();
    stats.insert(
        "ai_usage".to_owned(),
        json!({
            "agent": {
                "input_tokens": 40,
                "output_tokens": 20,
                "cost_micros": agent_cost,
                "cost_known": true,
                "tokens_known": true
            },
            "reviewer": {
                "input_tokens": 20,
                "output_tokens": 10,
                "cost_micros": reviewer_cost,
                "cost_known": true,
                "tokens_known": true
            }
        }),
    );
    let result = RunTaskResult {
        branch_name: Some("atrium/task-s02".to_owned()),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: vec![CommitSummary {
            sha: "head222".to_owned(),
            subject: "Implement task".to_owned(),
        }],
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: None,
        verify: Some(VerifyEvidence {
            command: "verify.sh".to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 12,
            output: "tests passed".to_owned(),
            output_truncated: false,
        }),
        agent: Some(AgentRunStats {
            session_id: Some("ses_s02".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(50),
            usage: atrium_contracts::common::TokenUsage {
                input_tokens: 60,
                output_tokens: 30,
                cost_micros: agent_cost.saturating_add(reviewer_cost),
            },
            stats,
        }),
        reviewer: Some(ReviewerOutcome {
            verdict: Some(WireVerdict::Approve),
            findings: Vec::new(),
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_s02".to_owned()),
            model: None,
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed task".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    };
    serde_json::to_value(result).expect("run result")
}

async fn spend_summary(pool: &PgPool, project: Uuid) -> (i64, i64) {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE project_id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("spend count");
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend total");
    (count, total)
}

fn reservation_request(
    project: Uuid,
    task: Uuid,
    run: Option<Uuid>,
    key: &str,
    estimate: atrium_core::budget::ModelCallEstimate,
    now: OffsetDateTime,
) -> ModelCallReservationRequest {
    ModelCallReservationRequest {
        project_id: project,
        task_id: task,
        run_id: run,
        phase: ModelCallPhase::Agent,
        estimate: Some(estimate),
        reservation_key: key.to_owned(),
        ttl: Duration::minutes(30),
        now,
        actor: None,
        unknown_policy: UnknownCostPolicy::default(),
    }
}

#[tokio::test]
async fn estimate_run_includes_review_and_distinguishes_zero_unknown_price() {
    let Some(db) = migrated_test_db_or_skip(
        "estimate_run_includes_review_and_distinguishes_zero_unknown_price",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-estimate").await;
    let now = fixed_now();

    // Missing pricing: unknown cost, never fabricated zero.
    let mut tx = pool.begin().await.expect("tx");
    let unknown = estimate_run_in_tx(&mut tx, project, task)
        .await
        .expect("estimate unknown");
    tx.commit().await.expect("commit");
    assert_eq!(unknown.cost_micros, None);
    assert!(!unknown.cost_known);
    assert!(unknown.reviewer.is_some());
    assert_eq!(unknown.reservation_amount().cost_micros, 0);

    // Configured positive price: agent + reviewer included.
    sqlx::query("UPDATE projects SET settings = $1::jsonb WHERE id = $2")
        .bind(
            json!({
                "ai_budget": {
                    "agent_input_tokens": 100,
                    "agent_output_tokens": 50,
                    "reviewer_input_tokens": 40,
                    "reviewer_output_tokens": 20,
                    "pricing": {
                        "input_micros_per_million_tokens": 1_000_000,
                        "output_micros_per_million_tokens": 2_000_000
                    }
                }
            })
            .to_string(),
        )
        .bind(project)
        .execute(pool)
        .await
        .expect("settings priced");
    let mut tx = pool.begin().await.expect("tx");
    let priced = estimate_run_in_tx(&mut tx, project, task)
        .await
        .expect("estimate priced");
    tx.commit().await.expect("commit");
    // agent: 100*1 + 50*2 = 200; reviewer: 40*1 + 20*2 = 80; total 280.
    assert_eq!(priced.cost_micros, Some(280));
    assert!(priced.cost_known);
    assert_eq!(priced.reservation_amount().total_tokens(), 210);

    // Audit tasks never include a reviewer estimate.
    let audit = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, kind, status) VALUES ($1, $2, 'Audit', 'audit', 'ready')")
        .bind(audit)
        .bind(project)
        .execute(pool)
        .await
        .expect("audit task");
    let mut tx = pool.begin().await.expect("tx");
    let audit_estimate = estimate_run_in_tx(&mut tx, project, audit)
        .await
        .expect("audit estimate");
    tx.commit().await.expect("commit");
    assert_eq!(audit_estimate.cost_micros, Some(200));
    assert!(audit_estimate.reviewer.is_none());

    // Explicit zero price is known zero, not unknown.
    sqlx::query("UPDATE projects SET settings = $1::jsonb WHERE id = $2")
        .bind(
            json!({
                "ai_budget": {
                    "agent_input_tokens": 100,
                    "agent_output_tokens": 50,
                    "reviewer_input_tokens": 40,
                    "reviewer_output_tokens": 20,
                    "pricing": {
                        "input_micros_per_million_tokens": 0,
                        "output_micros_per_million_tokens": 0
                    }
                }
            })
            .to_string(),
        )
        .bind(project)
        .execute(pool)
        .await
        .expect("settings free");
    let mut tx = pool.begin().await.expect("tx");
    let free = estimate_run_in_tx(&mut tx, project, task)
        .await
        .expect("estimate free");
    tx.commit().await.expect("commit");
    assert_eq!(free.cost_micros, Some(0));
    assert!(free.cost_known);
    let _ = now;
}

#[tokio::test]
async fn two_concurrent_requests_for_last_capacity_only_one_passes() {
    let Some(db) =
        migrated_test_db_or_skip("two_concurrent_requests_for_last_capacity_only_one_passes").await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, _task) = seed_project_task(pool, "s02-last-capacity").await;
    let task_a = seed_task(pool, project, "Last capacity A").await;
    let task_b = seed_task(pool, project, "Last capacity B").await;
    let now = fixed_now();
    set_limits(pool, project, Some(100), now).await;
    // Estimate each call at 60 micros (40 input + 20 output at 1 micro/token); only one fits 100.
    let estimate = priced_agent_estimate();
    assert_eq!(estimate.cost_micros, Some(60));

    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for (task, key) in [(task_a, "call:a"), (task_b, "call:b")] {
        let pool = pool.clone();
        let barrier = Arc::clone(&barrier);
        let request = reservation_request(project, task, None, key, estimate, now);
        handles.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.expect("tx");
            barrier.wait().await;
            let result = reserve_model_call_in_tx(&mut tx, &request).await;
            match result {
                Ok(outcome) => {
                    tx.commit().await.expect("commit");
                    Ok(outcome)
                }
                Err(error) => {
                    tx.rollback().await.expect("rollback");
                    Err(error)
                }
            }
        }));
    }
    let mut allowed = 0;
    let mut waiting = 0;
    for handle in handles {
        let outcome = handle.await.expect("join").expect("gate outcome");
        match outcome.decision() {
            CoreDecision::Allow => {
                allowed += 1;
                assert!(outcome.reservation_id.is_some());
            }
            CoreDecision::Wait => waiting += 1,
            CoreDecision::Block => panic!("unexpected block"),
        }
    }
    assert_eq!(
        allowed, 1,
        "only one concurrent request may take the last capacity"
    );
    assert_eq!(waiting, 1);
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active");
    assert_eq!(active, 1);
    let reserved_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("reserved");
    assert_eq!(reserved_total, 60);

    // Whole-run reservation path also serializes and reuses the same key on repeated ticks.
    let task_c = seed_task(pool, project, "Run estimate task").await;
    let task_d = seed_task(pool, project, "Run estimate task 2").await;
    sqlx::query("UPDATE projects SET settings = $1::jsonb WHERE id = $2")
        .bind(
            json!({
                "ai_budget": {
                    "agent_input_tokens": 10,
                    "agent_output_tokens": 10,
                    "reviewer_input_tokens": 10,
                    "reviewer_output_tokens": 10,
                    "pricing": {
                        "input_micros_per_million_tokens": 1_000_000,
                        "output_micros_per_million_tokens": 1_000_000
                    }
                }
            })
            .to_string(),
        )
        .bind(project)
        .execute(pool)
        .await
        .expect("settings");
    // Existing 60 reservation leaves 40; each run estimate is 40 => only one fits exactly.
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for task in [task_c, task_d] {
        let pool = pool.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.expect("tx");
            let request = GateRequest::new(project, now).with_task(task);
            barrier.wait().await;
            let result = estimate_and_reserve_run_in_tx(&mut tx, &request).await;
            match result {
                Ok((outcome, estimate)) => {
                    tx.commit().await.expect("commit");
                    Ok((outcome, estimate))
                }
                Err(error) => {
                    tx.rollback().await.expect("rollback");
                    Err(error)
                }
            }
        }));
    }
    let mut run_allowed = 0;
    let mut run_waiting = 0;
    for handle in handles {
        let (outcome, estimate) = handle.await.expect("join").expect("run gate");
        assert_eq!(estimate.cost_micros, Some(40));
        match outcome.decision() {
            CoreDecision::Allow => run_allowed += 1,
            CoreDecision::Wait => run_waiting += 1,
            CoreDecision::Block => panic!("unexpected block"),
        }
    }
    assert_eq!(run_allowed, 1);
    assert_eq!(run_waiting, 1);
    // Repeat tick on allowed task reuses the active run reservation instead of creating another.
    let allowed_task: Uuid = sqlx::query_scalar(
        "SELECT task_id FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active' AND phase = 'run'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("run reservation task");
    let mut tx = pool.begin().await.expect("tx");
    let before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND phase = 'run'",
    )
    .bind(project)
    .fetch_one(tx.as_mut())
    .await
    .expect("count");
    let replay = estimate_and_reserve_run_in_tx(
        &mut tx,
        &GateRequest::new(project, now + Duration::seconds(1)).with_task(allowed_task),
    )
    .await
    .expect("repeat estimate");
    tx.commit().await.expect("commit");
    assert_eq!(replay.0.decision(), CoreDecision::Allow);
    let after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND phase = 'run'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("count after");
    assert_eq!(
        before, after,
        "repeated scheduler tick must reuse active reservation"
    );
}

#[tokio::test]
async fn reviewer_call_and_whole_run_estimate_reserve_capacity_before_execution() {
    let Some(db) = migrated_test_db_or_skip(
        "reviewer_call_and_whole_run_estimate_reserve_capacity_before_execution",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-reviewer-reserve").await;
    let now = fixed_now();
    // Agent: (40+20) tokens -> 60 micros; reviewer: (20+10) tokens -> 30 micros; run total 90.
    sqlx::query("UPDATE projects SET settings = $1::jsonb WHERE id = $2")
        .bind(
            json!({
                "ai_budget": {
                    "agent_input_tokens": 40,
                    "agent_output_tokens": 20,
                    "reviewer_input_tokens": 20,
                    "reviewer_output_tokens": 10,
                    "pricing": {
                        "input_micros_per_million_tokens": 1_000_000,
                        "output_micros_per_million_tokens": 1_000_000
                    }
                }
            })
            .to_string(),
        )
        .bind(project)
        .execute(pool)
        .await
        .expect("settings");

    // 70 fits the agent alone, but not the agent + reviewer whole-run estimate. The scheduler
    // must reserve reviewer capacity before execution, so the run waits and creates no row.
    set_limits(pool, project, Some(70), now).await;
    let mut tx = pool.begin().await.expect("tx");
    let (waiting, waiting_estimate) =
        estimate_and_reserve_run_in_tx(&mut tx, &GateRequest::new(project, now).with_task(task))
            .await
            .expect("waiting estimate");
    tx.commit().await.expect("commit");
    assert_eq!(
        waiting_estimate.agent.cost_micros,
        Some(60),
        "agent estimate"
    );
    assert_eq!(
        waiting_estimate
            .reviewer
            .expect("reviewer estimate")
            .cost_micros,
        Some(30),
        "reviewer estimate"
    );
    assert_eq!(waiting_estimate.cost_micros, Some(90));
    assert_eq!(
        waiting.decision(),
        CoreDecision::Wait,
        "whole-run reservation must include reviewer capacity before execution"
    );
    let waiting_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_reservations WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("waiting rows");
    assert_eq!(waiting_rows, 0, "a waiting run must not hold capacity");

    // Exactly 90 capacity admits the whole run and stores both agent and reviewer capacity.
    set_limits(pool, project, Some(90), now).await;
    let mut tx = pool.begin().await.expect("tx");
    let (allowed, allowed_estimate) =
        estimate_and_reserve_run_in_tx(&mut tx, &GateRequest::new(project, now).with_task(task))
            .await
            .expect("allowed estimate");
    tx.commit().await.expect("commit");
    assert_eq!(allowed.decision(), CoreDecision::Allow);
    assert_eq!(allowed_estimate.cost_micros, Some(90));
    let reservation_id = allowed.reservation_id.expect("run reservation id");
    let row = sqlx::query(
        "SELECT phase, cost_micros, tokens, cost_known, tokens_known \
         FROM budget_reservations WHERE id = $1",
    )
    .bind(reservation_id)
    .fetch_one(pool)
    .await
    .expect("run reservation row");
    assert_eq!(row.get::<String, _>("phase"), "run");
    assert_eq!(row.get::<i64, _>("cost_micros"), 90);
    assert_eq!(row.get::<i64, _>("tokens"), 90);
    assert!(row.get::<bool, _>("cost_known"));
    assert!(row.get::<bool, _>("tokens_known"));

    // A dedicated reviewer model call reserves its own phase before launch and settles actual
    // usage under reviewer_usage by default.
    let review_task = seed_task(pool, project, "Reviewer call task").await;
    let review_run = seed_run(pool, review_task, 1).await;
    set_limits(pool, project, Some(1_000), now).await;
    let mut tx = pool.begin().await.expect("tx");
    let reviewer_outcome = reserve_model_call_in_tx(
        &mut tx,
        &ModelCallReservationRequest {
            project_id: project,
            task_id: review_task,
            run_id: Some(review_run),
            phase: ModelCallPhase::Reviewer,
            estimate: None,
            reservation_key: "reviewer:run-1".to_owned(),
            ttl: Duration::minutes(30),
            now,
            actor: None,
            unknown_policy: UnknownCostPolicy::default(),
        },
    )
    .await
    .expect("reserve reviewer call");
    tx.commit().await.expect("commit");
    assert_eq!(reviewer_outcome.decision(), CoreDecision::Allow);
    let reviewer_id = reviewer_outcome
        .reservation_id
        .expect("reviewer reservation id");
    let row =
        sqlx::query("SELECT phase, cost_micros, tokens FROM budget_reservations WHERE id = $1")
            .bind(reviewer_id)
            .fetch_one(pool)
            .await
            .expect("reviewer reservation row");
    assert_eq!(row.get::<String, _>("phase"), "reviewer");
    assert_eq!(row.get::<i64, _>("cost_micros"), 30);
    assert_eq!(row.get::<i64, _>("tokens"), 30);

    let mut tx = pool.begin().await.expect("tx");
    let settled = settle_model_call_in_tx(
        &mut tx,
        &ModelCallSettlementRequest {
            reservation_key: "reviewer:run-1".to_owned(),
            usage: ReportedUsage::known(20, 10, 30),
            source: None,
            occurred_at: now + Duration::seconds(1),
            actor: None,
        },
    )
    .await
    .expect("settle reviewer call");
    tx.commit().await.expect("commit");
    assert_eq!(settled.spend.entry.source, "reviewer_usage");
    assert_eq!(settled.spend.entry.cost_micros, 30);
    assert_eq!(settled.reservation_status, "consumed");
}

#[tokio::test]
async fn model_call_success_and_repeated_delivery_consume_once() {
    let Some(db) =
        migrated_test_db_or_skip("model_call_success_and_repeated_delivery_consume_once").await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-success").await;
    let run = seed_run(pool, task, 1).await;
    let now = fixed_now();
    set_limits(pool, project, Some(1_000), now).await;

    let mut tx = pool.begin().await.expect("tx");
    let outcome = reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            Some(run),
            "agent:run-1",
            priced_agent_estimate(),
            now,
        ),
    )
    .await
    .expect("reserve");
    tx.commit().await.expect("commit");
    assert_eq!(outcome.decision(), CoreDecision::Allow);
    let reservation_id = outcome.reservation_id.expect("reservation id");

    let settle = ModelCallSettlementRequest {
        reservation_key: "agent:run-1".to_owned(),
        usage: ReportedUsage::known(40, 20, 60),
        source: None,
        occurred_at: now + Duration::seconds(5),
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let first = settle_model_call_in_tx(&mut tx, &settle)
        .await
        .expect("settle first");
    tx.commit().await.expect("commit");
    assert!(!first.replayed);
    assert_eq!(first.spend.entry.cost_micros, 60);
    assert!(first.spend.entry.cost_known);
    assert!(first.spend.entry.tokens_known);
    assert_eq!(first.reservation_status, "consumed");

    // Repeated delivery with identical actual usage replays without double counting.
    let mut tx = pool.begin().await.expect("tx");
    let replay = settle_model_call_in_tx(&mut tx, &settle)
        .await
        .expect("settle replay");
    tx.commit().await.expect("commit");
    assert!(replay.replayed);
    assert_eq!(replay.spend.entry.id, first.spend.entry.id);

    let ledger_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM spend_ledger WHERE project_id = $1 AND run_id = $2",
    )
    .bind(project)
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("ledger rows");
    assert_eq!(ledger_rows, 1);
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("ledger total");
    assert_eq!(total, 60);
    let ledger_row: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE project_id = $1 AND run_id = $2",
    )
    .bind(project)
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("exact ledger row");
    assert_eq!(
        ledger_row,
        (60, 40, 20, true, true),
        "repeated delivery must preserve one exact ledger row without double counting"
    );
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("events");
    assert_eq!(events, 1);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audits");
    assert_eq!(audits, 1);
    let row = sqlx::query("SELECT status, released_reason FROM budget_reservations WHERE id = $1")
        .bind(reservation_id)
        .fetch_one(pool)
        .await
        .expect("reservation row");
    assert_eq!(row.get::<String, _>("status"), "consumed");
    assert_eq!(
        row.get::<Option<String>, _>("released_reason").as_deref(),
        Some("completed")
    );

    // Conflicting repeated payload is rejected idempotency conflict, no double spend.
    let conflict = ModelCallSettlementRequest {
        usage: ReportedUsage::known(40, 20, 999),
        ..settle.clone()
    };
    let mut tx = pool.begin().await.expect("tx");
    let error = settle_model_call_in_tx(&mut tx, &conflict)
        .await
        .expect_err("conflict");
    tx.rollback().await.expect("rollback");
    assert!(matches!(error, BudgetError::IdempotencyConflict(_)));
    let total_after: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("total after");
    assert_eq!(total_after, 60);
}

#[tokio::test]
async fn same_phase_model_call_reservations_and_changed_source_replay_settle_once() {
    let Some(db) = migrated_test_db_or_skip(
        "same_phase_model_call_reservations_and_changed_source_replay_settle_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-same-phase-model-calls").await;
    let now = fixed_now();
    set_limits(pool, project, Some(10_000), now).await;

    let reserve = |key: &'static str, run: Uuid| {
        let pool = pool.clone();
        async move {
            let mut tx = pool.begin().await.expect("reserve tx");
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(project, task, Some(run), key, priced_agent_estimate(), now),
            )
            .await
            .expect("reserve same-phase model call");
            assert_eq!(outcome.decision(), CoreDecision::Allow);
            tx.commit().await.expect("commit reservation");
        }
    };
    let settle = |key: &'static str, usage: ReportedUsage, source: Option<&'static str>| {
        let pool = pool.clone();
        async move {
            let mut tx = pool.begin().await.expect("settle tx");
            let outcome = settle_model_call_in_tx(
                &mut tx,
                &ModelCallSettlementRequest {
                    reservation_key: key.to_owned(),
                    usage,
                    source: source.map(str::to_owned),
                    occurred_at: now + Duration::seconds(1),
                    actor: None,
                },
            )
            .await;
            if outcome.is_ok() {
                tx.commit().await.expect("commit settlement");
            } else {
                tx.rollback().await.expect("rollback rejected settlement");
            }
            outcome
        }
    };

    // Two distinct reservations for the same phase on one run with identical usage: each call
    // must contribute its own ledger row exactly once (never collapse into one replay nor conflict).
    let identical_run = seed_run(pool, task, 1).await;
    reserve("agent:same-phase-identical-a", identical_run).await;
    reserve("agent:same-phase-identical-b", identical_run).await;
    let identical_usage = ReportedUsage::known(40, 20, 60);
    let first_identical = settle("agent:same-phase-identical-a", identical_usage, None)
        .await
        .expect("settle first identical call");
    let second_identical = settle("agent:same-phase-identical-b", identical_usage, None)
        .await
        .expect("settle second identical call");
    assert!(!first_identical.replayed);
    assert!(!second_identical.replayed);
    assert_ne!(
        first_identical.spend.entry.id, second_identical.spend.entry.id,
        "distinct reservations must not share one spend ledger row"
    );
    assert_eq!(first_identical.reservation_status, "consumed");
    assert_eq!(second_identical.reservation_status, "consumed");
    let identical_rows: Vec<(Uuid, String, i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT id, source, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1 ORDER BY cost_micros, id",
    )
    .bind(identical_run)
    .fetch_all(pool)
    .await
    .expect("identical ledger rows");
    assert_eq!(identical_rows.len(), 2);
    for row in &identical_rows {
        assert_eq!(
            (row.1.as_str(), row.2, row.3, row.4, row.5, row.6),
            ("run_usage", 60, 40, 20, true, true)
        );
    }
    let identical_totals: (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                COALESCE(SUM(tokens_in), 0)::bigint, \
                COALESCE(SUM(tokens_out), 0)::bigint \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(identical_run)
    .fetch_one(pool)
    .await
    .expect("identical totals");
    assert_eq!(
        identical_totals,
        (120, 80, 40),
        "both distinct identical-usage calls must contribute exactly once"
    );
    for outcome in [&first_identical, &second_identical] {
        let replay = settle(
            if outcome.spend.entry.id == first_identical.spend.entry.id {
                "agent:same-phase-identical-a"
            } else {
                "agent:same-phase-identical-b"
            },
            identical_usage,
            None,
        )
        .await
        .expect("replay identical call");
        assert!(replay.replayed);
        assert_eq!(replay.spend.entry.id, outcome.spend.entry.id);
    }
    let identical_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(identical_run)
    .fetch_one(pool)
    .await
    .expect("identical events");
    assert_eq!(identical_events, 2);
    let identical_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
    )
    .bind(identical_run.to_string())
    .fetch_one(pool)
    .await
    .expect("identical audits");
    assert_eq!(identical_audits, 2);

    // Two distinct same-phase reservations with differing usage must each be recorded once with
    // their own amounts rather than rejecting the second call as an idempotency conflict.
    let differing_run = seed_run(pool, task, 2).await;
    reserve("agent:same-phase-differing-a", differing_run).await;
    reserve("agent:same-phase-differing-b", differing_run).await;
    let first_differing = settle(
        "agent:same-phase-differing-a",
        ReportedUsage::known(40, 20, 60),
        None,
    )
    .await
    .expect("settle first differing call");
    let second_differing = settle(
        "agent:same-phase-differing-b",
        ReportedUsage::known(50, 30, 70),
        None,
    )
    .await
    .expect("settle second differing call");
    assert!(!first_differing.replayed);
    assert!(!second_differing.replayed);
    assert_ne!(
        first_differing.spend.entry.id,
        second_differing.spend.entry.id
    );
    let differing_rows: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
         WHERE run_id = $1 ORDER BY cost_micros",
    )
    .bind(differing_run)
    .fetch_all(pool)
    .await
    .expect("differing ledger rows");
    assert_eq!(differing_rows, vec![(60, 40, 20), (70, 50, 30)]);
    let differing_totals: (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                COALESCE(SUM(tokens_in), 0)::bigint, \
                COALESCE(SUM(tokens_out), 0)::bigint \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(differing_run)
    .fetch_one(pool)
    .await
    .expect("differing totals");
    assert_eq!(differing_totals, (130, 90, 50));
    for (key, usage, expected_id) in [
        (
            "agent:same-phase-differing-a",
            ReportedUsage::known(40, 20, 60),
            first_differing.spend.entry.id,
        ),
        (
            "agent:same-phase-differing-b",
            ReportedUsage::known(50, 30, 70),
            second_differing.spend.entry.id,
        ),
    ] {
        let replay = settle(key, usage, None)
            .await
            .expect("replay differing call");
        assert!(replay.replayed);
        assert_eq!(replay.spend.entry.id, expected_id);
    }
    let differing_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(differing_run)
    .fetch_one(pool)
    .await
    .expect("differing events");
    assert_eq!(differing_events, 2);

    // Replaying one reservation under a changed source label is a conflicting replay: it must
    // not append a second spend row/event/audit or lose the original consumption.
    let source_run = seed_run(pool, task, 3).await;
    reserve("agent:source-change", source_run).await;
    let original_usage = ReportedUsage::known(40, 20, 60);
    let original = settle("agent:source-change", original_usage, None)
        .await
        .expect("settle original source");
    assert!(!original.replayed);
    assert_eq!(original.spend.entry.source, "run_usage");
    let changed = settle("agent:source-change", original_usage, Some("changed_usage"))
        .await
        .expect_err("changed-source replay must conflict");
    assert!(
        matches!(changed, BudgetError::IdempotencyConflict(_)),
        "{changed:?}"
    );
    let source_rows: Vec<(i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(source_run)
    .fetch_all(pool)
    .await
    .expect("source ledger rows");
    assert_eq!(
        source_rows,
        vec![(60, 40, 20, true, true)],
        "conflicting changed-source replay must not add spend"
    );
    let source_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE run_id = $1",
    )
    .bind(source_run)
    .fetch_one(pool)
    .await
    .expect("source total");
    assert_eq!(source_total, 60);
    let source_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(source_run)
    .fetch_one(pool)
    .await
    .expect("source events");
    assert_eq!(source_events, 1);
    let source_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
    )
    .bind(source_run.to_string())
    .fetch_one(pool)
    .await
    .expect("source audits");
    assert_eq!(source_audits, 1);
    let source_reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE reservation_key = $1",
    )
    .bind("agent:source-change")
    .fetch_one(pool)
    .await
    .expect("source reservation");
    assert_eq!(
        source_reservation,
        ("consumed".to_owned(), Some("completed".to_owned()))
    );
    let original_replay = settle("agent:source-change", original_usage, None)
        .await
        .expect("original replay still works");
    assert!(original_replay.replayed);
    assert_eq!(original_replay.spend.entry.id, original.spend.entry.id);
}

#[tokio::test]
async fn keyed_first_allows_only_a_distinct_reserved_call_to_arrive_generically() {
    let Some(db) = migrated_test_db_or_skip("s02_keyed_first").await else {
        return;
    };
    let pool = db.pool();
    let (_, project, task) = seed_project_task(pool, "s02-keyed-first").await;
    let run = seed_run(pool, task, 1).await;
    let now = fixed_now();
    set_limits(pool, project, Some(10_000), now).await;
    let reserve = |key: &'static str, phase, estimate| async move {
        let mut tx = pool.begin().await.unwrap();
        let decision = reserve_model_call_in_tx(
            &mut tx,
            &ModelCallReservationRequest {
                phase,
                ..reservation_request(project, task, Some(run), key, estimate, now)
            },
        )
        .await
        .unwrap()
        .decision();
        assert_eq!(decision, CoreDecision::Allow);
        tx.commit().await.unwrap();
    };
    let keyed = |key: &'static str, usage| async move {
        let mut tx = pool.begin().await.unwrap();
        let result = settle_model_call_in_tx(
            &mut tx,
            &ModelCallSettlementRequest {
                reservation_key: key.to_owned(),
                usage,
                source: None,
                occurred_at: now + Duration::seconds(1),
                actor: None,
            },
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        result
    };
    let generic = |usage| async move {
        let mut tx = pool.begin().await.unwrap();
        let mut result = record_run_phase_usage_in_tx(
            &mut tx,
            project,
            task,
            run,
            1,
            &[RunPhaseUsage::new("run_usage", usage, true, true)],
            now + Duration::seconds(2),
            None,
        )
        .await?;
        tx.commit().await.unwrap();
        Ok::<_, BudgetError>(result.pop().unwrap())
    };
    let a = "agent:keyed-first-a";
    let b = "agent:keyed-first-b";
    let usage_a = ReportedUsage::known(40, 20, 60);
    let usage_b = ReportedUsage::known(50, 30, 70);
    reserve(a, ModelCallPhase::Agent, priced_agent_estimate()).await;
    reserve(
        "reviewer:other-phase",
        ModelCallPhase::Reviewer,
        priced_reviewer_estimate(),
    )
    .await;
    let first = keyed(a, usage_a).await;
    assert!(!first.replayed);
    // An unused reviewer slot cannot authorize a conflicting programmer report.
    assert!(matches!(
        generic(usage_b).await,
        Err(BudgetError::IdempotencyConflict(_))
    ));
    assert_run_ledger_counts(pool, run, 1, 60, a, "conflict").await;
    reserve(b, ModelCallPhase::Agent, priced_agent_estimate()).await;
    assert!(generic(usage_a).await.unwrap().replayed);
    assert_eq!(reservation_link_state(pool, b).await.0, "active");
    let second = generic(usage_b).await.expect("unreported same-phase call");
    assert!(!second.replayed);
    assert_ne!(second.entry.id, first.spend.entry.id);
    assert_run_ledger_counts(pool, run, 2, 130, b, "generic").await;
    for (key, usage, id) in [
        (a, usage_a, first.spend.entry.id),
        (b, usage_b, second.entry.id),
    ] {
        let confirmation = keyed(key, usage).await;
        assert!(confirmation.replayed);
        assert_eq!(confirmation.spend.entry.id, id);
        assert_eq!(
            reservation_link_state(pool, key).await,
            ("consumed".into(), Some("completed".into()), Some(id), false)
        );
    }
    let duplicate = generic(usage_b).await.unwrap();
    assert!(duplicate.replayed);
    assert_eq!(duplicate.entry.id, second.entry.id);
    // There is only one generic identity. Even with spare capacity, a changed
    // payload under that identity needs its own reservation key.
    let c = "agent:keyed-first-c";
    reserve(c, ModelCallPhase::Agent, priced_agent_estimate()).await;
    assert!(matches!(
        generic(ReportedUsage::known(90, 50, 101)).await,
        Err(BudgetError::IdempotencyConflict(_))
    ));
    assert_eq!(reservation_link_state(pool, c).await.0, "active");
    assert_eq!(
        reservation_link_state(pool, "reviewer:other-phase").await.0,
        "active"
    );
    assert_run_ledger_counts(pool, run, 2, 130, b, "repeat").await;
    // Both calls were billed to this attempt. Generic confirmation of an
    // existing model call does not constitute a third observation.
    let app = TestApp::new(&db);
    let session = p3_04_support::usage_viewer(&app, project, "keyed").await;
    assert_known_run_usage(&app, &session, project, task, run, [90, 50, 130]).await;
}

#[tokio::test]
async fn terminal_receipt_projects_all_billed_same_phase_model_calls_once() {
    let Some(db) = migrated_test_db_or_skip("terminal_receipt_same_phase_calls").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let now = fixed_now();
    let first = ReportedUsage::known(40, 20, 60);
    for (label, second, expected) in [
        ("differing", ReportedUsage::known(50, 30, 70), [90, 50, 130]),
        ("identical", ReportedUsage::known(40, 20, 60), [80, 40, 120]),
    ] {
        let (_, project, task) =
            seed_project_task(pool, &format!("s02-receipt-ledger-{label}")).await;
        configure_priced_ai_budget(pool, project).await;
        set_limits(pool, project, Some(10_000), now).await;
        let worker = seed_worker_at(pool, &format!("s02-receipt-{label}"), now).await;
        SupervisorService::new(pool.clone())
            .tick(now)
            .await
            .expect("supervisor tick");
        let queue = QueueService::new(pool.clone());
        let claimed = queue
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![project],
                supported_kinds: vec![CommandKind::RunTask],
                available_slots: 1,
                now: now + Duration::seconds(1),
            })
            .await
            .expect("claim")
            .expect("claimed run");
        let run = claimed.run.as_ref().expect("run").id;
        for (index, (key, usage)) in [
            (format!("agent:receipt-{label}-a"), first),
            (format!("agent:receipt-{label}-b"), second),
        ]
        .into_iter()
        .enumerate()
        {
            let mut tx = pool.begin().await.unwrap();
            let reserved = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(
                    project,
                    task,
                    Some(run),
                    &key,
                    priced_agent_estimate(),
                    now + Duration::seconds(2),
                ),
            )
            .await
            .unwrap();
            assert_eq!(reserved.decision(), CoreDecision::Allow);
            let settled = settle_model_call_in_tx(
                &mut tx,
                &ModelCallSettlementRequest {
                    reservation_key: key,
                    usage,
                    source: None,
                    occurred_at: now + Duration::seconds(3 + i64::try_from(index).unwrap()),
                    actor: None,
                },
            )
            .await
            .unwrap();
            assert!(!settled.replayed);
            tx.commit().await.unwrap();
        }
        let viewer = p3_04_support::usage_viewer(&app, project, &format!("receipt-{label}")).await;
        assert_known_run_usage(&app, &viewer, project, task, run, expected).await;
        let mut result = approved_result_with_ai_usage(second.cost_micros.unwrap(), 0);
        let ai_usage = result["agent"]["stats"]["ai_usage"]
            .as_object_mut()
            .expect("ai usage");
        ai_usage.remove("reviewer");
        ai_usage.insert(
            "agent".to_owned(),
            json!({
                "input_tokens": second.input_tokens.unwrap(),
                "output_tokens": second.output_tokens.unwrap(),
                "cost_micros": second.cost_micros.unwrap(),
                "cost_known": true,
                "tokens_known": true
            }),
        );
        let request = CompleteCommandRequest {
            command_id: claimed.command.id,
            worker_id: worker,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            idempotency_key: Some(claimed.command.idempotency_key.clone()),
            status: CommandCompletionStatus::Succeeded,
            result: Some(result),
            error: None,
            usage: None,
            artifacts: Vec::new(),
            started_at: Some(now + Duration::seconds(1)),
            finished_at: Some(now + Duration::seconds(5)),
            now: now + Duration::seconds(5),
        };
        let completed = queue
            .complete_command(&request, app.state.worker_completion_hook())
            .await
            .expect("complete with a receipt repeating one billed call");
        assert!(!completed.replayed);
        let receipt = async || {
            sqlx::query_scalar::<_, serde_json::Value>(
                "SELECT result FROM worker_commands WHERE id=$1",
            )
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .unwrap()
        };
        let original = receipt().await;
        assert_eq!(original["lease_id"], json!(claimed.lease_id));
        let expected_cost = i64::try_from(expected[2]).unwrap();
        let expected_usage = json!({
            "input_tokens": expected[0],
            "output_tokens": expected[1],
            "cost_micros": expected[2]
        });
        let expected_status =
            json!({"input_tokens":"known", "output_tokens":"known", "cost_micros":"known"});
        p3_04_support::assert_run_usage(
            &app,
            &viewer,
            project,
            task,
            run,
            &expected_usage,
            &expected_status,
        )
        .await;
        assert_run_ledger_counts(pool, run, 2, expected_cost, label, "terminal receipt").await;
        let replay = queue
            .complete_command(&request, app.state.worker_completion_hook())
            .await
            .expect("replay terminal receipt");
        assert!(replay.replayed);
        assert_eq!(receipt().await, original);
        p3_04_support::assert_run_usage(
            &app,
            &viewer,
            project,
            task,
            run,
            &expected_usage,
            &expected_status,
        )
        .await;
        assert_run_ledger_counts(pool, run, 2, expected_cost, label, "receipt replay").await;
    }
}

#[tokio::test]
async fn keyed_first_late_usage_stays_on_its_own_run_phase_and_releases_once() {
    let Some(db) = migrated_test_db_or_skip("s02_keyed_late").await else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage_a = ReportedUsage::known(40, 20, 60);
    let usage_b = ReportedUsage::known(50, 30, 70);
    for (label, phase, source, estimate) in [
        (
            "cancelled",
            ModelCallPhase::Agent,
            "run_usage",
            priced_agent_estimate(),
        ),
        (
            "expired",
            ModelCallPhase::Reviewer,
            "reviewer_usage",
            priced_reviewer_estimate(),
        ),
    ] {
        let (_, project, task) = seed_project_task(pool, &format!("late-{label}")).await;
        let run = seed_run(pool, task, 1).await;
        set_limits(pool, project, Some(10_000), now).await;
        let a = format!("{label}-a");
        let b = format!("{label}-b");
        let c = format!("{label}-c");
        let d = format!("{label}-d");
        let reserve = |key: String, run_id, at| async move {
            let mut tx = pool.begin().await.unwrap();
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &ModelCallReservationRequest {
                    phase,
                    ..reservation_request(project, task, run_id, &key, estimate, at)
                },
            )
            .await
            .unwrap();
            assert_eq!(outcome.decision(), CoreDecision::Allow);
            tx.commit().await.unwrap();
        };
        let settle = |key: String, usage, at| async move {
            let mut tx = pool.begin().await.unwrap();
            let result = settle_model_call_in_tx(
                &mut tx,
                &ModelCallSettlementRequest {
                    reservation_key: key,
                    usage,
                    source: None,
                    occurred_at: at,
                    actor: None,
                },
            )
            .await?;
            tx.commit().await.unwrap();
            Ok::<_, BudgetError>(result)
        };
        let late = now + Duration::minutes(32);
        let generic = |usage, complete| async move {
            let mut tx = pool.begin().await.unwrap();
            let mut result = record_run_phase_usage_in_tx(
                &mut tx,
                project,
                task,
                run,
                1,
                &[RunPhaseUsage::new(source, usage, complete, complete)],
                late,
                None,
            )
            .await?;
            tx.commit().await.unwrap();
            Ok::<_, BudgetError>(result.pop().unwrap())
        };
        reserve(a.clone(), Some(run), now).await;
        let first = settle(a.clone(), usage_a, now).await.unwrap();
        assert!(!first.replayed);
        reserve(d.clone(), None, now).await;
        // A task-only reservation is not evidence for a new report on this run.
        assert!(matches!(
            generic(usage_b, true).await,
            Err(BudgetError::IdempotencyConflict(_))
        ));
        assert_eq!(reservation_link_state(pool, &d).await.0, "active");
        reserve(b.clone(), Some(run), now).await;
        let released = if label == "cancelled" {
            let mut tx = pool.begin().await.unwrap();
            let at = now + Duration::seconds(1);
            assert!(cancel_model_call_in_tx(&mut tx, &b, at).await.unwrap());
            tx.commit().await.unwrap();
            at
        } else {
            let at = now + Duration::minutes(31);
            assert_eq!(
                release_expired_reservations(pool, project, at)
                    .await
                    .unwrap(),
                2
            );
            at
        };
        let next = seed_run(pool, task, 2).await;
        reserve(c.clone(), Some(next), late).await;
        // Admission also sweeps the expired task-only estimate, independently
        // of late usage on the first attempt.
        let before = reservation_link_state(pool, &d).await;
        assert_eq!(
            before,
            ("released".into(), Some("expired".into()), None, false)
        );
        let (left, right) = tokio::join!(generic(usage_b, true), generic(usage_b, true));
        let (left, right) = (left.unwrap(), right.unwrap());
        assert_ne!(left.replayed, right.replayed);
        assert_eq!(left.entry.id, right.entry.id);
        assert_ne!(first.spend.entry.id, left.entry.id);
        assert_eq!(
            reservation_link_state(pool, &b).await,
            (
                "released".into(),
                Some(label.into()),
                Some(left.entry.id),
                true
            )
        );
        let confirmed = settle(b.clone(), usage_b, late).await.unwrap();
        assert!(confirmed.replayed);
        assert_eq!(confirmed.spend.entry.id, left.entry.id);
        assert_eq!(
            reservation_link_state(pool, &b).await,
            (
                "released".into(),
                Some(label.into()),
                Some(left.entry.id),
                false
            )
        );
        let at: OffsetDateTime = sqlx::query_scalar(
            "SELECT released_at FROM budget_reservations WHERE reservation_key=$1",
        )
        .bind(&b)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(at, released);
        assert!(matches!(
            generic(usage_b, false).await,
            Err(BudgetError::IdempotencyConflict(_))
        ));
        assert!(matches!(
            settle(a.clone(), usage_b, late).await,
            Err(BudgetError::IdempotencyConflict(_))
        ));
        assert!(matches!(
            settle(b.clone(), usage_a, late).await,
            Err(BudgetError::IdempotencyConflict(_))
        ));
        assert_eq!(
            reservation_link_state(pool, &a).await,
            (
                "consumed".into(),
                Some("completed".into()),
                Some(first.spend.entry.id),
                false
            )
        );
        assert_eq!(
            reservation_link_state(pool, &c).await,
            ("active".into(), None, None, false)
        );
        assert_eq!(reservation_link_state(pool, &d).await, before);
        assert_run_ledger_counts(pool, run, 2, 130, label, "late").await;
        assert_run_ledger_counts(pool, next, 0, 0, label, "next").await;
    }
}

#[tokio::test]
async fn generic_first_with_two_same_phase_reservations_settles_two_rows_once() {
    let Some(db) = migrated_test_db_or_skip(
        "generic_first_with_two_same_phase_reservations_settles_two_rows_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage_a = ReportedUsage::known(40, 20, 60);
    let differing_b = ReportedUsage::known(50, 30, 70);
    for (label, usage_b, settle_a_first) in [
        ("identical-a-first", usage_a, true),
        ("identical-b-first", usage_a, false),
        ("differing-a-first", differing_b, true),
        ("differing-b-first", differing_b, false),
    ] {
        let (_owner, project, task) =
            seed_project_task(pool, &format!("s02-generic-first-two-{label}")).await;
        let run = seed_run(pool, task, 1).await;
        set_limits(pool, project, Some(10_000), now).await;
        let key_a = format!("agent:generic-first-two-{label}-a");
        let key_b = format!("agent:generic-first-two-{label}-b");
        for key in [&key_a, &key_b] {
            let mut tx = pool.begin().await.expect("reserve tx");
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(project, task, Some(run), key, priced_agent_estimate(), now),
            )
            .await
            .expect("reserve same-phase model call");
            assert_eq!(outcome.decision(), CoreDecision::Allow);
            tx.commit().await.expect("commit reservation");
        }

        // The real generic run-phase delivery arrives first while both same-phase reservations are
        // active. It consumes and links only the oldest reservation, leaving the second active to
        // keep holding capacity until its own settlement arrives.
        let mut tx = pool.begin().await.expect("generic tx");
        let generic = record_run_phase_usage_in_tx(
            &mut tx,
            project,
            task,
            run,
            1,
            &[RunPhaseUsage::new("run_usage", usage_a, true, true)],
            now + Duration::seconds(1),
            None,
        )
        .await
        .expect("record generic run phase usage first");
        tx.commit().await.expect("commit generic");
        assert_eq!(generic.len(), 1);
        assert!(
            !generic[0].replayed,
            "{label}: initial generic spend is new"
        );
        let generic_entry_id = generic[0].entry.id;
        let generic_state_a: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id FROM budget_reservations \
             WHERE reservation_key = $1",
        )
        .bind(&key_a)
        .fetch_one(pool)
        .await
        .expect("first reservation generic consumption state");
        assert_eq!(
            generic_state_a,
            (
                "consumed".to_owned(),
                Some("completed".to_owned()),
                Some(generic_entry_id)
            ),
            "{label}: generic delivery consumes and links the oldest reservation once"
        );
        let generic_state_b: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id FROM budget_reservations \
             WHERE reservation_key = $1",
        )
        .bind(&key_b)
        .fetch_one(pool)
        .await
        .expect("second reservation generic consumption state");
        assert_eq!(
            generic_state_b,
            ("active".to_owned(), None, None),
            "{label}: generic delivery leaves the second same-phase reservation active"
        );

        let settle = |key: String, usage: ReportedUsage, at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("settle tx");
                let outcome = settle_model_call_report_in_tx(
                    &mut tx,
                    &ModelCallSettlementReport {
                        reservation_key: key,
                        usage,
                        cost_complete: true,
                        tokens_complete: true,
                        source: None,
                        occurred_at: at,
                        actor: None,
                    },
                )
                .await
                .expect("settle model call");
                tx.commit().await.expect("commit settlement");
                outcome
            }
        };
        let settles_first_usage = if settle_a_first { usage_a } else { usage_b };
        let settles_second_usage = if settle_a_first { usage_b } else { usage_a };
        let first_key = if settle_a_first {
            key_a.clone()
        } else {
            key_b.clone()
        };
        let second_key = if settle_a_first {
            key_b.clone()
        } else {
            key_a.clone()
        };
        let settle_first = settle(
            first_key.clone(),
            settles_first_usage,
            now + Duration::seconds(2),
        )
        .await;
        // With differing usage only reservation A matches the generic row; with identical usage
        // the first keyed settlement confirms the provisional generic link (whichever key arrives
        // first), while the other reservation appends its own row.
        let identical_usage = usage_b == usage_a;
        let first_is_generic_owner = if identical_usage {
            true
        } else {
            settle_a_first
        };
        assert_eq!(
            settle_first.replayed, first_is_generic_owner,
            "{label}: the reservation linked to the generic usage replays its row"
        );
        if first_is_generic_owner {
            assert_eq!(settle_first.spend.entry.id, generic_entry_id);
        } else {
            assert_ne!(settle_first.spend.entry.id, generic_entry_id);
        }
        assert_eq!(settle_first.reservation_status, "consumed");
        let settle_second = settle(
            second_key.clone(),
            settles_second_usage,
            now + Duration::seconds(3),
        )
        .await;
        let second_is_generic_owner = !first_is_generic_owner;
        assert_eq!(
            settle_second.replayed, second_is_generic_owner,
            "{label}: the reservation linked to the generic usage replays its own row"
        );
        if second_is_generic_owner {
            assert_eq!(settle_second.spend.entry.id, generic_entry_id);
        } else {
            assert_ne!(settle_second.spend.entry.id, generic_entry_id);
            assert_ne!(settle_second.spend.entry.id, settle_first.spend.entry.id);
        }
        assert_eq!(settle_second.reservation_status, "consumed");

        let outcomes_by_key: std::collections::BTreeMap<String, Uuid> = [
            (first_key.clone(), settle_first.spend.entry.id),
            (second_key.clone(), settle_second.spend.entry.id),
        ]
        .into_iter()
        .collect();
        let states_before: Vec<(String, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id FROM budget_reservations \
             WHERE reservation_key IN ($1, $2) ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("reservation states");
        assert_eq!(states_before.len(), 2);
        for (status, reason, entry_id) in &states_before {
            assert_eq!(status, "consumed");
            assert_eq!(reason.as_deref(), Some("completed"));
            assert!(
                entry_id.is_some(),
                "{label}: consumed reservation must be linked"
            );
        }
        let linked_ids: std::collections::BTreeSet<Uuid> = states_before
            .iter()
            .filter_map(|(_, _, entry_id)| *entry_id)
            .collect();
        assert_eq!(
            linked_ids.len(),
            2,
            "{label}: reservations link distinct rows"
        );
        assert!(linked_ids.contains(&generic_entry_id));
        for (key, entry_id) in &outcomes_by_key {
            let linked: Option<Uuid> = sqlx::query_scalar(
                "SELECT spend_entry_id FROM budget_reservations WHERE reservation_key = $1",
            )
            .bind(key)
            .fetch_one(pool)
            .await
            .expect("linked reservation row");
            assert_eq!(
                linked,
                Some(*entry_id),
                "{label}: reservation links its own row"
            );
        }
        let released_before: Vec<(String, Option<OffsetDateTime>, Option<Uuid>)> = sqlx::query_as(
            "SELECT reservation_key, released_at, spend_entry_id FROM budget_reservations \
             WHERE reservation_key IN ($1, $2) ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("released times");

        // Repeated delivery of the generic usage and both settlements must stay idempotent and
        // must not re-consume or change the already-consumed reservations.
        let mut tx = pool.begin().await.expect("replay generic tx");
        let generic_replay = record_run_phase_usage_in_tx(
            &mut tx,
            project,
            task,
            run,
            1,
            &[RunPhaseUsage::new("run_usage", usage_a, true, true)],
            now + Duration::seconds(4),
            None,
        )
        .await
        .expect("replay generic run phase usage");
        tx.commit().await.expect("commit generic replay");
        assert_eq!(generic_replay.len(), 1);
        assert!(generic_replay[0].replayed);
        assert_eq!(generic_replay[0].entry.id, generic_entry_id);

        let replay_first = settle(
            first_key.clone(),
            settles_first_usage,
            now + Duration::seconds(5),
        )
        .await;
        assert!(replay_first.replayed, "{label}: replay first settlement");
        assert_eq!(replay_first.spend.entry.id, settle_first.spend.entry.id);
        assert_eq!(replay_first.reservation_status, "consumed");
        let replay_second = settle(
            second_key.clone(),
            settles_second_usage,
            now + Duration::seconds(6),
        )
        .await;
        assert!(replay_second.replayed, "{label}: replay second settlement");
        assert_eq!(replay_second.spend.entry.id, settle_second.spend.entry.id);
        assert_eq!(replay_second.reservation_status, "consumed");

        let released_after: Vec<(String, Option<OffsetDateTime>, Option<Uuid>)> = sqlx::query_as(
            "SELECT reservation_key, released_at, spend_entry_id FROM budget_reservations \
             WHERE reservation_key IN ($1, $2) ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("released times after replay");
        assert_eq!(
            released_after, released_before,
            "{label}: repeated delivery must not consume reservations again"
        );

        let expected_rows = {
            let row_a = (
                i64::try_from(usage_a.cost_micros.expect("cost")).expect("i64"),
                i64::try_from(usage_a.input_tokens.expect("in")).expect("i64"),
                i64::try_from(usage_a.output_tokens.expect("out")).expect("i64"),
            );
            let row_b = (
                i64::try_from(usage_b.cost_micros.expect("cost")).expect("i64"),
                i64::try_from(usage_b.input_tokens.expect("in")).expect("i64"),
                i64::try_from(usage_b.output_tokens.expect("out")).expect("i64"),
            );
            let mut rows = vec![row_a, row_b];
            rows.sort_unstable();
            rows
        };
        let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
            "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
             WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
        )
        .bind(run)
        .fetch_all(pool)
        .await
        .expect("ledger rows");
        assert_eq!(rows, expected_rows, "{label}: exactly two ledger rows");
        let totals: (i64, i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                    COALESCE(SUM(tokens_in), 0)::bigint, \
                    COALESCE(SUM(tokens_out), 0)::bigint \
             FROM spend_ledger WHERE run_id = $1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("aggregate spend");
        let expected_totals = (
            expected_rows.iter().map(|row| row.0).sum(),
            expected_rows.iter().map(|row| row.1).sum(),
            expected_rows.iter().map(|row| row.2).sum(),
        );
        assert_eq!(totals, expected_totals, "{label}: aggregate spend");
        let ledger_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
                .bind(run)
                .fetch_one(pool)
                .await
                .expect("ledger count");
        assert_eq!(ledger_count, 2);
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("spend events");
        assert_eq!(events, 2, "{label}: two spend events");
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
        )
        .bind(run.to_string())
        .fetch_one(pool)
        .await
        .expect("spend audits");
        assert_eq!(audits, 2, "{label}: two spend audits");
    }
}

#[tokio::test]
async fn generic_first_newer_differing_usage_settles_two_linked_rows_both_orders_once() {
    let Some(db) = migrated_test_db_or_skip(
        "generic_first_newer_differing_usage_settles_two_linked_rows_both_orders_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage_a = ReportedUsage::known(40, 20, 60);
    let usage_b = ReportedUsage::known(50, 30, 70);
    for (label, settle_a_first) in [("a-first", true), ("b-first", false)] {
        let (_owner, project, task) =
            seed_project_task(pool, &format!("s02-generic-first-newer-{label}")).await;
        let run = seed_run(pool, task, 1).await;
        // Each call reserves 60; 130 micros cover both calls plus 10 micros spare. Once the
        // newer call spends 70 and the older call still holds/carries 60, no positive cost fits.
        set_limits(pool, project, Some(130), now).await;
        let key_a = format!("agent:generic-first-newer-{label}-a");
        let key_b = format!("agent:generic-first-newer-{label}-b");
        for key in [&key_a, &key_b] {
            let mut tx = pool.begin().await.expect("reserve tx");
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(project, task, Some(run), key, priced_agent_estimate(), now),
            )
            .await
            .expect("reserve same-phase model call");
            assert_eq!(outcome.decision(), CoreDecision::Allow);
            tx.commit().await.expect("commit reservation");
        }
        let competing_task =
            seed_task(pool, project, &format!("Competing generic-first {label}")).await;
        let assert_competing_denied = |reservation_key: String, at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("competing tx");
                let outcome = reserve_model_call_in_tx(
                    &mut tx,
                    &reservation_request(
                        project,
                        competing_task,
                        None,
                        &reservation_key,
                        priced_agent_estimate(),
                        at,
                    ),
                )
                .await
                .expect("competing admission");
                tx.commit().await.expect("commit competing");
                assert_eq!(
                    outcome.decision(),
                    CoreDecision::Wait,
                    "{label}: competing positive-cost admission must fail"
                );
                assert!(outcome.reservation_id.is_none());
            }
        };
        let initial_status = BudgetStatusService::new(pool.clone())
            .status(project, None, now)
            .await
            .expect("status before delivery");
        assert_eq!(
            initial_status.reserved_micros, 120,
            "{label}: both calls reserved"
        );
        assert_eq!(
            initial_status.project_remaining_micros,
            Some(10),
            "{label}: remaining capacity before delivery"
        );

        // The newer reservation's differing usage arrives first through the generic run-phase
        // path. FIFO provisionally consumes the oldest reservation while the newer stays active;
        // reconciliation below must still attribute both calls to their own matching ledger rows.
        let mut tx = pool.begin().await.expect("generic tx");
        let generic = record_run_phase_usage_in_tx(
            &mut tx,
            project,
            task,
            run,
            1,
            &[RunPhaseUsage::new("run_usage", usage_b, true, true)],
            now + Duration::seconds(1),
            None,
        )
        .await
        .expect("record newer differing generic usage first");
        tx.commit().await.expect("commit generic");
        assert_eq!(generic.len(), 1);
        assert!(
            !generic[0].replayed,
            "{label}: initial generic spend is new"
        );
        assert_eq!(
            (
                generic[0].entry.cost_micros,
                generic[0].entry.tokens_in,
                generic[0].entry.tokens_out,
            ),
            (70, 50, 30),
            "{label}: generic row carries the newer reservation's usage"
        );
        let generic_entry_id = generic[0].entry.id;
        let after_generic: Vec<(String, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("reservation states after generic delivery");
        assert_eq!(after_generic.len(), 2);
        assert_eq!(
            (
                after_generic[0].1.as_str(),
                after_generic[0].2.as_deref(),
                after_generic[0].3,
            ),
            ("consumed", Some("completed"), Some(generic_entry_id)),
            "{label}: generic delivery consumes and links the oldest reservation"
        );
        assert_eq!(
            (
                after_generic[1].1.as_str(),
                after_generic[1].2.as_deref(),
                after_generic[1].3
            ),
            ("active", None, None),
            "{label}: generic delivery leaves the newer reservation active"
        );
        let after_generic_status = BudgetStatusService::new(pool.clone())
            .status(project, None, now + Duration::seconds(1))
            .await
            .expect("status after generic");
        assert_eq!(
            after_generic_status.project_spent_micros, 70,
            "{label}: generic spend visible"
        );
        assert_eq!(
            after_generic_status.reserved_micros, 60,
            "{label}: newer reservation still holds capacity"
        );
        assert_eq!(
            after_generic_status.project_remaining_micros,
            Some(0),
            "{label}: capacity after generic delivery"
        );
        assert_eq!(
            after_generic_status.daily_remaining_micros,
            Some(0),
            "{label}: daily capacity after generic delivery"
        );
        assert_competing_denied(
            format!("agent:generic-first-newer-{label}-compete-after-generic"),
            now + Duration::seconds(1),
        )
        .await;

        let settle = |key: String, usage: ReportedUsage, at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("settle tx");
                let outcome = settle_model_call_report_in_tx(
                    &mut tx,
                    &ModelCallSettlementReport {
                        reservation_key: key,
                        usage,
                        cost_complete: true,
                        tokens_complete: true,
                        source: None,
                        occurred_at: at,
                        actor: None,
                    },
                )
                .await
                .expect("settle model call");
                tx.commit().await.expect("commit settlement");
                outcome
            }
        };
        let (first_key, first_usage, second_key, second_usage) = if settle_a_first {
            (key_a.clone(), usage_a, key_b.clone(), usage_b)
        } else {
            (key_b.clone(), usage_b, key_a.clone(), usage_a)
        };
        let settle_first = settle(first_key.clone(), first_usage, now + Duration::seconds(2)).await;

        // Between keyed settlements the remaining capacity must reflect usage recorded so far
        // plus every reservation whose actual usage is still outstanding:
        //   * A-first: A's 60 usage was appended (130 spent) and B still holds its 60 estimate.
        //   * B-first: B's 70 usage claimed the generic row and A's 60 estimate was restored to
        //     hold capacity until A's own settlement arrives.
        let between_status = BudgetStatusService::new(pool.clone())
            .status(project, None, now + Duration::seconds(2))
            .await
            .expect("status between settlements");
        let between_states: Vec<BetweenReservationState> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("reservation states between keyed settlements");
        assert_eq!(between_states.len(), 2);
        assert_eq!(between_states[0].0, key_a);
        assert_eq!(between_states[1].0, key_b);
        if settle_a_first {
            assert_eq!(
                (
                    between_states[0].1.as_str(),
                    between_states[0].2.as_deref(),
                    between_states[0].4,
                ),
                (
                    "consumed",
                    Some("completed"),
                    Some(settle_first.spend.entry.id)
                ),
                "{label}: older call settled its own row while newer reservation stays active"
            );
            assert_eq!(
                (
                    between_states[1].1.as_str(),
                    between_states[1].2.as_deref(),
                    between_states[1].3,
                    between_states[1].4,
                ),
                ("active", None, None, None),
                "{label}: newer reservation is still active between settlements"
            );
            assert_eq!(
                between_status.project_spent_micros, 130,
                "{label}: older call usage recorded between settlements"
            );
        } else {
            assert_eq!(
                (
                    between_states[0].1.as_str(),
                    between_states[0].2.as_deref(),
                    between_states[0].3,
                    between_states[0].4,
                ),
                ("active", None, None, None),
                "{label}: older reservation holds capacity until its own settlement"
            );
            assert_eq!(
                (
                    between_states[1].1.as_str(),
                    between_states[1].2.as_deref(),
                    between_states[1].4,
                ),
                ("consumed", Some("completed"), Some(generic_entry_id)),
                "{label}: newer call claimed the generic row between settlements"
            );
            assert_eq!(
                between_status.project_spent_micros, 70,
                "{label}: only newer call usage recorded between settlements"
            );
        }
        assert_eq!(
            between_status.reserved_micros, 60,
            "{label}: outstanding 60 estimate still reserves capacity between settlements"
        );
        assert_eq!(
            between_status.project_remaining_micros,
            Some(0),
            "{label}: no project capacity left between settlements"
        );
        assert_eq!(
            between_status.daily_remaining_micros,
            Some(0),
            "{label}: no daily capacity left between settlements"
        );
        assert_competing_denied(
            format!("agent:generic-first-newer-{label}-compete-between"),
            now + Duration::seconds(3),
        )
        .await;

        let settle_second =
            settle(second_key.clone(), second_usage, now + Duration::seconds(3)).await;
        let settle_a = if settle_a_first {
            &settle_first
        } else {
            &settle_second
        };
        let settle_b = if settle_a_first {
            &settle_second
        } else {
            &settle_first
        };
        assert_ne!(
            settle_a.spend.entry.id, generic_entry_id,
            "{label}: older reservation records its own differing usage row"
        );
        assert!(
            !settle_a.replayed,
            "{label}: older reservation's row is newly appended once"
        );
        assert_eq!(
            (
                settle_a.spend.entry.cost_micros,
                settle_a.spend.entry.tokens_in,
                settle_a.spend.entry.tokens_out,
            ),
            (60, 40, 20),
            "{label}: older reservation row carries its own usage"
        );
        assert_eq!(
            settle_b.spend.entry.id, generic_entry_id,
            "{label}: newer reservation claims the matching generic row"
        );
        assert!(
            settle_b.replayed,
            "{label}: newer reservation replays the generic row"
        );
        assert_eq!(settle_a.reservation_status, "consumed");
        assert_eq!(settle_b.reservation_status, "consumed");

        let assert_settled_state = |phase: &'static str| {
            let pool = pool.clone();
            let key_a = key_a.clone();
            let key_b = key_b.clone();
            let usage_a_id = settle_a.spend.entry.id;
            let usage_b_id = settle_b.spend.entry.id;
            async move {
                let states: Vec<(String, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
                    "SELECT reservation_key, status, released_reason, spend_entry_id \
                     FROM budget_reservations WHERE reservation_key IN ($1, $2) \
                     ORDER BY reservation_key",
                )
                .bind(&key_a)
                .bind(&key_b)
                .fetch_all(&pool)
                .await
                .expect("settled reservation states");
                assert_eq!(states.len(), 2, "{phase}: two reservations");
                assert_eq!(
                    (states[0].1.as_str(), states[0].2.as_deref(), states[0].3,),
                    ("consumed", Some("completed"), Some(usage_a_id)),
                    "{phase}: older reservation links its own usage row exactly once"
                );
                assert_eq!(
                    (states[1].1.as_str(), states[1].2.as_deref(), states[1].3,),
                    ("consumed", Some("completed"), Some(usage_b_id)),
                    "{phase}: newer reservation links the generic row exactly once"
                );

                let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
                    "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
                     WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
                )
                .bind(run)
                .fetch_all(&pool)
                .await
                .expect("ledger rows");
                assert_eq!(
                    rows,
                    vec![(60, 40, 20), (70, 50, 30)],
                    "{phase}: exactly two ledger rows"
                );
                let totals: (i64, i64, i64) = sqlx::query_as(
                    "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                            COALESCE(SUM(tokens_in), 0)::bigint, \
                            COALESCE(SUM(tokens_out), 0)::bigint \
                     FROM spend_ledger WHERE run_id = $1",
                )
                .bind(run)
                .fetch_one(&pool)
                .await
                .expect("aggregate spend");
                assert_eq!(totals, (130, 90, 50), "{phase}: exact aggregate spend");

                let events: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM events \
                     WHERE run_id = $1 AND type = 'budget.spend_recorded'",
                )
                .bind(run)
                .fetch_one(&pool)
                .await
                .expect("spend events");
                assert_eq!(events, 2, "{phase}: one spend event per call");
                let audit_rows: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT metadata ->> 'spend_entry_id', count(*)::bigint \
                     FROM audit_events \
                     WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1 \
                     GROUP BY metadata ->> 'spend_entry_id' \
                     ORDER BY metadata ->> 'spend_entry_id'",
                )
                .bind(run.to_string())
                .fetch_all(&pool)
                .await
                .expect("spend audits");
                let mut expected_audits = vec![
                    (usage_a_id.to_string(), 1_i64),
                    (usage_b_id.to_string(), 1_i64),
                ];
                expected_audits.sort();
                let mut actual_audits = audit_rows;
                actual_audits.sort();
                assert_eq!(
                    actual_audits, expected_audits,
                    "{phase}: one spend audit linked per call"
                );

                let status = BudgetStatusService::new(pool.clone())
                    .status(project, None, now + Duration::seconds(4))
                    .await
                    .expect("settled status");
                assert_eq!(
                    status.project_spent_micros, 130,
                    "{phase}: recorded spend matches aggregate"
                );
                assert_eq!(
                    status.reserved_micros, 0,
                    "{phase}: consumed reservations release all capacity"
                );
                assert_eq!(
                    status.project_remaining_micros,
                    Some(0),
                    "{phase}: exact remaining capacity"
                );
                assert_eq!(status.daily_remaining_micros, Some(0));
                let active_total: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(cost_micros), 0)::bigint \
                     FROM budget_reservations WHERE run_id = $1 AND status = 'active'",
                )
                .bind(run)
                .fetch_one(&pool)
                .await
                .expect("active reservation total");
                assert_eq!(active_total, 0, "{phase}: no active reservation remains");
            }
        };
        assert_settled_state("settled").await;

        let reservations_before: Vec<ReservationReplayState> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, updated_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("reservations before duplicates");

        // Duplicate deliveries of the generic usage and both keyed settlements stay idempotent
        // and never duplicate ledger rows, events, audits or consume reservations again.
        for round in 0..2 {
            let offset = 5 + round * 3;
            let mut tx = pool.begin().await.expect("generic replay tx");
            let replay_generic = record_run_phase_usage_in_tx(
                &mut tx,
                project,
                task,
                run,
                1,
                &[RunPhaseUsage::new("run_usage", usage_b, true, true)],
                now + Duration::seconds(offset),
                None,
            )
            .await
            .expect("replay generic usage");
            tx.commit().await.expect("commit generic replay");
            assert_eq!(replay_generic.len(), 1);
            assert!(
                replay_generic[0].replayed,
                "{label}: repeated generic delivery"
            );
            assert_eq!(replay_generic[0].entry.id, generic_entry_id);

            let replay_first = settle(
                first_key.clone(),
                first_usage,
                now + Duration::seconds(offset + 1),
            )
            .await;
            assert!(replay_first.replayed, "{label}: duplicate first settlement");
            assert_eq!(
                replay_first.spend.entry.id,
                if settle_a_first {
                    settle_a.spend.entry.id
                } else {
                    settle_b.spend.entry.id
                }
            );
            assert_eq!(replay_first.reservation_status, "consumed");
            let replay_second = settle(
                second_key.clone(),
                second_usage,
                now + Duration::seconds(offset + 2),
            )
            .await;
            assert!(
                replay_second.replayed,
                "{label}: duplicate second settlement"
            );
            assert_eq!(
                replay_second.spend.entry.id,
                if settle_a_first {
                    settle_b.spend.entry.id
                } else {
                    settle_a.spend.entry.id
                }
            );
            assert_eq!(replay_second.reservation_status, "consumed");
        }
        let reservations_after: Vec<ReservationReplayState> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, updated_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("reservations after duplicates");
        assert_eq!(
            reservations_after, reservations_before,
            "{label}: duplicate deliveries must not change consumed reservations"
        );
        assert_settled_state("after duplicates").await;
        assert_competing_denied(
            format!("agent:generic-first-newer-{label}-compete-after-duplicates"),
            now + Duration::seconds(12),
        )
        .await;
    }
}

#[tokio::test]
async fn generic_first_unequal_same_phase_estimates_identical_and_differing_usage_settle_once() {
    let Some(db) = migrated_test_db_or_skip(
        "generic_first_unequal_same_phase_estimates_identical_and_differing_usage_settle_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage_a = ReportedUsage::known(40, 20, 60);
    let identical = usage_a;
    let differing = ReportedUsage::known(50, 30, 70);
    let smaller_estimate = priced_agent_estimate();
    let larger_estimate = estimate_model_call(
        ModelCallPhase::Agent,
        TokenEstimate::new(60, 30),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    );
    assert_eq!(smaller_estimate.cost_micros, Some(60));
    assert_eq!(larger_estimate.cost_micros, Some(90));
    // Same phase, unequal deterministic estimates: the older and newer reservations hold 60 and
    // 90 micros in either order (150 total); the 170-micro project/day limit leaves spare capacity
    // that changes visibly as each reservation is consumed or restored to active. A tighter
    // 165-micro task limit verifies task-scoped capacity separately from project/day capacity.
    let limit: u64 = 170;
    let task_limit: u64 = 165;
    let exact_cost_estimate = |cost_micros: u64| {
        estimate_model_call(
            ModelCallPhase::Agent,
            TokenEstimate::new(cost_micros / 2, cost_micros - cost_micros / 2),
            Some(ModelPrice::new(1_000_000, 1_000_000)),
        )
    };
    for (estimate_order, estimate_a, estimate_b) in [
        ("older-smaller", smaller_estimate, larger_estimate),
        ("older-larger", larger_estimate, smaller_estimate),
    ] {
        let estimate_a_cost = estimate_a.cost_micros.expect("estimate a cost");
        let estimate_b_cost = estimate_b.cost_micros.expect("estimate b cost");
        assert_ne!(estimate_a_cost, estimate_b_cost);
        assert_eq!(estimate_a_cost + estimate_b_cost, 150);
        // With generic-first delivery the generic spend could belong to either same-phase
        // reservation, so conservative provisional attribution must hold the larger outstanding
        // estimate until keyed settlement disambiguates the owner.
        let max_estimate_cost = estimate_a_cost.max(estimate_b_cost);
        for (case_label, usage_b, generic_usage, settle_a_first) in [
            ("equal-a-first", identical, usage_a, true),
            ("equal-b-first", identical, usage_a, false),
            ("older-diff-a-first", differing, usage_a, true),
            ("older-diff-b-first", differing, usage_a, false),
            ("newer-diff-a-first", differing, differing, true),
            ("newer-diff-b-first", differing, differing, false),
        ] {
            let label_owned = format!("{estimate_order}-{case_label}");
            let label = label_owned.as_str();
            let (_owner, project, task) =
                seed_project_task(pool, &format!("s02-gf-uneq-{label}")).await;
            let run = seed_run(pool, task, 1).await;
            set_limits_with_task(pool, project, task, Some(limit), Some(task_limit), now).await;
            let key_a = format!("agent:gf-uneq-{label}-a");
            let key_b = format!("agent:gf-uneq-{label}-b");
            for (key, estimate, at) in [
                (&key_a, estimate_a, now),
                (&key_b, estimate_b, now + Duration::milliseconds(1)),
            ] {
                let mut tx = pool.begin().await.expect("reserve tx");
                let outcome = reserve_model_call_in_tx(
                    &mut tx,
                    &reservation_request(project, task, Some(run), key, estimate, at),
                )
                .await
                .expect("reserve same-phase model call");
                assert_eq!(outcome.decision(), CoreDecision::Allow);
                tx.commit().await.expect("commit reservation");
            }

            let competing_task =
                seed_task(pool, project, &format!("Competing unequal {label}")).await;
            let assert_competing_denied = |reservation_key: String, at: OffsetDateTime| {
                let pool = pool.clone();
                async move {
                    let mut tx = pool.begin().await.expect("competing tx");
                    let outcome = reserve_model_call_in_tx(
                        &mut tx,
                        &reservation_request(
                            project,
                            competing_task,
                            None,
                            &reservation_key,
                            priced_agent_estimate(),
                            at,
                        ),
                    )
                    .await
                    .expect("competing admission");
                    tx.commit().await.expect("commit competing");
                    assert_eq!(
                        outcome.decision(),
                        CoreDecision::Wait,
                        "{label}: competing 60-micro admission must be denied"
                    );
                    assert!(outcome.reservation_id.is_none());
                }
            };
            let assert_capacity = |phase: &'static str, spent: u64, reserved: u64| {
                let pool = pool.clone();
                async move {
                    let status = BudgetStatusService::new(pool)
                        .status(project, Some(task), now + Duration::seconds(5))
                        .await
                        .expect("budget status");
                    assert_eq!(status.project_spent_micros, spent, "{phase}: spent");
                    assert_eq!(status.reserved_micros, reserved, "{phase}: reserved");
                    let remaining = Some(limit.saturating_sub(spent).saturating_sub(reserved));
                    assert_eq!(
                        status.project_remaining_micros, remaining,
                        "{phase}: remaining project capacity"
                    );
                    assert_eq!(
                        status.daily_remaining_micros, remaining,
                        "{phase}: remaining daily capacity"
                    );
                    let task_remaining =
                        Some(task_limit.saturating_sub(spent).saturating_sub(reserved));
                    assert_eq!(
                        status.task_limit_micros,
                        Some(task_limit),
                        "{phase}: task limit"
                    );
                    assert_eq!(status.task_spent_micros, spent, "{phase}: task spent");
                    assert_eq!(
                        status.task_remaining_micros, task_remaining,
                        "{phase}: remaining task capacity"
                    );
                }
            };
            let assert_spend_counts = |phase: &'static str, entries: i64, expected_cost: u64| {
                let pool = pool.clone();
                async move {
                    let rows: (i64, i64) = sqlx::query_as(
                        "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint \
                     FROM spend_ledger WHERE run_id = $1",
                    )
                    .bind(run)
                    .fetch_one(&pool)
                    .await
                    .expect("ledger summary");
                    assert_eq!(
                        rows,
                        (
                            entries,
                            i64::try_from(expected_cost).expect("expected cost i64")
                        ),
                        "{phase}: exact ledger spend"
                    );
                    let events: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM events \
                     WHERE run_id = $1 AND type = 'budget.spend_recorded'",
                    )
                    .bind(run)
                    .fetch_one(&pool)
                    .await
                    .expect("spend events");
                    assert_eq!(events, entries, "{phase}: one event per ledger row");
                    let audits: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM audit_events \
                     WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
                    )
                    .bind(run.to_string())
                    .fetch_one(&pool)
                    .await
                    .expect("spend audits");
                    assert_eq!(audits, entries, "{phase}: one audit per ledger row");
                }
            };
            let settlement_states = || {
                let pool = pool.clone();
                let key_a = key_a.clone();
                let key_b = key_b.clone();
                async move {
                    sqlx::query_as::<_, ReservationReplayState>(
                        "SELECT reservation_key, status, released_reason, released_at, updated_at, \
                            spend_entry_id \
                     FROM budget_reservations WHERE reservation_key IN ($1, $2) \
                     ORDER BY reservation_key",
                    )
                    .bind(&key_a)
                    .bind(&key_b)
                    .fetch_all(&pool)
                    .await
                    .expect("reservation states")
                }
            };
            let record_generic = |at: OffsetDateTime| {
                let pool = pool.clone();
                async move {
                    let mut tx = pool.begin().await.expect("generic tx");
                    let outcomes = record_run_phase_usage_in_tx(
                        &mut tx,
                        project,
                        task,
                        run,
                        1,
                        &[RunPhaseUsage::new("run_usage", generic_usage, true, true)],
                        at,
                        None,
                    )
                    .await
                    .expect("record generic run phase usage first");
                    tx.commit().await.expect("commit generic");
                    outcomes
                }
            };
            let settle = |key: String, usage: ReportedUsage, at: OffsetDateTime| {
                let pool = pool.clone();
                async move {
                    let mut tx = pool.begin().await.expect("settle tx");
                    let outcome = settle_model_call_report_in_tx(
                        &mut tx,
                        &ModelCallSettlementReport {
                            reservation_key: key,
                            usage,
                            cost_complete: true,
                            tokens_complete: true,
                            source: None,
                            occurred_at: at,
                            actor: None,
                        },
                    )
                    .await
                    .expect("settle model call");
                    tx.commit().await.expect("commit settlement");
                    outcome
                }
            };

            assert_capacity("initial", 0, 150).await;
            assert_competing_denied(
                format!("agent:generic-first-unequal-{label}-compete-initial"),
                now + Duration::milliseconds(2),
            )
            .await;

            // Generic-first delivery consumes and provisionally links only the oldest reservation A,
            // leaving B active with its estimate still holding capacity.
            let generic = record_generic(now + Duration::seconds(1)).await;
            assert_eq!(generic.len(), 1);
            assert!(
                !generic[0].replayed,
                "{label}: initial generic delivery is new"
            );
            let generic_entry_id = generic[0].entry.id;
            let generic_cost = generic_usage.cost_micros.expect("generic cost");
            let after_generic_state = settlement_states().await;
            assert_eq!(after_generic_state.len(), 2);
            assert_eq!(
                (
                    after_generic_state[0].1.as_str(),
                    after_generic_state[0].2.as_deref(),
                    after_generic_state[0].5,
                ),
                ("consumed", Some("completed"), Some(generic_entry_id)),
                "{label}: generic delivery consumes and links the oldest reservation once"
            );
            assert_eq!(
                (
                    after_generic_state[1].1.as_str(),
                    after_generic_state[1].2.as_deref(),
                    after_generic_state[1].5,
                ),
                ("active", None, None),
                "{label}: generic delivery leaves the newer unequal reservation active"
            );
            assert_capacity("after generic", generic_cost, max_estimate_cost).await;
            assert_spend_counts("after generic", 1, generic_cost).await;
            // Conservative attribution during the generic-to-keyed settlement window denies an
            // admission that the old "consume the oldest estimate" attribution would have let
            // through when the older reservation holds the larger estimate (gap = 30 micros).
            let conservative_project_remaining = limit
                .saturating_sub(generic_cost)
                .saturating_sub(max_estimate_cost);
            let nonconservative_project_remaining = limit
                .saturating_sub(generic_cost)
                .saturating_sub(estimate_b_cost);
            let window_probe_cost = conservative_project_remaining + 1;
            if estimate_order == "older-larger" {
                assert!(
                    window_probe_cost <= nonconservative_project_remaining,
                    "{label}: regression probe must fit the old non-conservative window"
                );
            }
            let window_probe_estimate = exact_cost_estimate(window_probe_cost);
            assert_eq!(
                window_probe_estimate.cost_micros,
                Some(window_probe_cost),
                "{label}: exact window probe estimate"
            );
            let mut tx = pool.begin().await.expect("window project probe tx");
            let window_probe = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(
                    project,
                    competing_task,
                    None,
                    &format!("agent:generic-first-unequal-{label}-window-project"),
                    window_probe_estimate,
                    now + Duration::seconds(2),
                ),
            )
            .await
            .expect("window project admission");
            tx.commit().await.expect("commit window project probe");
            assert_eq!(
                window_probe.decision(),
                CoreDecision::Wait,
                "{label}: conservative provisional hold denies project/day admission in window"
            );
            assert!(window_probe.reservation_id.is_none());
            let window_probe_view = window_probe.to_view().expect("window project outcome view");
            assert!(
                window_probe_view
                    .reasons
                    .iter()
                    .any(|reason| reason.code == WireReason::ProjectBudgetExceeded),
                "{label}: window denial cites the project budget"
            );
            assert!(
                window_probe_view
                    .reasons
                    .iter()
                    .any(|reason| reason.code == WireReason::DailyBudgetExceeded),
                "{label}: window denial cites the daily budget"
            );

            // A same-task probe that fits the conservative project/day remainder but not the
            // conservative task remainder is blocked specifically by the task limit during the
            // window; under the old non-conservative attribution it would have been admitted.
            let conservative_task_remaining = task_limit
                .saturating_sub(generic_cost)
                .saturating_sub(max_estimate_cost);
            let window_task_probe_cost = conservative_task_remaining + 1;
            assert!(
                window_task_probe_cost <= conservative_project_remaining,
                "{label}: window task probe must fit remaining project/day capacity"
            );
            let nonconservative_task_remaining = task_limit
                .saturating_sub(generic_cost)
                .saturating_sub(estimate_b_cost);
            if estimate_order == "older-larger" {
                assert!(
                    window_task_probe_cost <= nonconservative_task_remaining,
                    "{label}: task probe must fit the old non-conservative task window"
                );
            }
            let window_task_estimate = exact_cost_estimate(window_task_probe_cost);
            let mut tx = pool.begin().await.expect("window task probe tx");
            let window_task_probe = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(
                    project,
                    task,
                    None,
                    &format!("agent:generic-first-unequal-{label}-window-task"),
                    window_task_estimate,
                    now + Duration::seconds(2),
                ),
            )
            .await
            .expect("window task admission");
            tx.commit().await.expect("commit window task probe");
            assert_eq!(
                window_task_probe.decision(),
                CoreDecision::Block,
                "{label}: conservative provisional hold blocks task-limit admission in window"
            );
            assert!(window_task_probe.reservation_id.is_none());
            let window_task_view = window_task_probe
                .to_view()
                .expect("window task outcome view");
            assert!(
                window_task_view
                    .reasons
                    .iter()
                    .any(|reason| reason.code == WireReason::TaskBudgetExceeded),
                "{label}: window task-limit denial cites the task budget"
            );
            assert_capacity("after window probes", generic_cost, max_estimate_cost).await;
            assert_spend_counts("after window probes", 1, generic_cost).await;
            let after_generic_snapshot = settlement_states().await;
            for step in 0..2 {
                let replay = record_generic(now + Duration::seconds(2 + step)).await;
                assert_eq!(replay.len(), 1);
                assert!(replay[0].replayed, "{label}: repeated generic delivery");
                assert_eq!(replay[0].entry.id, generic_entry_id);
            }
            assert_eq!(
                settlement_states().await,
                after_generic_snapshot,
                "{label}: repeated generic delivery must not consume another reservation"
            );
            assert_capacity("after generic replay", generic_cost, max_estimate_cost).await;
            assert_spend_counts("after generic replay", 1, generic_cost).await;
            assert_competing_denied(
                format!("agent:generic-first-unequal-{label}-compete-after-generic"),
                now + Duration::seconds(3),
            )
            .await;

            let (first_key, first_usage, second_key, second_usage) = if settle_a_first {
                (key_a.clone(), usage_a, key_b.clone(), usage_b)
            } else {
                (key_b.clone(), usage_b, key_a.clone(), usage_a)
            };
            let settle_first =
                settle(first_key.clone(), first_usage, now + Duration::seconds(4)).await;
            let generic_matches_first = generic_usage == first_usage;
            if generic_matches_first {
                assert!(
                    settle_first.replayed,
                    "{label}: first settlement claims the matching generic row"
                );
                assert_eq!(settle_first.spend.entry.id, generic_entry_id);
            } else {
                assert!(
                    !settle_first.replayed,
                    "{label}: first settlement appends its own row"
                );
                assert_ne!(settle_first.spend.entry.id, generic_entry_id);
            }
            assert_eq!(settle_first.reservation_status, "consumed");
            let after_first_entries = if generic_matches_first { 1 } else { 2 };
            let first_cost = first_usage.cost_micros.expect("first cost");
            let after_first_spent =
                generic_cost + if generic_matches_first { 0 } else { first_cost };
            // A always stays oldest: when A settles first, B remains active holding its own estimate.
            // When B settles first it claims the generic row only if its usage matches, which
            // restores A's estimate to active; otherwise A stays provisionally consumed against the
            // generic row while B appends its own row.
            let after_first_reserved = if settle_a_first {
                estimate_b_cost
            } else if generic_usage == usage_b {
                estimate_a_cost
            } else {
                0
            };
            assert_capacity(
                "after first settlement",
                after_first_spent,
                after_first_reserved,
            )
            .await;
            assert_spend_counts(
                "after first settlement",
                after_first_entries,
                after_first_spent,
            )
            .await;
            assert_competing_denied(
                format!("agent:generic-first-unequal-{label}-compete-between"),
                now + Duration::seconds(5),
            )
            .await;
            let after_first_snapshot = settlement_states().await;
            let generic_after_first = record_generic(now + Duration::seconds(6)).await;
            assert_eq!(generic_after_first.len(), 1);
            assert!(
                generic_after_first[0].replayed,
                "{label}: repeated generic after first settlement"
            );
            let replay_first =
                settle(first_key.clone(), first_usage, now + Duration::seconds(7)).await;
            assert!(
                replay_first.replayed,
                "{label}: repeated first keyed settlement"
            );
            assert_eq!(
                replay_first.spend.entry.id, settle_first.spend.entry.id,
                "{label}: repeated first settlement returns its row"
            );
            assert_eq!(replay_first.reservation_status, "consumed");
            assert_eq!(
                settlement_states().await,
                after_first_snapshot,
                "{label}: replays after first settlement must not re-consume reservations"
            );
            assert_capacity(
                "after first replay",
                after_first_spent,
                after_first_reserved,
            )
            .await;
            assert_spend_counts("after first replay", after_first_entries, after_first_spent).await;

            let settle_second =
                settle(second_key.clone(), second_usage, now + Duration::seconds(8)).await;
            let (settle_a, settle_b) = if settle_a_first {
                (&settle_first, &settle_second)
            } else {
                (&settle_second, &settle_first)
            };
            // The first keyed settlement matching the generic usage claims that single generic row;
            // when both usages are identical the first settlement wins and the second appends its
            // own row. If the first does not match, the second claims the generic row.
            let generic_owner_key = if generic_matches_first {
                first_key.as_str()
            } else {
                second_key.as_str()
            };
            let expected_a_row = if generic_owner_key == key_a {
                generic_entry_id
            } else {
                settle_a.spend.entry.id
            };
            let expected_b_row = if generic_owner_key == key_b {
                generic_entry_id
            } else {
                settle_b.spend.entry.id
            };
            assert_eq!(
                settle_a.spend.entry.id, expected_a_row,
                "{label}: reservation A links its matching usage row"
            );
            assert_eq!(
                settle_b.spend.entry.id, expected_b_row,
                "{label}: reservation B links its matching usage row"
            );
            assert_ne!(expected_a_row, expected_b_row);
            assert_eq!(settle_a.reservation_status, "consumed");
            assert_eq!(settle_b.reservation_status, "consumed");

            let final_states = settlement_states().await;
            assert_eq!(final_states.len(), 2, "{label}: exactly two reservations");
            assert_eq!(
                (
                    final_states[0].0.as_str(),
                    final_states[0].1.as_str(),
                    final_states[0].2.as_deref(),
                    final_states[0].5,
                ),
                (
                    key_a.as_str(),
                    "consumed",
                    Some("completed"),
                    Some(expected_a_row)
                ),
                "{label}: reservation A consumed and linked exactly once"
            );
            assert_eq!(
                (
                    final_states[1].0.as_str(),
                    final_states[1].1.as_str(),
                    final_states[1].2.as_deref(),
                    final_states[1].5,
                ),
                (
                    key_b.as_str(),
                    "consumed",
                    Some("completed"),
                    Some(expected_b_row)
                ),
                "{label}: reservation B consumed and linked exactly once"
            );
            let expected_cost_b = usage_b.cost_micros.expect("cost b");
            let expected_cost_a = usage_a.cost_micros.expect("cost a");
            let final_spent = expected_cost_a + expected_cost_b;
            assert_capacity("settled", final_spent, 0).await;
            assert_spend_counts("settled", 2, final_spent).await;
            let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
                "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
             WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
            )
            .bind(run)
            .fetch_all(pool)
            .await
            .expect("settled ledger rows");
            let mut expected_rows = vec![
                (
                    i64::try_from(expected_cost_a).expect("cost a i64"),
                    40_i64,
                    20_i64,
                ),
                (
                    i64::try_from(expected_cost_b).expect("cost b i64"),
                    i64::try_from(usage_b.input_tokens.expect("in b")).expect("i64"),
                    i64::try_from(usage_b.output_tokens.expect("out b")).expect("i64"),
                ),
            ];
            expected_rows.sort_unstable();
            assert_eq!(rows, expected_rows, "{label}: exactly two ledger rows");
            let audit_links: Vec<(String, i64)> = sqlx::query_as(
                "SELECT metadata ->> 'spend_entry_id', count(*)::bigint \
             FROM audit_events \
             WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1 \
             GROUP BY metadata ->> 'spend_entry_id'",
            )
            .bind(run.to_string())
            .fetch_all(pool)
            .await
            .expect("audit links");
            let mut expected_audits = vec![
                (expected_a_row.to_string(), 1_i64),
                (expected_b_row.to_string(), 1_i64),
            ];
            expected_audits.sort();
            let mut actual_audits = audit_links;
            actual_audits.sort();
            assert_eq!(
                actual_audits, expected_audits,
                "{label}: one audit linked to each ledger row"
            );
            assert_competing_denied(
                format!("agent:generic-first-unequal-{label}-compete-after-settled"),
                now + Duration::seconds(9),
            )
            .await;

            // Repeated delivery of the generic usage and both settlements in both orders stays
            // idempotent and never alters consumed reservations, ledger rows, events or audits.
            let final_snapshot = settlement_states().await;
            for round in 0..2 {
                let offset = 10 + round * 4;
                let replay_generic = record_generic(now + Duration::seconds(offset)).await;
                assert_eq!(replay_generic.len(), 1);
                assert!(replay_generic[0].replayed);
                let replay_a =
                    settle(key_a.clone(), usage_a, now + Duration::seconds(offset + 1)).await;
                assert!(replay_a.replayed, "{label}: duplicate A settlement");
                assert_eq!(replay_a.spend.entry.id, expected_a_row);
                assert_eq!(replay_a.reservation_status, "consumed");
                let replay_b =
                    settle(key_b.clone(), usage_b, now + Duration::seconds(offset + 2)).await;
                assert!(replay_b.replayed, "{label}: duplicate B settlement");
                assert_eq!(replay_b.spend.entry.id, expected_b_row);
                assert_eq!(replay_b.reservation_status, "consumed");
                let replay_generic_again =
                    record_generic(now + Duration::seconds(offset + 3)).await;
                assert_eq!(replay_generic_again.len(), 1);
                assert!(replay_generic_again[0].replayed);
            }
            assert_eq!(
                settlement_states().await,
                final_snapshot,
                "{label}: duplicate deliveries must not re-consume either reservation"
            );
            assert_capacity("after duplicates", final_spent, 0).await;
            assert_spend_counts("after duplicates", 2, final_spent).await;
            assert_competing_denied(
                format!("agent:generic-first-unequal-{label}-compete-after-duplicates"),
                now + Duration::seconds(18),
            )
            .await;

            // A same-task admission whose estimate fits the remaining project/day capacity but not
            // the remaining task capacity is denied specifically by the task limit, proving task
            // capacity is enforced independently after keyed settlement and duplicate deliveries.
            let task_remaining_after = task_limit.saturating_sub(final_spent);
            let task_only_cost = task_remaining_after + 2;
            assert!(
                task_only_cost <= limit.saturating_sub(final_spent),
                "{label}: task-only probe must fit project/day capacity"
            );
            let task_only_estimate = estimate_model_call(
                ModelCallPhase::Agent,
                TokenEstimate::new(task_only_cost / 2, task_only_cost - task_only_cost / 2),
                Some(ModelPrice::new(1_000_000, 1_000_000)),
            );
            assert_eq!(task_only_estimate.cost_micros, Some(task_only_cost));
            let mut tx = pool.begin().await.expect("task competing tx");
            let task_outcome = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(
                    project,
                    task,
                    None,
                    &format!("agent:gf-uneq-{label}-compete-task-cap"),
                    task_only_estimate,
                    now + Duration::seconds(19),
                ),
            )
            .await
            .expect("task competing admission");
            tx.commit().await.expect("commit task competing");
            assert_eq!(
                task_outcome.decision(),
                CoreDecision::Block,
                "{label}: task-limit competing admission must be denied"
            );
            assert!(
                task_outcome.reservation_id.is_none(),
                "{label}: denied task admission creates no reservation"
            );
            let task_view = task_outcome.to_view().expect("task outcome view");
            assert!(
                task_view
                    .reasons
                    .iter()
                    .any(|reason| reason.code == WireReason::TaskBudgetExceeded),
                "{label}: task-limit denial cites the task budget"
            );
            assert_capacity("after task-limit denial", final_spent, 0).await;
        }
    }
}

#[tokio::test]
async fn generic_delivery_prefers_exact_run_over_unbound_reservation_once() {
    let Some(db) = migrated_test_db_or_skip(
        "generic_delivery_prefers_exact_run_over_unbound_reservation_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage = ReportedUsage::known(40, 20, 60);
    let smaller = priced_agent_estimate();
    let larger = estimate_model_call(
        ModelCallPhase::Agent,
        TokenEstimate::new(60, 30),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    );
    assert_eq!(smaller.cost_micros, Some(60));
    assert_eq!(larger.cost_micros, Some(90));
    let limit: u64 = 200;
    let task_limit: u64 = 180;
    for (label, exact_phase, exact_estimate, unbound_estimate) in [
        ("whole-run-exact-smaller", "run", smaller, larger),
        ("whole-run-exact-larger", "run", larger, smaller),
        ("agent-exact-smaller", "agent", smaller, larger),
        ("agent-exact-larger", "agent", larger, smaller),
    ] {
        let (_owner, project, task) =
            seed_project_task(pool, &format!("s02-exact-vs-unbound-{label}")).await;
        let run = seed_run(pool, task, 1).await;
        set_limits_with_task(pool, project, task, Some(limit), Some(task_limit), now).await;
        let unbound_key = format!("unbound:{label}");
        let exact_key = format!("exact-run:{label}");
        let exact_cost = exact_estimate.cost_micros.expect("exact estimate cost");
        let unbound_cost = unbound_estimate.cost_micros.expect("unbound estimate cost");
        assert_ne!(exact_cost, unbound_cost);

        // Create the unbound task-scoped reservation first so selection is decided by the
        // exact-run binding rather than insertion order.
        let mut tx = pool.begin().await.expect("unbound reserve tx");
        let unbound = reserve_model_call_in_tx(
            &mut tx,
            &reservation_request(project, task, None, &unbound_key, unbound_estimate, now),
        )
        .await
        .expect("reserve unbound model call");
        assert_eq!(unbound.decision(), CoreDecision::Allow);
        tx.commit().await.expect("commit unbound reservation");

        let mut tx = pool.begin().await.expect("exact reserve tx");
        if exact_phase == "run" {
            let mut request = GateRequest::new(project, now + Duration::milliseconds(1))
                .with_task(task)
                .with_call_estimate(&exact_estimate, Some(exact_key.clone()));
            request.reservation_phase = "run";
            request.reservation_run_id = Some(run);
            let outcome = gate_and_reserve_in_tx(&mut tx, &request)
                .await
                .expect("reserve exact whole-run reservation");
            assert_eq!(outcome.decision(), CoreDecision::Allow);
        } else {
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(
                    project,
                    task,
                    Some(run),
                    &exact_key,
                    exact_estimate,
                    now + Duration::milliseconds(1),
                ),
            )
            .await
            .expect("reserve exact agent reservation");
            assert_eq!(outcome.decision(), CoreDecision::Allow);
        }
        tx.commit().await.expect("commit exact reservation");

        let expected_reserved_after_generic = exact_cost.max(unbound_cost);

        // Generic run-phase delivery must consume the exact-run reservation (even when it is a
        // whole-run `run` phase row) and leave the unbound reservation active with its capacity
        // still held. Conservative provisional attribution keeps max(exact, unbound) reserved.
        let mut tx = pool.begin().await.expect("generic tx");
        let outcomes = record_run_phase_usage_in_tx(
            &mut tx,
            project,
            task,
            run,
            1,
            &[RunPhaseUsage::new("run_usage", usage, true, true)],
            now + Duration::seconds(1),
            None,
        )
        .await
        .expect("record generic run phase usage");
        tx.commit().await.expect("commit generic");
        assert_eq!(outcomes.len(), 1);
        assert!(!outcomes[0].replayed, "{label}: initial generic row is new");
        let generic_id = outcomes[0].entry.id;

        let exact_state: (String, Option<String>, Option<Uuid>, bool) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id, spend_link_provisional \
             FROM budget_reservations WHERE reservation_key = $1",
        )
        .bind(&exact_key)
        .fetch_one(pool)
        .await
        .expect("exact reservation state");
        assert_eq!(
            exact_state,
            (
                "consumed".to_owned(),
                Some("completed".to_owned()),
                Some(generic_id),
                true
            ),
            "{label}: generic delivery selects and provisionally consumes the exact-run reservation"
        );
        let unbound_state: (String, Option<String>, Option<Uuid>, bool) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id, spend_link_provisional \
             FROM budget_reservations WHERE reservation_key = $1",
        )
        .bind(&unbound_key)
        .fetch_one(pool)
        .await
        .expect("unbound reservation state");
        assert_eq!(
            unbound_state,
            ("active".to_owned(), None, None, false),
            "{label}: generic delivery leaves the unbound reservation untouched"
        );

        let status = BudgetStatusService::new(pool.clone())
            .status(project, Some(task), now + Duration::seconds(2))
            .await
            .expect("budget status after generic");
        assert_eq!(
            status.project_spent_micros, 60,
            "{label}: spent after generic"
        );
        assert_eq!(
            status.reserved_micros, expected_reserved_after_generic,
            "{label}: conservative reserved after generic"
        );
        let expected_remaining = limit - 60 - expected_reserved_after_generic;
        assert_eq!(
            status.project_remaining_micros,
            Some(expected_remaining),
            "{label}: project remaining after generic"
        );
        assert_eq!(
            status.daily_remaining_micros,
            Some(expected_remaining),
            "{label}: daily remaining after generic"
        );
        assert_eq!(
            status.task_remaining_micros,
            Some(task_limit - 60 - expected_reserved_after_generic),
            "{label}: task remaining after generic"
        );
        let counts = |expected_rows: i64, expected_cost: i64| {
            let pool = pool.clone();
            async move {
                let ledger: (i64, i64) = sqlx::query_as(
                    "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint \
                     FROM spend_ledger WHERE run_id = $1",
                )
                .bind(run)
                .fetch_one(&pool)
                .await
                .expect("ledger summary");
                assert_eq!(ledger, (expected_rows, expected_cost));
                let events: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM events \
                     WHERE run_id = $1 AND type = 'budget.spend_recorded'",
                )
                .bind(run)
                .fetch_one(&pool)
                .await
                .expect("events");
                assert_eq!(events, expected_rows);
                let audits: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM audit_events \
                     WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
                )
                .bind(run.to_string())
                .fetch_one(&pool)
                .await
                .expect("audits");
                assert_eq!(audits, expected_rows);
            }
        };
        counts(1, 60).await;

        let settle_exact = |at: OffsetDateTime| {
            let pool = pool.clone();
            let exact_key = exact_key.clone();
            async move {
                let mut tx = pool.begin().await.expect("settle exact tx");
                let outcome = settle_model_call_report_in_tx(
                    &mut tx,
                    &ModelCallSettlementReport {
                        reservation_key: exact_key,
                        usage,
                        cost_complete: true,
                        tokens_complete: true,
                        source: None,
                        occurred_at: at,
                        actor: None,
                    },
                )
                .await
                .expect("settle exact reservation");
                tx.commit().await.expect("commit exact settlement");
                outcome
            }
        };
        let replay_generic = |at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("generic replay tx");
                let outcomes = record_run_phase_usage_in_tx(
                    &mut tx,
                    project,
                    task,
                    run,
                    1,
                    &[RunPhaseUsage::new("run_usage", usage, true, true)],
                    at,
                    None,
                )
                .await
                .expect("replay generic");
                tx.commit().await.expect("commit generic replay");
                outcomes
            }
        };

        let settled = settle_exact(now + Duration::seconds(2)).await;
        assert!(
            settled.replayed,
            "{label}: exact settlement claims generic row"
        );
        assert_eq!(settled.spend.entry.id, generic_id);
        assert_eq!(settled.reservation_status, "consumed");

        // Repeated generic and keyed delivery must stay idempotent.
        let generic_replay = replay_generic(now + Duration::seconds(3)).await;
        assert_eq!(generic_replay.len(), 1);
        assert!(generic_replay[0].replayed);
        assert_eq!(generic_replay[0].entry.id, generic_id);
        let settled_replay = settle_exact(now + Duration::seconds(4)).await;
        assert!(settled_replay.replayed);
        assert_eq!(settled_replay.spend.entry.id, generic_id);
        assert_eq!(settled_replay.reservation_status, "consumed");

        let status = BudgetStatusService::new(pool.clone())
            .status(project, Some(task), now + Duration::seconds(5))
            .await
            .expect("budget status after settle");
        assert_eq!(status.project_spent_micros, 60);
        assert_eq!(
            status.reserved_micros, unbound_cost,
            "{label}: unbound reservation still holds capacity after exact-run settlement"
        );
        assert_eq!(
            status.project_remaining_micros,
            Some(limit - 60 - unbound_cost)
        );
        assert_eq!(
            status.daily_remaining_micros,
            Some(limit - 60 - unbound_cost)
        );
        assert_eq!(
            status.task_remaining_micros,
            Some(task_limit - 60 - unbound_cost)
        );
        counts(1, 60).await;

        let exact_status: String =
            sqlx::query_scalar("SELECT status FROM budget_reservations WHERE reservation_key = $1")
                .bind(&exact_key)
                .fetch_one(pool)
                .await
                .expect("exact status");
        assert_eq!(exact_status, "consumed");
        let unbound_status: (String, Option<String>) = sqlx::query_as(
            "SELECT status, released_reason FROM budget_reservations WHERE reservation_key = $1",
        )
        .bind(&unbound_key)
        .fetch_one(pool)
        .await
        .expect("unbound status");
        assert_eq!(unbound_status, ("active".to_owned(), None));

        // Cancelling the untouched unbound reservation frees its capacity without affecting the
        // already settled exact-run spend.
        let mut tx = pool.begin().await.expect("cancel unbound tx");
        assert!(
            cancel_model_call_in_tx(&mut tx, &unbound_key, now + Duration::seconds(6))
                .await
                .expect("cancel unbound reservation")
        );
        tx.commit().await.expect("commit cancel unbound");
        let status = BudgetStatusService::new(pool.clone())
            .status(project, Some(task), now + Duration::seconds(7))
            .await
            .expect("budget status after cancel");
        assert_eq!(status.project_spent_micros, 60);
        assert_eq!(status.reserved_micros, 0);
        assert_eq!(status.project_remaining_micros, Some(limit - 60));
        assert_eq!(status.task_remaining_micros, Some(task_limit - 60));
        counts(1, 60).await;
    }
}

#[tokio::test]
async fn cancellation_between_generic_delivery_and_keyed_reassignment_settles_once() {
    let Some(db) = migrated_test_db_or_skip(
        "cancellation_between_generic_delivery_and_keyed_reassignment_settles_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage_a = ReportedUsage::known(40, 20, 60);
    let usage_b_different = ReportedUsage::known(50, 30, 70);
    let smaller = priced_agent_estimate();
    let larger = estimate_model_call(
        ModelCallPhase::Agent,
        TokenEstimate::new(60, 30),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    );
    let limit: u64 = 170;
    let task_limit: u64 = 165;
    for (estimate_order, estimate_a, estimate_b) in [
        ("older-smaller", smaller, larger),
        ("older-larger", larger, smaller),
    ] {
        let estimate_a_cost = estimate_a.cost_micros.expect("estimate a cost");
        let estimate_b_cost = estimate_b.cost_micros.expect("estimate b cost");
        let max_estimate_cost = estimate_a_cost.max(estimate_b_cost);
        for (usage_label, usage_b, generic_usage) in [
            ("identical", usage_a, usage_a),
            ("differing", usage_b_different, usage_b_different),
        ] {
            let label = format!("{estimate_order}-{usage_label}");
            let (_owner, project, task) =
                seed_project_task(pool, &format!("s02-cancel-between-{label}")).await;
            let run = seed_run(pool, task, 1).await;
            set_limits_with_task(pool, project, task, Some(limit), Some(task_limit), now).await;
            let key_a = format!("agent:cancel-between-{label}-a");
            let key_b = format!("agent:cancel-between-{label}-b");
            for (key, estimate, at) in [
                (&key_a, estimate_a, now),
                (&key_b, estimate_b, now + Duration::milliseconds(1)),
            ] {
                let mut tx = pool.begin().await.expect("reserve tx");
                let outcome = reserve_model_call_in_tx(
                    &mut tx,
                    &reservation_request(project, task, Some(run), key, estimate, at),
                )
                .await
                .expect("reserve same-phase model call");
                assert_eq!(outcome.decision(), CoreDecision::Allow);
                tx.commit().await.expect("commit reservation");
            }
            let generic_cost = generic_usage.cost_micros.expect("generic cost");
            let usage_a_cost = usage_a.cost_micros.expect("usage a cost");
            let usage_b_cost = usage_b.cost_micros.expect("usage b cost");
            let total_cost = usage_a_cost + usage_b_cost;

            // Generic-first delivery of the newer reservation's usage provisionally consumes and
            // links the older reservation A, leaving B active.
            let mut tx = pool.begin().await.expect("generic tx");
            let generic = record_run_phase_usage_in_tx(
                &mut tx,
                project,
                task,
                run,
                1,
                &[RunPhaseUsage::new("run_usage", generic_usage, true, true)],
                now + Duration::seconds(1),
                None,
            )
            .await
            .expect("record generic first");
            tx.commit().await.expect("commit generic");
            assert_eq!(generic.len(), 1);
            assert!(
                !generic[0].replayed,
                "{label}: initial generic delivery is new"
            );
            let generic_id = generic[0].entry.id;
            let state_a_before_cancel: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
                "SELECT status, released_reason, spend_entry_id FROM budget_reservations \
                 WHERE reservation_key = $1",
            )
            .bind(&key_a)
            .fetch_one(pool)
            .await
            .expect("state a before cancel");
            assert_eq!(
                state_a_before_cancel,
                (
                    "consumed".to_owned(),
                    Some("completed".to_owned()),
                    Some(generic_id)
                ),
                "{label}: generic delivery provisionally consumes older A"
            );
            let state_b_before_cancel: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
                "SELECT status, released_reason, spend_entry_id FROM budget_reservations \
                 WHERE reservation_key = $1",
            )
            .bind(&key_b)
            .fetch_one(pool)
            .await
            .expect("state b before cancel");
            assert_eq!(
                state_b_before_cancel,
                ("active".to_owned(), None, None),
                "{label}: generic delivery leaves newer B active"
            );

            let status = BudgetStatusService::new(pool.clone())
                .status(project, Some(task), now + Duration::seconds(2))
                .await
                .expect("status after generic");
            assert_eq!(status.project_spent_micros, generic_cost);
            assert_eq!(
                status.reserved_micros, max_estimate_cost,
                "{label}: conservative reserved after generic"
            );
            assert_eq!(
                status.project_remaining_micros,
                Some(limit - generic_cost - max_estimate_cost)
            );
            assert_eq!(
                status.daily_remaining_micros,
                Some(limit - generic_cost - max_estimate_cost)
            );
            assert_eq!(
                status.task_remaining_micros,
                Some(task_limit - generic_cost - max_estimate_cost)
            );

            // Cancellation between generic delivery and B's keyed reassignment must release the
            // provisional owner A immediately and must not later be resurrected to active.
            let cancel_at = now + Duration::seconds(3);
            let mut tx = pool.begin().await.expect("cancel a tx");
            assert!(
                cancel_model_call_in_tx(&mut tx, &key_a, cancel_at)
                    .await
                    .expect("cancel provisional owner a"),
                "{label}: cancellation must release a provisionally consumed reservation"
            );
            tx.commit().await.expect("commit cancel a");
            let state_a_after_cancel: ReleasedReservationRow = sqlx::query_as(
                "SELECT reservation_key, status, released_reason, released_at, spend_entry_id \
                 FROM budget_reservations WHERE reservation_key = $1",
            )
            .bind(&key_a)
            .fetch_one(pool)
            .await
            .expect("state a after cancel");
            assert_eq!(
                (
                    state_a_after_cancel.1.as_str(),
                    state_a_after_cancel.2.as_deref(),
                    state_a_after_cancel.3,
                    state_a_after_cancel.4,
                ),
                (
                    "released",
                    Some("cancelled"),
                    Some(cancel_at),
                    Some(generic_id)
                ),
                "{label}: cancellation preserves released state and provisional link for reassignment"
            );
            let status = BudgetStatusService::new(pool.clone())
                .status(project, Some(task), now + Duration::seconds(4))
                .await
                .expect("status after cancel");
            assert_eq!(status.project_spent_micros, generic_cost);
            assert_eq!(
                status.reserved_micros, estimate_b_cost,
                "{label}: only remaining active B holds capacity after A cancellation"
            );
            assert_eq!(
                status.project_remaining_micros,
                Some(limit - generic_cost - estimate_b_cost)
            );
            assert_eq!(
                status.daily_remaining_micros,
                Some(limit - generic_cost - estimate_b_cost)
            );
            assert_eq!(
                status.task_remaining_micros,
                Some(task_limit - generic_cost - estimate_b_cost)
            );

            let record_generic = |at: OffsetDateTime| {
                let pool = pool.clone();
                async move {
                    let mut tx = pool.begin().await.expect("generic replay tx");
                    let outcomes = record_run_phase_usage_in_tx(
                        &mut tx,
                        project,
                        task,
                        run,
                        1,
                        &[RunPhaseUsage::new("run_usage", generic_usage, true, true)],
                        at,
                        None,
                    )
                    .await
                    .expect("replay generic");
                    tx.commit().await.expect("commit generic replay");
                    outcomes
                }
            };
            let settle = |key: String, usage: ReportedUsage, at: OffsetDateTime| {
                let pool = pool.clone();
                async move {
                    let mut tx = pool.begin().await.expect("settle tx");
                    let outcome = settle_model_call_report_in_tx(
                        &mut tx,
                        &ModelCallSettlementReport {
                            reservation_key: key,
                            usage,
                            cost_complete: true,
                            tokens_complete: true,
                            source: None,
                            occurred_at: at,
                            actor: None,
                        },
                    )
                    .await
                    .expect("settle model call");
                    tx.commit().await.expect("commit settlement");
                    outcome
                }
            };
            let ledger_rows = || {
                let pool = pool.clone();
                async move {
                    sqlx::query_as::<_, (i64, i64, i64)>(
                        "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
                         WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
                    )
                    .bind(run)
                    .fetch_all(&pool)
                    .await
                    .expect("ledger rows")
                }
            };
            let spend_counts = || {
                let pool = pool.clone();
                async move {
                    let counts: (i64, i64) = sqlx::query_as(
                        "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint \
                         FROM spend_ledger WHERE run_id = $1",
                    )
                    .bind(run)
                    .fetch_one(&pool)
                    .await
                    .expect("ledger summary");
                    let events: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM events \
                         WHERE run_id = $1 AND type = 'budget.spend_recorded'",
                    )
                    .bind(run)
                    .fetch_one(&pool)
                    .await
                    .expect("events");
                    let audits: i64 = sqlx::query_scalar(
                        "SELECT count(*) FROM audit_events \
                         WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
                    )
                    .bind(run.to_string())
                    .fetch_one(&pool)
                    .await
                    .expect("audits");
                    (counts, events, audits)
                }
            };
            let reservation_rows = || {
                let pool = pool.clone();
                let key_a = key_a.clone();
                let key_b = key_b.clone();
                async move {
                    sqlx::query_as::<_, ReleasedReservationRow>(
                        "SELECT reservation_key, status, released_reason, released_at, \
                                spend_entry_id \
                         FROM budget_reservations WHERE reservation_key IN ($1, $2) \
                         ORDER BY reservation_key",
                    )
                    .bind(key_a)
                    .bind(key_b)
                    .fetch_all(&pool)
                    .await
                    .expect("reservation rows")
                }
            };

            // Replaying generic delivery after cancellation must not consume B or alter A.
            let generic_after_cancel = record_generic(now + Duration::seconds(5)).await;
            assert_eq!(generic_after_cancel.len(), 1);
            assert!(generic_after_cancel[0].replayed);
            assert_eq!(generic_after_cancel[0].entry.id, generic_id);
            assert_eq!(
                reservation_rows().await,
                vec![
                    (
                        key_a.clone(),
                        "released".to_owned(),
                        Some("cancelled".to_owned()),
                        Some(cancel_at),
                        Some(generic_id),
                    ),
                    (key_b.clone(), "active".to_owned(), None, None, None,),
                ],
                "{label}: generic replay after cancellation keeps A released and B active"
            );
            assert_eq!(
                spend_counts().await,
                ((1, i64::try_from(generic_cost).unwrap()), 1, 1)
            );

            // B's keyed settlement claims the generic row from A. Detaching A must preserve its
            // cancelled release state (not resurrect it active) and leave B consumed/completed.
            let settle_b_at = now + Duration::seconds(6);
            let settled_b = settle(key_b.clone(), usage_b, settle_b_at).await;
            assert!(
                settled_b.replayed,
                "{label}: B keyed settlement claims the matching generic row"
            );
            assert_eq!(settled_b.spend.entry.id, generic_id);
            assert_eq!(settled_b.reservation_status, "consumed");
            let rows_after_b = reservation_rows().await;
            assert_eq!(
                rows_after_b[0],
                (
                    key_a.clone(),
                    "released".to_owned(),
                    Some("cancelled".to_owned()),
                    Some(cancel_at),
                    None,
                ),
                "{label}: keyed reassignment preserves A cancellation and detaches its tentative link"
            );
            assert_eq!(
                rows_after_b[1],
                (
                    key_b.clone(),
                    "consumed".to_owned(),
                    Some("completed".to_owned()),
                    Some(settle_b_at),
                    Some(generic_id),
                ),
                "{label}: B consumed and linked to generic row"
            );
            let status = BudgetStatusService::new(pool.clone())
                .status(project, Some(task), now + Duration::seconds(7))
                .await
                .expect("status after B reassignment");
            assert_eq!(status.project_spent_micros, generic_cost);
            assert_eq!(
                status.reserved_micros, 0,
                "{label}: no cancelled or consumed reservation holds capacity after B settlement"
            );
            assert_eq!(status.project_remaining_micros, Some(limit - generic_cost));
            assert_eq!(status.daily_remaining_micros, Some(limit - generic_cost));
            assert_eq!(
                status.task_remaining_micros,
                Some(task_limit - generic_cost)
            );

            // A's own late keyed usage appends its own row and links the released reservation while
            // preserving released/cancelled state, reason and timestamp.
            let settle_a_at = now + Duration::seconds(8);
            let settled_a = settle(key_a.clone(), usage_a, settle_a_at).await;
            assert!(
                !settled_a.replayed,
                "{label}: A late settlement appends its own ledger row"
            );
            assert_ne!(settled_a.spend.entry.id, generic_id);
            assert_eq!(settled_a.reservation_status, "released");
            let entry_a = settled_a.spend.entry.id;
            let rows_after_a = reservation_rows().await;
            assert_eq!(
                rows_after_a[0],
                (
                    key_a.clone(),
                    "released".to_owned(),
                    Some("cancelled".to_owned()),
                    Some(cancel_at),
                    Some(entry_a),
                ),
                "{label}: A late usage links released reservation without changing cancellation"
            );
            assert_eq!(
                rows_after_a[1],
                (
                    key_b.clone(),
                    "consumed".to_owned(),
                    Some("completed".to_owned()),
                    Some(settle_b_at),
                    Some(generic_id),
                ),
                "{label}: B remains consumed and linked"
            );

            let mut expected_rows = vec![
                (
                    i64::try_from(usage_a_cost).expect("usage a cost i64"),
                    i64::try_from(usage_a.input_tokens.expect("usage a in")).expect("usage a in"),
                    i64::try_from(usage_a.output_tokens.expect("usage a out"))
                        .expect("usage a out"),
                ),
                (
                    i64::try_from(usage_b_cost).expect("usage b cost i64"),
                    i64::try_from(usage_b.input_tokens.expect("usage b in")).expect("usage b in"),
                    i64::try_from(usage_b.output_tokens.expect("usage b out"))
                        .expect("usage b out"),
                ),
            ];
            expected_rows.sort_unstable();
            assert_eq!(
                ledger_rows().await,
                expected_rows,
                "{label}: two exact ledger rows"
            );
            assert_eq!(
                spend_counts().await,
                (
                    (2, i64::try_from(total_cost).expect("total cost i64")),
                    2,
                    2
                ),
                "{label}: aggregate spend and two events/audits"
            );
            let status = BudgetStatusService::new(pool.clone())
                .status(project, Some(task), now + Duration::seconds(9))
                .await
                .expect("status after A settlement");
            assert_eq!(status.project_spent_micros, total_cost);
            assert_eq!(status.reserved_micros, 0);
            assert_eq!(status.project_remaining_micros, Some(limit - total_cost));
            assert_eq!(status.daily_remaining_micros, Some(limit - total_cost));
            assert_eq!(status.task_remaining_micros, Some(task_limit - total_cost));

            // Repeated delivery of generic usage and both keyed settlements stays idempotent and
            // preserves released/consumed states, links, released timestamps and spend.
            let final_reservations = reservation_rows().await;
            for round in 0..2 {
                let offset = 10 + round * 4;
                let replay_generic = record_generic(now + Duration::seconds(offset)).await;
                assert_eq!(replay_generic.len(), 1);
                assert!(replay_generic[0].replayed);
                assert_eq!(replay_generic[0].entry.id, generic_id);
                let replay_b =
                    settle(key_b.clone(), usage_b, now + Duration::seconds(offset + 1)).await;
                assert!(replay_b.replayed);
                assert_eq!(replay_b.spend.entry.id, generic_id);
                assert_eq!(replay_b.reservation_status, "consumed");
                let replay_a =
                    settle(key_a.clone(), usage_a, now + Duration::seconds(offset + 2)).await;
                assert!(replay_a.replayed);
                assert_eq!(replay_a.spend.entry.id, entry_a);
                assert_eq!(replay_a.reservation_status, "released");
            }
            assert_eq!(
                reservation_rows().await,
                final_reservations,
                "{label}: repeated deliveries must not alter reservation state, links or timestamps"
            );
            assert_eq!(ledger_rows().await, expected_rows);
            assert_eq!(
                spend_counts().await,
                (
                    (2, i64::try_from(total_cost).expect("total cost i64")),
                    2,
                    2
                ),
                "{label}: replay never duplicates aggregate spend or events/audits"
            );
            let status = BudgetStatusService::new(pool.clone())
                .status(project, Some(task), now + Duration::seconds(20))
                .await
                .expect("status after replay");
            assert_eq!(status.project_spent_micros, total_cost);
            assert_eq!(status.reserved_micros, 0);
            assert_eq!(status.project_remaining_micros, Some(limit - total_cost));
            assert_eq!(status.daily_remaining_micros, Some(limit - total_cost));
            assert_eq!(status.task_remaining_micros, Some(task_limit - total_cost));

            // Cancelling A again after it settled is a no-op and cannot alter its released state.
            let mut tx = pool.begin().await.expect("cancel a replay tx");
            assert!(
                !cancel_model_call_in_tx(&mut tx, &key_a, now + Duration::seconds(21))
                    .await
                    .expect("cancel a replay")
            );
            tx.commit().await.expect("commit cancel a replay");
            assert_eq!(reservation_rows().await, final_reservations);
        }
    }
}

#[tokio::test]
async fn budget_limit_generic_first_replay_keeps_second_reservation_active() {
    let Some(db) = migrated_test_db_or_skip(
        "budget_limit_generic_first_replay_keeps_second_reservation_active",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage_a = ReportedUsage::known(40, 20, 60);
    for (label, usage_b) in [
        ("identical", usage_a),
        ("differing", ReportedUsage::known(50, 30, 70)),
    ] {
        let (_owner, project, task) =
            seed_project_task(pool, &format!("s02-limit-generic-replay-{label}")).await;
        let run = seed_run(pool, task, 1).await;
        // Each call reserves 60; exactly 120 of project/day capacity covers both reserved calls.
        set_limits(pool, project, Some(120), now).await;
        let key_a = format!("agent:limit-generic-replay-{label}-a");
        let key_b = format!("agent:limit-generic-replay-{label}-b");
        for (key, at) in [(&key_a, now), (&key_b, now + Duration::milliseconds(1))] {
            let mut tx = pool.begin().await.expect("reserve tx");
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(project, task, Some(run), key, priced_agent_estimate(), at),
            )
            .await
            .expect("reserve call");
            assert_eq!(outcome.decision(), CoreDecision::Allow);
            tx.commit().await.expect("commit reservation");
        }
        let reserved: (i64, i64) = sqlx::query_as(
            "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint \
             FROM budget_reservations WHERE run_id = $1 AND status = 'active'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("active reservations at limit");
        assert_eq!(reserved, (2, 120), "{label}: both calls fit exactly");

        let competing_task = seed_task(pool, project, &format!("Competing limit {label}")).await;
        let assert_competing_denied = |reservation_key: String, at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("competing tx");
                let outcome = reserve_model_call_in_tx(
                    &mut tx,
                    &reservation_request(
                        project,
                        competing_task,
                        None,
                        &reservation_key,
                        priced_agent_estimate(),
                        at,
                    ),
                )
                .await
                .expect("competing admission");
                tx.commit().await.expect("commit competing");
                assert_eq!(outcome.decision(), CoreDecision::Wait, "{label}: denied");
                assert!(outcome.reservation_id.is_none());
            }
        };
        assert_competing_denied(
            format!("agent:limit-generic-replay-{label}-compete-reserved"),
            now + Duration::seconds(1),
        )
        .await;

        let record_generic = |at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("generic tx");
                let outcomes = record_run_phase_usage_in_tx(
                    &mut tx,
                    project,
                    task,
                    run,
                    1,
                    &[RunPhaseUsage::new("run_usage", usage_a, true, true)],
                    at,
                    None,
                )
                .await
                .expect("record generic run phase usage");
                tx.commit().await.expect("commit generic");
                outcomes
            }
        };

        // First call's generic usage arrives first while both reservations are active: only the
        // oldest reservation is consumed and linked, while the second keeps holding capacity.
        let generic = record_generic(now + Duration::seconds(2)).await;
        assert_eq!(generic.len(), 1);
        assert!(
            !generic[0].replayed,
            "{label}: initial generic spend is new"
        );
        let generic_entry_id = generic[0].entry.id;
        let state_a: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id FROM budget_reservations \
             WHERE reservation_key = $1",
        )
        .bind(&key_a)
        .fetch_one(pool)
        .await
        .expect("first reservation state");
        assert_eq!(
            state_a,
            (
                "consumed".to_owned(),
                Some("completed".to_owned()),
                Some(generic_entry_id)
            ),
            "{label}: generic delivery consumes and links the first reservation once"
        );
        let state_b: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id FROM budget_reservations \
             WHERE reservation_key = $1",
        )
        .bind(&key_b)
        .fetch_one(pool)
        .await
        .expect("second reservation state");
        assert_eq!(
            state_b,
            ("active".to_owned(), None, None),
            "{label}: second reservation must remain active after first call usage"
        );
        assert_competing_denied(
            format!("agent:limit-generic-replay-{label}-compete-after-generic"),
            now + Duration::seconds(3),
        )
        .await;

        let second_before: (
            String,
            Option<String>,
            Option<Uuid>,
            Option<OffsetDateTime>,
            Option<OffsetDateTime>,
            OffsetDateTime,
        ) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id, released_at, expires_at, updated_at \
             FROM budget_reservations WHERE reservation_key = $1",
        )
        .bind(&key_b)
        .fetch_one(pool)
        .await
        .expect("second reservation before replay");

        // Repeated delivery of the first call's generic usage stays idempotent and never consumes
        // the second reservation or creates another ledger row/event/audit.
        for step in 0..2 {
            let replay = record_generic(now + Duration::seconds(4 + step)).await;
            assert_eq!(replay.len(), 1);
            assert!(replay[0].replayed, "{label}: repeated generic delivery");
            assert_eq!(replay[0].entry.id, generic_entry_id);
        }
        let second_after: (
            String,
            Option<String>,
            Option<Uuid>,
            Option<OffsetDateTime>,
            Option<OffsetDateTime>,
            OffsetDateTime,
        ) = sqlx::query_as(
            "SELECT status, released_reason, spend_entry_id, released_at, expires_at, updated_at \
             FROM budget_reservations WHERE reservation_key = $1",
        )
        .bind(&key_b)
        .fetch_one(pool)
        .await
        .expect("second reservation after replay");
        assert_eq!(
            second_after, second_before,
            "{label}: repeated generic delivery must not touch the second reservation"
        );
        let (row_count, spend_total): (i64, i64) = sqlx::query_as(
            "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint \
             FROM spend_ledger WHERE run_id = $1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("spend after generic replay");
        assert_eq!(row_count, 1, "{label}: one ledger row after replay");
        assert_eq!(spend_total, 60, "{label}: spend recorded once");
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("spend events after replay");
        assert_eq!(events, 1, "{label}: one spend event after replay");
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
        )
        .bind(run.to_string())
        .fetch_one(pool)
        .await
        .expect("spend audits after replay");
        assert_eq!(audits, 1, "{label}: one spend audit after replay");
        assert_competing_denied(
            format!("agent:limit-generic-replay-{label}-compete-after-replay"),
            now + Duration::seconds(6),
        )
        .await;

        // Settle both calls (newer keyed settlement first, then the older generic-first owner):
        // exact two-row totals, two events/audits, both reservations consumed and linked to
        // distinct ledger rows exactly once.
        let settle_key = |key: String, usage: ReportedUsage, at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("settle tx");
                let outcome = settle_model_call_report_in_tx(
                    &mut tx,
                    &ModelCallSettlementReport {
                        reservation_key: key,
                        usage,
                        cost_complete: true,
                        tokens_complete: true,
                        source: None,
                        occurred_at: at,
                        actor: None,
                    },
                )
                .await
                .expect("settle call");
                tx.commit().await.expect("commit settlement");
                outcome
            }
        };
        let settled_b = settle_key(key_b.clone(), usage_b, now + Duration::seconds(7)).await;
        let settled_a = settle_key(key_a.clone(), usage_a, now + Duration::seconds(8)).await;
        let identical_usage = usage_b == usage_a;
        assert_eq!(
            settled_b.replayed, identical_usage,
            "{label}: identical second settlement claims the generic row; differing appends its own"
        );
        if identical_usage {
            assert_eq!(settled_b.spend.entry.id, generic_entry_id);
            assert!(
                !settled_a.replayed,
                "{label}: older call appends its own spend row"
            );
            assert_ne!(settled_a.spend.entry.id, generic_entry_id);
        } else {
            assert_ne!(settled_b.spend.entry.id, generic_entry_id);
            assert!(
                settled_a.replayed,
                "{label}: older generic-first call replays the generic row"
            );
            assert_eq!(settled_a.spend.entry.id, generic_entry_id);
        }
        assert_eq!(settled_b.reservation_status, "consumed");
        assert_eq!(settled_a.reservation_status, "consumed");
        let states: Vec<(String, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("final reservation states");
        assert_eq!(states.len(), 2);
        for (key, status, reason, entry_id) in &states {
            assert_eq!(status, "consumed", "{label}: {key} consumed once");
            assert_eq!(reason.as_deref(), Some("completed"));
            assert!(entry_id.is_some(), "{label}: {key} linked once");
        }
        let linked_a = states
            .iter()
            .find(|row| row.0 == key_a)
            .and_then(|row| row.3);
        let linked_b = states
            .iter()
            .find(|row| row.0 == key_b)
            .and_then(|row| row.3);
        assert_eq!(linked_a, Some(settled_a.spend.entry.id));
        assert_eq!(linked_b, Some(settled_b.spend.entry.id));
        assert_ne!(linked_a, linked_b);

        let mut expected_rows = vec![
            (60_i64, 40_i64, 20_i64),
            (
                i64::try_from(usage_b.cost_micros.expect("cost")).expect("i64"),
                i64::try_from(usage_b.input_tokens.expect("in")).expect("i64"),
                i64::try_from(usage_b.output_tokens.expect("out")).expect("i64"),
            ),
        ];
        expected_rows.sort_unstable();
        let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
            "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
             WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
        )
        .bind(run)
        .fetch_all(pool)
        .await
        .expect("final ledger rows");
        assert_eq!(rows, expected_rows, "{label}: exact two ledger rows");
        let totals: (i64, i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                    COALESCE(SUM(tokens_in), 0)::bigint, \
                    COALESCE(SUM(tokens_out), 0)::bigint \
             FROM spend_ledger WHERE run_id = $1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("final aggregate spend");
        assert_eq!(
            totals,
            (
                expected_rows.iter().map(|row| row.0).sum(),
                expected_rows.iter().map(|row| row.1).sum(),
                expected_rows.iter().map(|row| row.2).sum(),
            ),
            "{label}: exact aggregate spend"
        );
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("final spend events");
        assert_eq!(events, 2, "{label}: two spend events");
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
        )
        .bind(run.to_string())
        .fetch_one(pool)
        .await
        .expect("final spend audits");
        assert_eq!(audits, 2, "{label}: two spend audits");

        let reservations_before: Vec<ReservationReplayState> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, updated_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("reservations before final replay");
        let replay_b = settle_key(key_b.clone(), usage_b, now + Duration::seconds(9)).await;
        assert!(replay_b.replayed, "{label}: repeated second settlement");
        assert_eq!(replay_b.spend.entry.id, settled_b.spend.entry.id);
        assert_eq!(replay_b.reservation_status, "consumed");
        let replay_a = settle_key(key_a.clone(), usage_a, now + Duration::seconds(10)).await;
        assert!(replay_a.replayed, "{label}: repeated first settlement");
        assert_eq!(replay_a.spend.entry.id, settled_a.spend.entry.id);
        assert_eq!(replay_a.reservation_status, "consumed");
        let replay_generic = record_generic(now + Duration::seconds(11)).await;
        assert_eq!(replay_generic.len(), 1);
        assert!(replay_generic[0].replayed);
        assert_eq!(replay_generic[0].entry.id, generic_entry_id);
        let reservations_now: Vec<ReservationReplayState> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, updated_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("reservations after final replay");
        assert_eq!(
            reservations_now, reservations_before,
            "{label}: repeated delivery must not re-consume reservations"
        );
        let row_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
                .bind(run)
                .fetch_one(pool)
                .await
                .expect("ledger count after replay");
        assert_eq!(row_count, 2);
        let spend_total: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE run_id = $1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("spend total after replay");
        assert_eq!(spend_total, totals.0);
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("events after replay");
        assert_eq!(events, 2);
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
        )
        .bind(run.to_string())
        .fetch_one(pool)
        .await
        .expect("audits after replay");
        assert_eq!(audits, 2);
    }
}

#[tokio::test]
async fn simultaneous_agent_and_reviewer_reservations_phase_aware_generic_and_keyed_delivery_settle_once()
 {
    let Some(db) = migrated_test_db_or_skip(
        "simultaneous_agent_and_reviewer_reservations_phase_aware_generic_and_keyed_delivery_settle_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let agent_usage = ReportedUsage::known(80, 40, 120);
    let reviewer_usage = ReportedUsage::known(30, 15, 45);
    for (label, generic_first, reverse_generic_phases) in [
        ("generic-first-ordered", true, false),
        ("generic-first-reversed", true, true),
        ("keyed-first-ordered-generic", false, false),
        ("keyed-first-reversed-generic", false, true),
    ] {
        let (_owner, project, task) =
            seed_project_task(pool, &format!("s02-phase-aware-{label}")).await;
        let run = seed_run(pool, task, 1).await;
        set_limits(pool, project, Some(10_000), now).await;
        let agent_key = format!("agent:phase-aware-{label}");
        let reviewer_key = format!("reviewer:phase-aware-{label}");

        // Reserve the agent call first and the reviewer call second so both reservations are
        // active simultaneously; the agent reservation is also the oldest row, so phase-unaware
        // selection would attach reviewer usage to the agent reservation.
        for (key, phase, estimate) in [
            (&agent_key, ModelCallPhase::Agent, priced_agent_estimate()),
            (
                &reviewer_key,
                ModelCallPhase::Reviewer,
                priced_reviewer_estimate(),
            ),
        ] {
            let mut tx = pool.begin().await.expect("reserve phase call tx");
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &ModelCallReservationRequest {
                    project_id: project,
                    task_id: task,
                    run_id: Some(run),
                    phase,
                    estimate: Some(estimate),
                    reservation_key: key.clone(),
                    ttl: Duration::minutes(30),
                    now,
                    actor: None,
                    unknown_policy: UnknownCostPolicy::default(),
                },
            )
            .await
            .expect("reserve phase call");
            assert_eq!(outcome.decision(), CoreDecision::Allow, "{label}: {key}");
            tx.commit().await.expect("commit phase reservation");
        }
        let status = BudgetStatusService::new(pool.clone())
            .status(project, None, now + Duration::seconds(1))
            .await
            .expect("status with active reservations");
        assert_eq!(status.project_spent_micros, 0, "{label}: no spend yet");
        assert_eq!(
            status.reserved_micros, 90,
            "{label}: both reservations hold capacity"
        );
        assert_eq!(
            status.project_remaining_micros,
            Some(9_910),
            "{label}: remaining capacity before delivery"
        );

        let record_generic = |at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let usages = if reverse_generic_phases {
                    [
                        RunPhaseUsage::new("reviewer_usage", reviewer_usage, true, true),
                        RunPhaseUsage::new("run_usage", agent_usage, true, true),
                    ]
                } else {
                    [
                        RunPhaseUsage::new("run_usage", agent_usage, true, true),
                        RunPhaseUsage::new("reviewer_usage", reviewer_usage, true, true),
                    ]
                };
                let mut tx = pool.begin().await.expect("generic tx");
                let outcomes =
                    record_run_phase_usage_in_tx(&mut tx, project, task, run, 1, &usages, at, None)
                        .await
                        .expect("record generic phase usage");
                tx.commit().await.expect("commit generic phase usage");
                outcomes
            }
        };
        let settle = |key: String, usage: ReportedUsage, at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("settle tx");
                let outcome = settle_model_call_report_in_tx(
                    &mut tx,
                    &ModelCallSettlementReport {
                        reservation_key: key,
                        usage,
                        cost_complete: true,
                        tokens_complete: true,
                        source: None,
                        occurred_at: at,
                        actor: None,
                    },
                )
                .await
                .expect("settle phase call");
                tx.commit().await.expect("commit phase settlement");
                outcome
            }
        };

        let entries_by_source = |outcomes: &[atrium_server::budgets::SpendRecordOutcome]| {
            outcomes
                .iter()
                .map(|outcome| (outcome.entry.source.clone(), outcome.entry.id))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let assert_links =
            |pool: &PgPool, label: &'static str, agent_entry: Uuid, reviewer_entry: Uuid| {
                let pool = pool.clone();
                let agent_key = agent_key.clone();
                let reviewer_key = reviewer_key.clone();
                async move {
                    let states: Vec<(String, String, Option<String>, Option<Uuid>)> =
                        sqlx::query_as(
                            "SELECT reservation_key, status, released_reason, spend_entry_id \
                     FROM budget_reservations WHERE reservation_key IN ($1, $2) \
                     ORDER BY reservation_key",
                        )
                        .bind(&agent_key)
                        .bind(&reviewer_key)
                        .fetch_all(&pool)
                        .await
                        .expect("reservation states");
                    assert_eq!(states.len(), 2, "{label}: two reservations");
                    for (key, status, reason, linked) in &states {
                        assert_eq!(status, "consumed", "{label}: {key} consumed once");
                        assert_eq!(reason.as_deref(), Some("completed"));
                        let expected = if key == &agent_key {
                            agent_entry
                        } else {
                            reviewer_entry
                        };
                        assert_eq!(
                            *linked,
                            Some(expected),
                            "{label}: {key} links its phase ledger row"
                        );
                    }
                    assert_ne!(
                        agent_entry, reviewer_entry,
                        "{label}: distinct phase reservations link distinct rows"
                    );
                }
            };

        let (agent_entry, reviewer_entry) = if generic_first {
            let outcomes = record_generic(now + Duration::seconds(2)).await;
            assert_eq!(outcomes.len(), 2, "{label}: two generic phase rows");
            assert!(
                outcomes.iter().all(|outcome| !outcome.replayed),
                "{label}: initial generic phase delivery records both rows"
            );
            let entries = entries_by_source(&outcomes);
            let agent_entry = *entries.get("run_usage").expect("agent row");
            let reviewer_entry = *entries.get("reviewer_usage").expect("reviewer row");
            assert_links(pool, label, agent_entry, reviewer_entry).await;

            let replay_agent =
                settle(agent_key.clone(), agent_usage, now + Duration::seconds(3)).await;
            assert!(
                replay_agent.replayed,
                "{label}: agent settlement replays generic row"
            );
            assert_eq!(replay_agent.spend.entry.id, agent_entry);
            assert_eq!(replay_agent.reservation_status, "consumed");
            let replay_reviewer = settle(
                reviewer_key.clone(),
                reviewer_usage,
                now + Duration::seconds(4),
            )
            .await;
            assert!(
                replay_reviewer.replayed,
                "{label}: reviewer settlement replays generic row"
            );
            assert_eq!(replay_reviewer.spend.entry.id, reviewer_entry);
            assert_eq!(replay_reviewer.reservation_status, "consumed");
            (agent_entry, reviewer_entry)
        } else {
            let settled_agent =
                settle(agent_key.clone(), agent_usage, now + Duration::seconds(2)).await;
            assert!(!settled_agent.replayed, "{label}: agent settlement is new");
            assert_eq!(settled_agent.reservation_status, "consumed");
            let settled_reviewer = settle(
                reviewer_key.clone(),
                reviewer_usage,
                now + Duration::seconds(3),
            )
            .await;
            assert!(
                !settled_reviewer.replayed,
                "{label}: reviewer settlement is new"
            );
            assert_eq!(settled_reviewer.reservation_status, "consumed");
            let agent_entry = settled_agent.spend.entry.id;
            let reviewer_entry = settled_reviewer.spend.entry.id;
            assert_links(pool, label, agent_entry, reviewer_entry).await;

            // Reversed generic delivery arrives after both keyed settlements and must replay
            // both phase rows without adding spend or relinking reservations.
            let generic = record_generic(now + Duration::seconds(4)).await;
            assert_eq!(generic.len(), 2, "{label}: two replayed generic phase rows");
            assert!(
                generic.iter().all(|outcome| outcome.replayed),
                "{label}: generic delivery replays both keyed rows"
            );
            let entries = entries_by_source(&generic);
            assert_eq!(entries.get("run_usage"), Some(&agent_entry));
            assert_eq!(entries.get("reviewer_usage"), Some(&reviewer_entry));
            (agent_entry, reviewer_entry)
        };

        // Repeated generic and keyed deliveries are idempotent everywhere.
        let generic_replay = record_generic(now + Duration::seconds(5)).await;
        assert_eq!(generic_replay.len(), 2);
        assert!(generic_replay.iter().all(|outcome| outcome.replayed));
        let entries = entries_by_source(&generic_replay);
        assert_eq!(entries.get("run_usage"), Some(&agent_entry));
        assert_eq!(entries.get("reviewer_usage"), Some(&reviewer_entry));
        for (key, usage, at) in [
            (agent_key.clone(), agent_usage, now + Duration::seconds(6)),
            (
                reviewer_key.clone(),
                reviewer_usage,
                now + Duration::seconds(7),
            ),
        ] {
            let replay = settle(key.clone(), usage, at).await;
            assert!(replay.replayed, "{label}: repeated settlement {key}");
            assert_eq!(
                replay.spend.entry.id,
                if key == agent_key {
                    agent_entry
                } else {
                    reviewer_entry
                }
            );
            assert_eq!(replay.reservation_status, "consumed");
        }
        assert_links(pool, label, agent_entry, reviewer_entry).await;

        let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
            "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
             WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
        )
        .bind(run)
        .fetch_all(pool)
        .await
        .expect("phase ledger rows");
        assert_eq!(
            rows,
            vec![(45, 30, 15), (120, 80, 40)],
            "{label}: exactly two phase ledger rows"
        );
        let totals: (i64, i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                    COALESCE(SUM(tokens_in), 0)::bigint, \
                    COALESCE(SUM(tokens_out), 0)::bigint \
             FROM spend_ledger WHERE run_id = $1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("phase aggregate spend");
        assert_eq!(totals, (165, 110, 55), "{label}: exact aggregate spend");
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("phase spend events");
        assert_eq!(events, 2, "{label}: two spend events");
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
        )
        .bind(run.to_string())
        .fetch_one(pool)
        .await
        .expect("phase spend audits");
        assert_eq!(audits, 2, "{label}: two spend audits");

        let status = BudgetStatusService::new(pool.clone())
            .status(project, None, now + Duration::seconds(8))
            .await
            .expect("final status");
        assert_eq!(status.project_spent_micros, 165, "{label}: recorded spend");
        assert_eq!(
            status.reserved_micros, 0,
            "{label}: no double-held capacity"
        );
        assert_eq!(
            status.project_remaining_micros,
            Some(9_835),
            "{label}: exact remaining capacity"
        );
        assert_eq!(status.daily_remaining_micros, Some(9_835));
    }
}

#[allow(clippy::too_many_arguments)]
async fn assert_budget_remaining(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    at: OffsetDateTime,
    expected_spent: u64,
    expected_reserved: u64,
    label: &str,
    stage: &str,
) {
    let status = BudgetStatusService::new(pool.clone())
        .status(project, Some(task), at)
        .await
        .expect("budget status");
    assert_eq!(
        status.project_spent_micros, expected_spent,
        "{label}: {stage} recorded spend"
    );
    assert_eq!(
        status.reserved_micros, expected_reserved,
        "{label}: {stage} reserved capacity"
    );
    assert_eq!(
        status.project_remaining_micros,
        Some(500 - expected_spent - expected_reserved),
        "{label}: {stage} project remaining capacity"
    );
    assert_eq!(
        status.daily_remaining_micros,
        Some(500 - expected_spent - expected_reserved),
        "{label}: {stage} daily remaining capacity"
    );
    assert_eq!(
        status.task_remaining_micros,
        Some(420 - expected_spent - expected_reserved),
        "{label}: {stage} task remaining capacity"
    );
    // This fixture prices each input and output token at one micro.
    assert_eq!(
        status.project_spent_tokens, expected_spent,
        "{label}: {stage}"
    );
    assert_eq!(
        status.daily_spent_tokens, expected_spent,
        "{label}: {stage}"
    );
    assert_eq!(status.task_spent_tokens, expected_spent, "{label}: {stage}");
    assert_eq!(
        status.reserved_tokens, expected_reserved,
        "{label}: {stage}"
    );
    let used = expected_spent + expected_reserved;
    assert_eq!(
        status.project_remaining_tokens,
        Some(800 - used),
        "{label}: {stage}"
    );
    assert_eq!(
        status.daily_remaining_tokens,
        Some(700 - used),
        "{label}: {stage}"
    );
    assert_eq!(
        status.task_remaining_tokens,
        Some(600 - used),
        "{label}: {stage}"
    );
}

async fn assert_run_ledger_counts(
    pool: &PgPool,
    run: Uuid,
    expected_rows: i64,
    expected_cost: i64,
    label: &str,
    stage: &str,
) {
    let ledger: (i64, i64) = sqlx::query_as(
        "SELECT count(*)::bigint, COALESCE(SUM(cost_micros), 0)::bigint \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("ledger summary");
    assert_eq!(
        ledger,
        (expected_rows, expected_cost),
        "{label}: {stage} ledger rows and spend"
    );
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("spend events");
    assert_eq!(events, expected_rows, "{label}: {stage} spend event count");
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
    )
    .bind(run.to_string())
    .fetch_one(pool)
    .await
    .expect("spend audits");
    assert_eq!(audits, expected_rows, "{label}: {stage} spend audit count");
}

type ReservationLinkState = (String, Option<String>, Option<Uuid>, bool);

async fn reservation_link_state(pool: &PgPool, key: &str) -> ReservationLinkState {
    sqlx::query_as(
        "SELECT status, released_reason, spend_entry_id, spend_link_provisional \
         FROM budget_reservations WHERE reservation_key = $1",
    )
    .bind(key)
    .fetch_one(pool)
    .await
    .expect("reservation link state")
}

fn usage_triple(usage: ReportedUsage) -> (i64, i64, i64) {
    (
        i64::try_from(usage.cost_micros.expect("reported cost")).expect("i64"),
        i64::try_from(usage.input_tokens.expect("reported input tokens")).expect("i64"),
        i64::try_from(usage.output_tokens.expect("reported output tokens")).expect("i64"),
    )
}

#[tokio::test]
async fn generic_first_whole_run_and_dedicated_phase_reservations_differing_usage_settle_once() {
    let Some(db) = migrated_test_db_or_skip(
        "generic_first_whole_run_and_dedicated_phase_reservations_differing_usage_settle_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await
        .expect("PostgreSQL server version");
    eprintln!("Cross-phase reconciliation on PostgreSQL {version}");
    let whole_usage = ReportedUsage::known(80, 40, 120);
    let whole_estimate = estimate_run_budget(
        TokenEstimate::new(40, 20),
        Some(TokenEstimate::new(20, 10)),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    );
    assert_eq!(whole_estimate.cost_micros, Some(90));
    assert_eq!(whole_estimate.tokens, TokenEstimate::new(60, 30));
    let whole_cost = i64::try_from(whole_usage.cost_micros.expect("whole cost")).expect("i64");
    let whole_hold =
        i64::try_from(whole_estimate.cost_micros.expect("whole estimate")).expect("i64");
    assert_ne!(whole_hold, whole_cost);
    for (phase_label, phase, source, dedicated_estimate, dedicated_usage) in [
        (
            "agent",
            ModelCallPhase::Agent,
            "run_usage",
            priced_agent_estimate(),
            ReportedUsage::known(50, 20, 70),
        ),
        (
            "reviewer",
            ModelCallPhase::Reviewer,
            "reviewer_usage",
            priced_reviewer_estimate(),
            ReportedUsage::known(30, 15, 45),
        ),
    ] {
        let dedicated_cost = i64::try_from(
            dedicated_estimate
                .cost_micros
                .expect("dedicated estimate cost"),
        )
        .expect("i64");
        let dedicated_usage_cost =
            i64::try_from(dedicated_usage.cost_micros.expect("dedicated usage cost")).expect("i64");
        assert_ne!(whole_usage, dedicated_usage);
        assert_ne!(whole_cost, dedicated_cost);
        assert_ne!(dedicated_usage_cost, dedicated_cost);
        for (generic_is_whole, generic_label) in [(true, "gwhole"), (false, "gded")] {
            let generic_usage = if generic_is_whole {
                whole_usage
            } else {
                dedicated_usage
            };
            let generic_cost = if generic_is_whole {
                whole_cost
            } else {
                dedicated_usage_cost
            };
            for (settle_whole_first, order_label) in [(true, "wfirst"), (false, "dfirst")] {
                let label = format!("{phase_label}-{generic_label}-{order_label}");
                let (_owner, project, task) =
                    seed_project_task(pool, &format!("s02-wd-{label}")).await;
                let run = seed_run(pool, task, 1).await;
                BudgetLimitService::new(pool.clone())
                    .replace_limits(
                        project,
                        &ReplaceBudgetLimitsInput {
                            project_limit: BudgetLimit::new(Some(500), Some(800)),
                            daily_limit: BudgetLimit::new(Some(500), Some(700)),
                            task_limits: vec![TaskBudgetLimitRecord {
                                task_id: task,
                                limit: BudgetLimit::new(Some(420), Some(600)),
                            }],
                            expected_revision: None,
                            if_match: None,
                        },
                        now,
                        None,
                        &BudgetActor::system(),
                    )
                    .await
                    .expect("cross-phase cost and token limits");
                let whole_key = format!("whole-run:{label}");
                let dedicated_key = format!("{phase_label}-dedicated:{label}");

                // Both the whole-run reservation and the dedicated phase reservation are active
                // simultaneously on the same run.
                let mut tx = pool.begin().await.expect("whole-run reserve tx");
                let whole_request = GateRequest::new(project, now)
                    .with_task(task)
                    .with_run_estimate(&whole_estimate, Some(run), Some(whole_key.clone()));
                let whole_outcome = gate_and_reserve_in_tx(&mut tx, &whole_request)
                    .await
                    .expect("reserve whole-run estimate");
                assert_eq!(
                    whole_outcome.decision(),
                    CoreDecision::Allow,
                    "{label}: whole-run reservation admitted"
                );
                tx.commit().await.expect("commit whole-run reservation");

                let mut tx = pool.begin().await.expect("dedicated reserve tx");
                let dedicated_outcome = reserve_model_call_in_tx(
                    &mut tx,
                    &ModelCallReservationRequest {
                        project_id: project,
                        task_id: task,
                        run_id: Some(run),
                        phase,
                        estimate: Some(dedicated_estimate),
                        reservation_key: dedicated_key.clone(),
                        ttl: Duration::minutes(30),
                        now: now + Duration::seconds(1),
                        actor: None,
                        unknown_policy: UnknownCostPolicy::default(),
                    },
                )
                .await
                .expect("reserve dedicated phase call");
                assert_eq!(
                    dedicated_outcome.decision(),
                    CoreDecision::Allow,
                    "{label}: dedicated phase reservation admitted"
                );
                tx.commit().await.expect("commit dedicated reservation");

                assert_budget_remaining(
                    pool,
                    project,
                    task,
                    now + Duration::seconds(2),
                    0,
                    u64::try_from(whole_hold + dedicated_cost).expect("reserved cost"),
                    &label,
                    "initial",
                )
                .await;
                assert_eq!(
                    reservation_link_state(pool, &whole_key).await,
                    ("active".to_owned(), None, None, false)
                );
                assert_eq!(
                    reservation_link_state(pool, &dedicated_key).await,
                    ("active".to_owned(), None, None, false)
                );

                let record_generic = |at: OffsetDateTime| {
                    let pool = pool.clone();
                    async move {
                        let mut tx = pool.begin().await.expect("generic tx");
                        let outcomes = record_run_phase_usage_in_tx(
                            &mut tx,
                            project,
                            task,
                            run,
                            1,
                            &[RunPhaseUsage::new(source, generic_usage, true, true)],
                            at,
                            None,
                        )
                        .await
                        .expect("record generic phase usage");
                        tx.commit().await.expect("commit generic phase usage");
                        outcomes
                    }
                };
                let settle = |key: String, usage: ReportedUsage, at: OffsetDateTime| {
                    let pool = pool.clone();
                    async move {
                        let mut tx = pool.begin().await.expect("settle tx");
                        let outcome = settle_model_call_report_in_tx(
                            &mut tx,
                            &ModelCallSettlementReport {
                                reservation_key: key,
                                usage,
                                cost_complete: true,
                                tokens_complete: true,
                                source: Some(source.to_owned()),
                                occurred_at: at,
                                actor: None,
                            },
                        )
                        .await
                        .expect("settle reservation");
                        tx.commit().await.expect("commit settlement");
                        outcome
                    }
                };

                // Generic run-phase delivery arrives first. It provisionally links the dedicated
                // phase reservation because that phase covers the usage source, leaving the
                // whole-run reservation active; conservative attribution still holds the larger
                // whole-run estimate (90) across project/day/task capacity.
                let generic = record_generic(now + Duration::seconds(3)).await;
                assert_eq!(generic.len(), 1);
                assert!(
                    !generic[0].replayed,
                    "{label}: initial generic delivery is new"
                );
                assert_eq!(
                    usage_triple(ReportedUsage::known(
                        generic[0].entry.tokens_in,
                        generic[0].entry.tokens_out,
                        generic[0].entry.cost_micros
                    )),
                    usage_triple(generic_usage),
                    "{label}: generic row carries delivered usage"
                );
                let generic_entry_id = generic[0].entry.id;
                assert_eq!(
                    reservation_link_state(pool, &whole_key).await,
                    ("active".to_owned(), None, None, false),
                    "{label}: generic delivery leaves whole-run reservation active"
                );
                assert_eq!(
                    reservation_link_state(pool, &dedicated_key).await,
                    (
                        "consumed".to_owned(),
                        Some("completed".to_owned()),
                        Some(generic_entry_id),
                        true
                    ),
                    "{label}: generic delivery provisionally links dedicated phase reservation"
                );
                assert_budget_remaining(
                    pool,
                    project,
                    task,
                    now + Duration::seconds(3),
                    u64::try_from(generic_cost).expect("generic cost"),
                    u64::try_from(whole_hold).expect("whole estimate"),
                    &label,
                    "after generic",
                )
                .await;
                assert_run_ledger_counts(pool, run, 1, generic_cost, &label, "after generic").await;

                let generic_replay = record_generic(now + Duration::seconds(4)).await;
                assert_eq!(generic_replay.len(), 1);
                assert!(generic_replay[0].replayed);
                assert_eq!(generic_replay[0].entry.id, generic_entry_id);
                assert_budget_remaining(
                    pool,
                    project,
                    task,
                    now + Duration::seconds(4),
                    u64::try_from(generic_cost).expect("generic cost"),
                    u64::try_from(whole_hold).expect("whole estimate"),
                    &label,
                    "after duplicate generic",
                )
                .await;
                assert_run_ledger_counts(
                    pool,
                    run,
                    1,
                    generic_cost,
                    &label,
                    "after duplicate generic",
                )
                .await;

                let first_is_whole = settle_whole_first;
                let first_key = if first_is_whole {
                    whole_key.clone()
                } else {
                    dedicated_key.clone()
                };
                let first_usage = if first_is_whole {
                    whole_usage
                } else {
                    dedicated_usage
                };
                let second_key = if first_is_whole {
                    dedicated_key.clone()
                } else {
                    whole_key.clone()
                };
                let second_usage = if first_is_whole {
                    dedicated_usage
                } else {
                    whole_usage
                };
                let first_is_generic_owner =
                    (generic_is_whole && first_is_whole) || (!generic_is_whole && !first_is_whole);
                let settled_first =
                    settle(first_key.clone(), first_usage, now + Duration::seconds(5)).await;
                assert_eq!(
                    settled_first.reservation_status, "consumed",
                    "{label}: first reservation consumed"
                );
                if first_is_generic_owner {
                    assert!(
                        settled_first.replayed,
                        "{label}: generic-owning first settlement claims the generic row"
                    );
                    assert_eq!(settled_first.spend.entry.id, generic_entry_id);
                } else {
                    assert!(
                        !settled_first.replayed,
                        "{label}: differing non-owner first settlement appends its own row"
                    );
                    assert_ne!(settled_first.spend.entry.id, generic_entry_id);
                    assert_eq!(
                        usage_triple(ReportedUsage::known(
                            settled_first.spend.entry.tokens_in,
                            settled_first.spend.entry.tokens_out,
                            settled_first.spend.entry.cost_micros
                        )),
                        usage_triple(first_usage)
                    );
                }
                let (expected_spent, expected_reserved) = if first_is_generic_owner {
                    (
                        generic_cost,
                        if first_is_whole {
                            dedicated_cost
                        } else {
                            whole_hold
                        },
                    )
                } else {
                    (whole_cost + dedicated_usage_cost, 0)
                };
                assert_budget_remaining(
                    pool,
                    project,
                    task,
                    now + Duration::seconds(5),
                    u64::try_from(expected_spent).expect("spent"),
                    u64::try_from(expected_reserved).expect("reserved"),
                    &label,
                    "after first settlement",
                )
                .await;
                assert_run_ledger_counts(
                    pool,
                    run,
                    if first_is_generic_owner { 1 } else { 2 },
                    expected_spent,
                    &label,
                    "after first settlement",
                )
                .await;
                if first_is_generic_owner {
                    assert_eq!(
                        reservation_link_state(pool, &first_key).await,
                        (
                            "consumed".to_owned(),
                            Some("completed".to_owned()),
                            Some(generic_entry_id),
                            false
                        ),
                        "{label}: generic-owning first settlement confirms its link"
                    );
                    assert_eq!(
                        reservation_link_state(pool, &second_key).await,
                        ("active".to_owned(), None, None, false),
                        "{label}: detaching the wrong provisional owner restores it to active"
                    );
                } else {
                    assert_eq!(
                        reservation_link_state(pool, &first_key).await,
                        (
                            "consumed".to_owned(),
                            Some("completed".to_owned()),
                            Some(settled_first.spend.entry.id),
                            false
                        ),
                        "{label}: first non-owner links its own differing usage row"
                    );
                    assert_eq!(
                        reservation_link_state(pool, &second_key).await,
                        (
                            "consumed".to_owned(),
                            Some("completed".to_owned()),
                            Some(generic_entry_id),
                            true
                        ),
                        "{label}: generic row stays provisionally owned until its keyed settlement"
                    );
                }

                let replay_first =
                    settle(first_key.clone(), first_usage, now + Duration::seconds(6)).await;
                assert!(
                    replay_first.replayed,
                    "{label}: duplicate first settlement replays"
                );
                assert_eq!(
                    replay_first.spend.entry.id, settled_first.spend.entry.id,
                    "{label}: duplicate first settlement keeps row"
                );
                assert_eq!(replay_first.reservation_status, "consumed");
                assert_budget_remaining(
                    pool,
                    project,
                    task,
                    now + Duration::seconds(6),
                    u64::try_from(expected_spent).expect("spent"),
                    u64::try_from(expected_reserved).expect("reserved"),
                    &label,
                    "after duplicate first settlement",
                )
                .await;
                assert_run_ledger_counts(
                    pool,
                    run,
                    if first_is_generic_owner { 1 } else { 2 },
                    expected_spent,
                    &label,
                    "after duplicate first settlement",
                )
                .await;

                let settled_second =
                    settle(second_key.clone(), second_usage, now + Duration::seconds(7)).await;
                let second_is_generic_owner = !first_is_generic_owner;
                assert_eq!(settled_second.reservation_status, "consumed");
                if second_is_generic_owner {
                    assert!(
                        settled_second.replayed,
                        "{label}: second settlement claims the generic row"
                    );
                    assert_eq!(settled_second.spend.entry.id, generic_entry_id);
                } else {
                    assert!(
                        !settled_second.replayed,
                        "{label}: second settlement appends its differing usage row"
                    );
                    assert_ne!(settled_second.spend.entry.id, generic_entry_id);
                    assert_eq!(
                        usage_triple(ReportedUsage::known(
                            settled_second.spend.entry.tokens_in,
                            settled_second.spend.entry.tokens_out,
                            settled_second.spend.entry.cost_micros
                        )),
                        usage_triple(second_usage)
                    );
                }
                let (whole_entry, dedicated_entry) = if settle_whole_first {
                    (settled_first.spend.entry.id, settled_second.spend.entry.id)
                } else {
                    (settled_second.spend.entry.id, settled_first.spend.entry.id)
                };
                assert_ne!(whole_entry, dedicated_entry);
                if generic_is_whole {
                    assert_eq!(whole_entry, generic_entry_id);
                    assert_ne!(dedicated_entry, generic_entry_id);
                } else {
                    assert_eq!(dedicated_entry, generic_entry_id);
                    assert_ne!(whole_entry, generic_entry_id);
                }
                assert_eq!(
                    reservation_link_state(pool, &whole_key).await,
                    (
                        "consumed".to_owned(),
                        Some("completed".to_owned()),
                        Some(whole_entry),
                        false
                    ),
                    "{label}: whole-run reservation links its own usage row exactly once"
                );
                assert_eq!(
                    reservation_link_state(pool, &dedicated_key).await,
                    (
                        "consumed".to_owned(),
                        Some("completed".to_owned()),
                        Some(dedicated_entry),
                        false
                    ),
                    "{label}: dedicated phase reservation links its own usage row exactly once"
                );
                let total_cost = whole_cost + dedicated_usage_cost;
                let mut expected_rows =
                    vec![usage_triple(whole_usage), usage_triple(dedicated_usage)];
                expected_rows.sort_unstable();
                let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
                    "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
                     WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
                )
                .bind(run)
                .fetch_all(pool)
                .await
                .expect("ledger rows");
                assert_eq!(
                    rows, expected_rows,
                    "{label}: both actual usage amounts persist exactly once"
                );
                let totals: (i64, i64, i64) = sqlx::query_as(
                    "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                            COALESCE(SUM(tokens_in), 0)::bigint, \
                            COALESCE(SUM(tokens_out), 0)::bigint \
                     FROM spend_ledger WHERE run_id = $1",
                )
                .bind(run)
                .fetch_one(pool)
                .await
                .expect("ledger totals");
                let expected_whole = usage_triple(whole_usage);
                let expected_dedicated = usage_triple(dedicated_usage);
                assert_eq!(
                    totals,
                    (
                        expected_whole.0 + expected_dedicated.0,
                        expected_whole.1 + expected_dedicated.1,
                        expected_whole.2 + expected_dedicated.2,
                    ),
                    "{label}: exact aggregate spend"
                );
                assert_budget_remaining(
                    pool,
                    project,
                    task,
                    now + Duration::seconds(7),
                    u64::try_from(total_cost).expect("total"),
                    0,
                    &label,
                    "after both settlements",
                )
                .await;
                assert_run_ledger_counts(pool, run, 2, total_cost, &label, "after settlements")
                    .await;
                let audit_rows: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT metadata ->> 'spend_entry_id', count(*)::bigint \
                     FROM audit_events \
                     WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1 \
                     GROUP BY metadata ->> 'spend_entry_id' \
                     ORDER BY metadata ->> 'spend_entry_id'",
                )
                .bind(run.to_string())
                .fetch_all(pool)
                .await
                .expect("spend audits per entry");
                let mut expected_audits = vec![
                    (whole_entry.to_string(), 1_i64),
                    (dedicated_entry.to_string(), 1_i64),
                ];
                expected_audits.sort();
                let mut actual_audits = audit_rows;
                actual_audits.sort();
                assert_eq!(
                    actual_audits, expected_audits,
                    "{label}: one audit per persisted usage row"
                );

                let reservations_before: Vec<ReservationReplayState> = sqlx::query_as(
                    "SELECT reservation_key, status, released_reason, released_at, updated_at, \
                            spend_entry_id \
                     FROM budget_reservations WHERE reservation_key IN ($1, $2) \
                     ORDER BY reservation_key",
                )
                .bind(&whole_key)
                .bind(&dedicated_key)
                .fetch_all(pool)
                .await
                .expect("reservations before duplicate delivery");
                for round in 0..2 {
                    let offset = 8 + round * 3;
                    let generic_replay = record_generic(now + Duration::seconds(offset)).await;
                    assert_eq!(generic_replay.len(), 1);
                    assert!(generic_replay[0].replayed);
                    assert_eq!(generic_replay[0].entry.id, generic_entry_id);
                    let whole_replay = settle(
                        whole_key.clone(),
                        whole_usage,
                        now + Duration::seconds(offset + 1),
                    )
                    .await;
                    assert!(whole_replay.replayed);
                    assert_eq!(whole_replay.spend.entry.id, whole_entry);
                    assert_eq!(whole_replay.reservation_status, "consumed");
                    let dedicated_replay = settle(
                        dedicated_key.clone(),
                        dedicated_usage,
                        now + Duration::seconds(offset + 2),
                    )
                    .await;
                    assert!(dedicated_replay.replayed);
                    assert_eq!(dedicated_replay.spend.entry.id, dedicated_entry);
                    assert_eq!(dedicated_replay.reservation_status, "consumed");
                    assert_budget_remaining(
                        pool,
                        project,
                        task,
                        now + Duration::seconds(offset + 2),
                        u64::try_from(total_cost).expect("total"),
                        0,
                        &label,
                        "after duplicate deliveries",
                    )
                    .await;
                    assert_run_ledger_counts(
                        pool,
                        run,
                        2,
                        total_cost,
                        &label,
                        "after duplicate deliveries",
                    )
                    .await;
                }
                let reservations_after: Vec<ReservationReplayState> = sqlx::query_as(
                    "SELECT reservation_key, status, released_reason, released_at, updated_at, \
                            spend_entry_id \
                     FROM budget_reservations WHERE reservation_key IN ($1, $2) \
                     ORDER BY reservation_key",
                )
                .bind(&whole_key)
                .bind(&dedicated_key)
                .fetch_all(pool)
                .await
                .expect("reservations after duplicate delivery");
                assert_eq!(
                    reservations_after, reservations_before,
                    "{label}: duplicate deliveries never alter settled reservations"
                );
                let audits_after: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM audit_events \
                     WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
                )
                .bind(run.to_string())
                .fetch_one(pool)
                .await
                .expect("audits after duplicates");
                assert_eq!(
                    audits_after, 2,
                    "{label}: duplicate deliveries append no audits"
                );
                eprintln!(
                    "{label}: replay verified; cost/input/output {totals:?}, project/day/task micros left {}/{}/{}",
                    500 - total_cost,
                    500 - total_cost,
                    420 - total_cost
                );
            }
        }
    }
}

#[tokio::test]
async fn expired_and_cancelled_same_phase_reservations_identical_late_usage_settle_once() {
    let Some(db) = migrated_test_db_or_skip(
        "expired_and_cancelled_same_phase_reservations_identical_late_usage_settle_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage = ReportedUsage::known(40, 20, 60);
    let cancellation_at = now + Duration::seconds(1);
    let expiry_sweep_at = now + Duration::minutes(31);
    let generic_at = now + Duration::minutes(32);
    for (label, generic_position, settle_a_first) in [
        ("direct-a-first", "none", true),
        ("direct-b-first", "none", false),
        ("generic-first-a-first", "first", true),
        ("generic-first-b-first", "first", false),
        ("generic-between-a-first", "between", true),
        ("generic-between-b-first", "between", false),
        ("generic-after-a-first", "after", true),
        ("generic-after-b-first", "after", false),
    ] {
        let (_owner, project, task) =
            seed_project_task(pool, &format!("s02-released-late-{label}")).await;
        let run = seed_run(pool, task, 1).await;
        set_limits(pool, project, Some(10_000), now).await;
        let key_a = format!("agent:released-late-{label}-a");
        let key_b = format!("agent:released-late-{label}-b");
        for key in [&key_a, &key_b] {
            let mut tx = pool.begin().await.expect("reserve tx");
            let outcome = reserve_model_call_in_tx(
                &mut tx,
                &reservation_request(project, task, Some(run), key, priced_agent_estimate(), now),
            )
            .await
            .expect("reserve released same-phase call");
            assert_eq!(outcome.decision(), CoreDecision::Allow);
            tx.commit().await.expect("commit reservation");
        }
        let mut tx = pool.begin().await.expect("cancel tx");
        assert!(
            cancel_model_call_in_tx(&mut tx, &key_a, cancellation_at)
                .await
                .expect("cancel reservation a")
        );
        tx.commit().await.expect("commit cancel");
        let expired = release_expired_reservations(pool, project, expiry_sweep_at)
            .await
            .expect("expire reservation b");
        assert_eq!(expired, 1, "{label}: only reservation b expires");

        let released_before: Vec<ReleasedReservationRow> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("released reservations");
        assert_eq!(released_before.len(), 2);
        assert_eq!(released_before[0].0, key_a);
        assert_eq!(
            (
                released_before[0].1.as_str(),
                released_before[0].2.as_deref(),
                released_before[0].4,
            ),
            ("released", Some("cancelled"), None)
        );
        assert_eq!(released_before[0].3, Some(cancellation_at));
        assert_eq!(released_before[1].0, key_b);
        assert_eq!(
            (
                released_before[1].1.as_str(),
                released_before[1].2.as_deref(),
                released_before[1].4,
            ),
            ("released", Some("expired"), None)
        );
        assert_eq!(released_before[1].3, Some(expiry_sweep_at));

        let record_generic = |at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("generic tx");
                let outcomes = record_run_phase_usage_in_tx(
                    &mut tx,
                    project,
                    task,
                    run,
                    1,
                    &[RunPhaseUsage::new("run_usage", usage, true, true)],
                    at,
                    None,
                )
                .await
                .expect("record generic run phase usage");
                tx.commit().await.expect("commit generic");
                outcomes
            }
        };
        let settle = |key: String, at: OffsetDateTime| {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("settle tx");
                let outcome = settle_model_call_report_in_tx(
                    &mut tx,
                    &ModelCallSettlementReport {
                        reservation_key: key,
                        usage,
                        cost_complete: true,
                        tokens_complete: true,
                        source: None,
                        occurred_at: at,
                        actor: None,
                    },
                )
                .await
                .expect("late settle model call");
                tx.commit().await.expect("commit settlement");
                outcome
            }
        };
        let generic_first_id = if generic_position == "first" {
            let outcomes = record_generic(generic_at).await;
            assert_eq!(outcomes.len(), 1);
            assert!(
                !outcomes[0].replayed,
                "{label}: initial generic spend is new"
            );
            Some(outcomes[0].entry.id)
        } else {
            None
        };
        let first_key = if settle_a_first {
            key_a.clone()
        } else {
            key_b.clone()
        };
        let second_key = if settle_a_first {
            key_b.clone()
        } else {
            key_a.clone()
        };
        let settle_first = settle(first_key.clone(), now + Duration::minutes(33)).await;
        assert_eq!(
            settle_first.replayed,
            generic_position == "first",
            "{label}: generic-first reconciliation replays the existing row once"
        );
        if let Some(generic_id) = generic_first_id {
            assert_eq!(
                settle_first.spend.entry.id, generic_id,
                "{label}: generic-first row is claimed by the first late settlement"
            );
        }
        assert_eq!(settle_first.reservation_status, "released");
        let generic_between_id = if generic_position == "between" {
            let outcomes = record_generic(now + Duration::minutes(34)).await;
            assert_eq!(outcomes.len(), 1);
            assert!(
                outcomes[0].replayed,
                "{label}: generic between deliveries replays existing spend"
            );
            assert_eq!(outcomes[0].entry.id, settle_first.spend.entry.id);
            Some(outcomes[0].entry.id)
        } else {
            None
        };
        let settle_second = settle(second_key.clone(), now + Duration::minutes(35)).await;
        assert!(
            !settle_second.replayed,
            "{label}: second distinct released reservation appends its own row"
        );
        assert_ne!(
            settle_second.spend.entry.id, settle_first.spend.entry.id,
            "{label}: distinct reservations must not share one ledger row"
        );
        assert_eq!(settle_second.reservation_status, "released");

        let generic_after_id = if generic_position == "after" {
            let outcomes = record_generic(now + Duration::minutes(36)).await;
            assert_eq!(outcomes.len(), 1);
            assert!(
                outcomes[0].replayed,
                "{label}: generic after settlements replays existing spend"
            );
            Some(outcomes[0].entry.id)
        } else {
            None
        };
        if let Some(generic_id) = generic_first_id.or(generic_between_id).or(generic_after_id) {
            assert!(
                generic_id == settle_first.spend.entry.id
                    || generic_id == settle_second.spend.entry.id,
                "{label}: generic delivery reconciles to an existing settlement row"
            );
        }

        let states: Vec<ReleasedReservationRow> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("released states after settlement");
        assert_eq!(states.len(), 2);
        for (index, row) in states.iter().enumerate() {
            assert_eq!(row.0, released_before[index].0);
            assert_eq!(row.1, "released");
            assert_eq!(row.2, released_before[index].2);
            assert_eq!(row.3, released_before[index].3);
            assert!(
                row.4.is_some(),
                "{label}: late settlement links its reservation"
            );
        }
        let linked_ids: std::collections::BTreeSet<Uuid> =
            states.iter().filter_map(|row| row.4).collect();
        assert_eq!(
            linked_ids.len(),
            2,
            "{label}: two distinct linked ledger entries"
        );
        let expected_by_key = [
            (first_key.clone(), settle_first.spend.entry.id),
            (second_key.clone(), settle_second.spend.entry.id),
        ]
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
        for row in &states {
            assert_eq!(
                row.4,
                expected_by_key.get(&row.0).copied(),
                "{label}: reservation links its settlement row"
            );
        }

        // Repeated delivery in every position remains idempotent, preserves released state and
        // never adds a third ledger row/event/audit.
        let generic_replay = record_generic(now + Duration::minutes(37)).await;
        assert_eq!(generic_replay.len(), 1);
        assert!(
            generic_replay[0].replayed,
            "{label}: repeated generic delivery"
        );
        let replay_first = settle(first_key.clone(), now + Duration::minutes(38)).await;
        assert!(
            replay_first.replayed,
            "{label}: replay first late settlement"
        );
        assert_eq!(replay_first.spend.entry.id, settle_first.spend.entry.id);
        assert_eq!(replay_first.reservation_status, "released");
        let replay_second = settle(second_key.clone(), now + Duration::minutes(39)).await;
        assert!(
            replay_second.replayed,
            "{label}: replay second late settlement"
        );
        assert_eq!(replay_second.spend.entry.id, settle_second.spend.entry.id);
        assert_eq!(replay_second.reservation_status, "released");

        let states_after: Vec<ReleasedReservationRow> = sqlx::query_as(
            "SELECT reservation_key, status, released_reason, released_at, spend_entry_id \
             FROM budget_reservations WHERE reservation_key IN ($1, $2) \
             ORDER BY reservation_key",
        )
        .bind(&key_a)
        .bind(&key_b)
        .fetch_all(pool)
        .await
        .expect("released states after replay");
        assert_eq!(
            states_after, states,
            "{label}: replay must not alter released reservations"
        );

        let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
            "SELECT cost_micros, tokens_in, tokens_out FROM spend_ledger \
             WHERE run_id = $1 ORDER BY cost_micros, tokens_in, tokens_out, id",
        )
        .bind(run)
        .fetch_all(pool)
        .await
        .expect("late ledger rows");
        assert_eq!(
            rows,
            vec![(60, 40, 20), (60, 40, 20)],
            "{label}: exactly two ledger rows"
        );
        let totals: (i64, i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                    COALESCE(SUM(tokens_in), 0)::bigint, \
                    COALESCE(SUM(tokens_out), 0)::bigint \
             FROM spend_ledger WHERE run_id = $1",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("late aggregate spend");
        assert_eq!(totals, (120, 80, 40), "{label}: aggregate spend");
        let events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM events WHERE run_id = $1 AND type = 'budget.spend_recorded'",
        )
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("late spend events");
        assert_eq!(events, 2, "{label}: two spend events");
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $1",
        )
        .bind(run.to_string())
        .fetch_one(pool)
        .await
        .expect("late spend audits");
        assert_eq!(audits, 2, "{label}: two spend audits");
    }
}

#[tokio::test]
async fn mixed_step_subtotals_settle_with_independent_completeness_and_replay_once() {
    let Some(db) = migrated_test_db_or_skip(
        "mixed_step_subtotals_settle_with_independent_completeness_and_replay_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-model-settle-mixed").await;
    let run = seed_run(pool, task, 1).await;
    let now = fixed_now();
    set_limits(pool, project, Some(1_000), now).await;

    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            Some(run),
            "agent:mixed-steps",
            priced_agent_estimate(),
            now,
        ),
    )
    .await
    .expect("reserve mixed");
    tx.commit().await.expect("commit");

    // Two billed steps observed complementary partial counters: input=140 (100+40), output=20,
    // cost=30. Both output and cost coverage are incomplete, but known subtotals must persist as
    // partial consumption rather than being dropped or marked complete.
    let report = ModelCallSettlementReport {
        reservation_key: "agent:mixed-steps".to_owned(),
        usage: ReportedUsage {
            input_tokens: Some(140),
            output_tokens: Some(20),
            cost_micros: Some(30),
        },
        cost_complete: false,
        tokens_complete: false,
        source: None,
        occurred_at: now + Duration::seconds(1),
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let first = settle_model_call_report_in_tx(&mut tx, &report)
        .await
        .expect("settle mixed report");
    tx.commit().await.expect("commit");
    assert!(!first.replayed);
    assert_eq!(
        (
            first.spend.entry.cost_micros,
            first.spend.entry.tokens_in,
            first.spend.entry.tokens_out,
            first.spend.entry.cost_known,
            first.spend.entry.tokens_known,
        ),
        (30, 140, 20, false, false),
        "known subtotals must persist independently from incomplete coverage flags"
    );
    assert_eq!(first.reservation_status, "consumed");

    let row: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1 AND source = 'run_usage'",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("exact mixed settlement row");
    assert_eq!(row, (30, 140, 20, false, false));
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND run_id = $2 \
         AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("mixed events");
    assert_eq!(events, 1);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $2",
    )
    .bind(project)
    .bind(run.to_string())
    .fetch_one(pool)
    .await
    .expect("mixed audits");
    assert_eq!(audits, 1);

    // Replaying the same partial report is idempotent (no duplicate spend/event/audit).
    let mut tx = pool.begin().await.expect("tx");
    let replay = settle_model_call_report_in_tx(&mut tx, &report)
        .await
        .expect("replay mixed report");
    tx.commit().await.expect("commit");
    assert!(replay.replayed);
    assert_eq!(replay.spend.entry.id, first.spend.entry.id);
    assert_eq!(
        replay.spend.entry.cost_micros, 30,
        "replay must keep one partial cost subtotal"
    );
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM spend_ledger WHERE run_id = $1 AND source = 'run_usage'",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("mixed rows");
    assert_eq!(rows, 1);
    let events_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND run_id = $2 \
         AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("mixed events after replay");
    assert_eq!(events_after, 1);
    let audits_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $2",
    )
    .bind(project)
    .bind(run.to_string())
    .fetch_one(pool)
    .await
    .expect("mixed audits after replay");
    assert_eq!(audits_after, 1);
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("mixed total");
    assert_eq!(total, 30);

    // A conflicting replay attempting to upgrade the partial report to complete is rejected.
    let conflict = ModelCallSettlementReport {
        cost_complete: true,
        tokens_complete: true,
        ..report.clone()
    };
    let mut tx = pool.begin().await.expect("tx");
    let error = settle_model_call_report_in_tx(&mut tx, &conflict)
        .await
        .expect_err("upgrade conflict");
    tx.rollback().await.expect("rollback");
    assert!(matches!(error, BudgetError::IdempotencyConflict(_)));

    // Completeness flags can never claim unknown numeric values are complete.
    let missing_run = seed_run(pool, task, 2).await;
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            Some(missing_run),
            "agent:missing-with-complete-flag",
            priced_agent_estimate(),
            now,
        ),
    )
    .await
    .expect("reserve missing");
    tx.commit().await.expect("commit");
    let missing_report = ModelCallSettlementReport {
        reservation_key: "agent:missing-with-complete-flag".to_owned(),
        usage: ReportedUsage::UNKNOWN,
        cost_complete: true,
        tokens_complete: true,
        source: None,
        occurred_at: now + Duration::seconds(2),
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let missing = settle_model_call_report_in_tx(&mut tx, &missing_report)
        .await
        .expect("settle normalized unknown");
    tx.commit().await.expect("commit");
    assert_eq!(
        (
            missing.spend.entry.cost_micros,
            missing.spend.entry.tokens_in,
            missing.spend.entry.tokens_out,
            missing.spend.entry.cost_known,
            missing.spend.entry.tokens_known,
        ),
        (0, 0, 0, false, false),
        "missing numeric usage must stay unknown even if caller flags said complete"
    );
}

async fn assert_replay_consume_state(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    reservation_key: &str,
) {
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("ledger rows");
    assert_eq!(rows, 1);
    let totals: (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint, \
                COALESCE(SUM(tokens_in), 0)::bigint, \
                COALESCE(SUM(tokens_out), 0)::bigint \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("spend totals");
    assert_eq!(
        totals,
        (30, 140, 20),
        "spend totals must stay unchanged after replay"
    );
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND run_id = $2 \
         AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("spend events");
    assert_eq!(events, 1);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'budget.spend_recorded' AND metadata ->> 'run_id' = $2",
    )
    .bind(project)
    .bind(run.to_string())
    .fetch_one(pool)
    .await
    .expect("spend audits");
    assert_eq!(audits, 1);
    let reservation_status: String =
        sqlx::query_scalar("SELECT status FROM budget_reservations WHERE reservation_key = $1")
            .bind(reservation_key)
            .fetch_one(pool)
            .await
            .expect("reservation status");
    assert_eq!(reservation_status, "consumed");
}

#[tokio::test]
async fn replayed_settlement_still_consumes_active_reservation_without_duplicate_spend() {
    let Some(db) = migrated_test_db_or_skip(
        "replayed_settlement_still_consumes_active_reservation_without_duplicate_spend",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let usage = ReportedUsage {
        input_tokens: Some(140),
        output_tokens: Some(20),
        cost_micros: Some(30),
    };
    // Both cross-path delivery orders must reconcile to one spend row/event/audit with unchanged
    // totals: an identical generic run-phase delivery before or after the model-call reservation
    // settlement. Replaying the second delivery again must stay idempotent and leave the active
    // reservation consumed instead of double-held.
    for model_call_first in [false, true] {
        let order = if model_call_first {
            "reservation-first"
        } else {
            "generic-first"
        };
        let (_owner, project, task) =
            seed_project_task(pool, &format!("s02-replay-consume-{order}")).await;
        let run = seed_run(pool, task, 1).await;
        set_limits(pool, project, Some(1_000), now).await;
        let reservation_key = format!("agent:replay-consume-{order}");

        let mut tx = pool.begin().await.expect("tx");
        reserve_model_call_in_tx(
            &mut tx,
            &reservation_request(
                project,
                task,
                Some(run),
                &reservation_key,
                priced_agent_estimate(),
                now,
            ),
        )
        .await
        .expect("reserve replay-consume");
        tx.commit().await.expect("commit");

        let report = ModelCallSettlementReport {
            reservation_key: reservation_key.clone(),
            usage,
            cost_complete: false,
            tokens_complete: false,
            source: None,
            occurred_at: now + Duration::seconds(2),
            actor: None,
        };
        let record_generic = || {
            let pool = pool.clone();
            async move {
                let mut tx = pool.begin().await.expect("tx");
                let outcomes = record_run_phase_usage_in_tx(
                    &mut tx,
                    project,
                    task,
                    run,
                    1,
                    &[RunPhaseUsage::new("run_usage", usage, false, false)],
                    now + Duration::seconds(1),
                    None,
                )
                .await
                .expect("record generic run phase usage");
                tx.commit().await.expect("commit");
                outcomes
            }
        };
        let settle_model_call = || {
            let pool = pool.clone();
            let report = report.clone();
            async move {
                let mut tx = pool.begin().await.expect("tx");
                let outcome = settle_model_call_report_in_tx(&mut tx, &report)
                    .await
                    .expect("settle model call");
                tx.commit().await.expect("commit");
                outcome
            }
        };

        if model_call_first {
            let first = settle_model_call().await;
            assert!(!first.replayed, "{order}: initial settlement is new spend");
            assert_eq!(first.reservation_status, "consumed");
            assert_replay_consume_state(pool, project, run, &reservation_key).await;

            let replay = record_generic().await;
            assert_eq!(replay.len(), 1);
            assert!(
                replay[0].replayed,
                "{order}: reversed generic delivery must replay existing spend"
            );
            assert_eq!(replay[0].entry.id, first.spend.entry.id);
            assert_replay_consume_state(pool, project, run, &reservation_key).await;

            let second_replay = settle_model_call().await;
            assert!(
                second_replay.replayed,
                "{order}: duplicate settlement replay"
            );
            assert_eq!(second_replay.spend.entry.id, first.spend.entry.id);
        } else {
            let first = record_generic().await;
            assert_eq!(first.len(), 1);
            assert!(!first[0].replayed, "{order}: initial generic spend is new");
            let reservation_state: (String, Option<Uuid>) = sqlx::query_as(
                "SELECT status, spend_entry_id FROM budget_reservations WHERE reservation_key = $1",
            )
            .bind(&reservation_key)
            .fetch_one(pool)
            .await
            .expect("reservation before replay");
            assert_eq!(
                reservation_state,
                ("consumed".to_owned(), Some(first[0].entry.id)),
                "{order}: generic delivery consumes and links the reservation before settlement"
            );

            let replay = settle_model_call().await;
            assert!(replay.replayed, "{order}: replayed settlement");
            assert_eq!(replay.spend.entry.id, first[0].entry.id);
            assert_eq!(replay.reservation_status, "consumed");
            assert_replay_consume_state(pool, project, run, &reservation_key).await;

            let second_replay = record_generic().await;
            assert_eq!(second_replay.len(), 1);
            assert!(
                second_replay[0].replayed,
                "{order}: duplicate generic replay"
            );
            assert_eq!(second_replay[0].entry.id, first[0].entry.id);
        }
        assert_replay_consume_state(pool, project, run, &reservation_key).await;
    }
}

#[tokio::test]
async fn cancellation_and_timeout_release_and_late_usage_is_not_lost() {
    let Some(db) =
        migrated_test_db_or_skip("cancellation_and_timeout_release_and_late_usage_is_not_lost")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-cancel-timeout").await;
    let now = fixed_now();
    set_limits(pool, project, Some(10_000), now).await;

    // Cancellation releases the active reservation idempotently.
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            None,
            "call:cancel",
            priced_agent_estimate(),
            now,
        ),
    )
    .await
    .expect("reserve cancel");
    let cancelled = cancel_model_call_in_tx(&mut tx, "call:cancel", now + Duration::seconds(1))
        .await
        .expect("cancel");
    tx.commit().await.expect("commit");
    assert!(cancelled);
    let mut tx = pool.begin().await.expect("tx");
    assert!(
        !cancel_model_call_in_tx(&mut tx, "call:cancel", now + Duration::seconds(2))
            .await
            .expect("cancel replay")
    );
    tx.commit().await.expect("commit");
    let row = sqlx::query(
        "SELECT status, released_reason FROM budget_reservations WHERE reservation_key = 'call:cancel'",
    )
    .fetch_one(pool)
    .await
    .expect("cancelled row");
    assert_eq!(row.get::<String, _>("status"), "released");
    assert_eq!(
        row.get::<Option<String>, _>("released_reason").as_deref(),
        Some("cancelled")
    );

    // Timeout/expiry releases after TTL; late actual usage is still recorded exactly once.
    let run = seed_run(pool, task, 1).await;
    let mut request = reservation_request(
        project,
        task,
        Some(run),
        "call:timeout",
        priced_agent_estimate(),
        now,
    );
    request.ttl = Duration::seconds(60);
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(&mut tx, &request)
        .await
        .expect("reserve timeout");
    tx.commit().await.expect("commit");
    // Still active before timeout; expired after timeout sweep.
    let released = release_expired_reservations(pool, project, now + Duration::seconds(61))
        .await
        .expect("expire");
    assert_eq!(released, 1);
    let row = sqlx::query(
        "SELECT status, released_reason FROM budget_reservations WHERE reservation_key = 'call:timeout'",
    )
    .fetch_one(pool)
    .await
    .expect("expired row");
    assert_eq!(row.get::<String, _>("status"), "released");
    assert_eq!(
        row.get::<Option<String>, _>("released_reason").as_deref(),
        Some("expired")
    );
    let settle = ModelCallSettlementRequest {
        reservation_key: "call:timeout".to_owned(),
        usage: ReportedUsage::known(40, 20, 60),
        source: None,
        occurred_at: now + Duration::seconds(65),
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let late = settle_model_call_in_tx(&mut tx, &settle)
        .await
        .expect("late settle");
    tx.commit().await.expect("commit");
    assert!(!late.replayed);
    assert_eq!(late.spend.entry.cost_micros, 60);
    let mut tx = pool.begin().await.expect("tx");
    let late_replay = settle_model_call_in_tx(&mut tx, &settle)
        .await
        .expect("late replay");
    tx.commit().await.expect("commit");
    assert!(late_replay.replayed);
    let ledger_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM spend_ledger WHERE project_id = $1 AND run_id = $2",
    )
    .bind(project)
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("ledger rows");
    assert_eq!(ledger_rows, 1);
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("total");
    assert_eq!(total, 60);

    // Cancelling a task releases its active reservations too.
    let task2 = seed_task(pool, project, "Cancel task reservation").await;
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task2,
            None,
            "call:task-cancel",
            priced_agent_estimate(),
            now,
        ),
    )
    .await
    .expect("reserve task cancel");
    tx.commit().await.expect("commit");
    let queue = QueueService::new(pool.clone());
    queue
        .cancel_task(&CancelTaskRequest {
            task_id: task2,
            expected_revision: None,
            reason: Some("stop".to_owned()),
            actor: QueueActor::System,
            now: now + Duration::seconds(2),
        })
        .await
        .expect("cancel task");
    let row = sqlx::query(
        "SELECT status, released_reason FROM budget_reservations WHERE reservation_key = 'call:task-cancel'",
    )
    .fetch_one(pool)
    .await
    .expect("task cancel reservation");
    assert_eq!(row.get::<String, _>("status"), "released");
    assert_eq!(
        row.get::<Option<String>, _>("released_reason").as_deref(),
        Some("cancelled")
    );
}

#[tokio::test]
async fn missing_usage_is_unknown_and_explicit_zero_is_known() {
    let Some(db) =
        migrated_test_db_or_skip("missing_usage_is_unknown_and_explicit_zero_is_known").await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task_a) = seed_project_task(pool, "s02-missing-zero").await;
    let task_b = seed_task(pool, project, "Zero price task").await;
    let run_a = seed_run(pool, task_a, 1).await;
    let run_b = seed_run(pool, task_b, 1).await;
    let now = fixed_now();
    set_limits(pool, project, Some(10_000), now).await;

    // Unknown estimate price is stored as cost_known=false, not fabricated zero.
    let unknown_estimate =
        estimate_model_call(ModelCallPhase::Agent, TokenEstimate::new(40, 20), None);
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task_a,
            Some(run_a),
            "agent:unknown",
            unknown_estimate,
            now,
        ),
    )
    .await
    .expect("reserve unknown");
    tx.commit().await.expect("commit");
    let reservation = sqlx::query(
        "SELECT cost_known, tokens_known, cost_micros FROM budget_reservations WHERE reservation_key = 'agent:unknown'",
    )
    .fetch_one(pool)
    .await
    .expect("reservation");
    assert!(!reservation.get::<bool, _>("cost_known"));
    assert!(reservation.get::<bool, _>("tokens_known"));
    assert_eq!(reservation.get::<i64, _>("cost_micros"), 0);

    // Missing actual usage still consumes reservation and records honest unknown row.
    let unknown_settle = ModelCallSettlementRequest {
        reservation_key: "agent:unknown".to_owned(),
        usage: ReportedUsage::UNKNOWN,
        source: None,
        occurred_at: now + Duration::seconds(1),
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let first_unknown = settle_model_call_in_tx(&mut tx, &unknown_settle)
        .await
        .expect("settle missing");
    tx.commit().await.expect("commit");
    assert!(!first_unknown.replayed);
    let row = sqlx::query(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run_a)
    .fetch_one(pool)
    .await
    .expect("unknown ledger");
    assert_eq!(row.get::<i64, _>("cost_micros"), 0);
    assert_eq!(row.get::<i64, _>("tokens_in"), 0);
    assert_eq!(row.get::<i64, _>("tokens_out"), 0);
    assert!(!row.get::<bool, _>("cost_known"));
    assert!(!row.get::<bool, _>("tokens_known"));
    // Repeated delivery of the unknown-usage settlement is idempotent and preserves the exact
    // row, unknown flags, and single event/audit without double counting.
    let mut tx = pool.begin().await.expect("tx");
    let replay_unknown = settle_model_call_in_tx(&mut tx, &unknown_settle)
        .await
        .expect("replay missing");
    tx.commit().await.expect("commit");
    assert!(replay_unknown.replayed);
    assert_eq!(replay_unknown.spend.entry.id, first_unknown.spend.entry.id);
    let unknown_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
            .bind(run_a)
            .fetch_one(pool)
            .await
            .expect("unknown ledger rows");
    assert_eq!(unknown_rows, 1);
    let unknown_row: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run_a)
    .fetch_one(pool)
    .await
    .expect("replayed unknown ledger row");
    assert_eq!(
        unknown_row,
        (0, 0, 0, false, false),
        "repeated unknown-usage delivery must keep cost_known=false and tokens_known=false"
    );
    let unknown_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND run_id = $2 \
         AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .bind(run_a)
    .fetch_one(pool)
    .await
    .expect("unknown events");
    assert_eq!(unknown_events, 1);
    let unknown_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'budget.spend_recorded' \
         AND metadata ->> 'run_id' = $2",
    )
    .bind(project)
    .bind(run_a.to_string())
    .fetch_one(pool)
    .await
    .expect("unknown audits");
    assert_eq!(unknown_audits, 1);

    // Explicit free price is known zero on reservation and ledger, including explicit 0 usage.
    let free_estimate = estimate_model_call(
        ModelCallPhase::Agent,
        TokenEstimate::new(40, 20),
        Some(ModelPrice::FREE),
    );
    assert_eq!(free_estimate.cost_micros, Some(0));
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task_b,
            Some(run_b),
            "agent:free",
            free_estimate,
            now,
        ),
    )
    .await
    .expect("reserve free");
    tx.commit().await.expect("commit");
    let reservation = sqlx::query(
        "SELECT cost_known, tokens_known, cost_micros FROM budget_reservations WHERE reservation_key = 'agent:free'",
    )
    .fetch_one(pool)
    .await
    .expect("free reservation");
    assert!(reservation.get::<bool, _>("cost_known"));
    assert!(reservation.get::<bool, _>("tokens_known"));
    assert_eq!(reservation.get::<i64, _>("cost_micros"), 0);
    let free_settle = ModelCallSettlementRequest {
        reservation_key: "agent:free".to_owned(),
        usage: ReportedUsage::known(0, 0, 0),
        source: None,
        occurred_at: now + Duration::seconds(2),
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let first_free = settle_model_call_in_tx(&mut tx, &free_settle)
        .await
        .expect("settle free");
    tx.commit().await.expect("commit");
    assert!(!first_free.replayed);
    let row = sqlx::query(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run_b)
    .fetch_one(pool)
    .await
    .expect("zero ledger");
    assert_eq!(row.get::<i64, _>("cost_micros"), 0);
    assert_eq!(row.get::<i64, _>("tokens_in"), 0);
    assert_eq!(row.get::<i64, _>("tokens_out"), 0);
    assert!(row.get::<bool, _>("cost_known"));
    assert!(row.get::<bool, _>("tokens_known"));
    // Repeated delivery of an explicit free/zero settlement preserves known-zero flags and does
    // not duplicate the ledger row/event/audit.
    let mut tx = pool.begin().await.expect("tx");
    let replay_free = settle_model_call_in_tx(&mut tx, &free_settle)
        .await
        .expect("replay free");
    tx.commit().await.expect("commit");
    assert!(replay_free.replayed);
    assert_eq!(replay_free.spend.entry.id, first_free.spend.entry.id);
    let free_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
        .bind(run_b)
        .fetch_one(pool)
        .await
        .expect("free ledger rows");
    assert_eq!(free_rows, 1);
    let free_row: (i64, i64, i64, bool, bool) = sqlx::query_as(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run_b)
    .fetch_one(pool)
    .await
    .expect("replayed free ledger row");
    assert_eq!(
        free_row,
        (0, 0, 0, true, true),
        "repeated zero-cost delivery must keep cost_known=true and tokens_known=true"
    );
    let free_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND run_id = $2 \
         AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .bind(run_b)
    .fetch_one(pool)
    .await
    .expect("free events");
    assert_eq!(free_events, 1);
    let free_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'budget.spend_recorded' \
         AND metadata ->> 'run_id' = $2",
    )
    .bind(project)
    .bind(run_b.to_string())
    .fetch_one(pool)
    .await
    .expect("free audits");
    assert_eq!(free_audits, 1);
}

#[tokio::test]
async fn hub_budget_status_shows_remaining_and_wait_reason_and_auth() {
    let Some(db) =
        migrated_test_db_or_skip("hub_budget_status_shows_remaining_and_wait_reason_and_auth")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let app = TestApp::new(&db);
    let (_owner, project, task) = seed_project_task(pool, "s02-status").await;
    let now = fixed_now();
    // Use API-configured limits so remaining is visible.
    let manager = seed_account(pool, "manager@s02-status.test", "member").await;
    p3_04_support::add_membership(pool, project, manager, "manager", manager).await;
    set_limits(pool, project, Some(100), now).await;

    // Spend 110 via ledger and make task wait for budget.
    let run = seed_run(pool, task, 1).await;
    let mut tx = pool.begin().await.expect("tx");
    atrium_server::budgets::record_run_spend_in_tx(
        &mut tx,
        atrium_server::budgets::RunSpendRecord {
            project_id: project,
            task_id: task,
            run_id: run,
            attempt: 1,
            usage: Some(atrium_contracts::common::TokenUsage {
                input_tokens: 10,
                output_tokens: 5,
                cost_micros: 110,
            }),
            occurred_at: now,
            source: None,
            actor: None,
        },
    )
    .await
    .expect("spend");
    tx.commit().await.expect("commit");
    let task_wait = seed_task(pool, project, "Waiting task").await;
    let gate = BudgetGateService::new(pool.clone());
    let outcome = gate
        .evaluate_gate(&GateRequest::new(project, now + Duration::seconds(1)).with_task(task_wait))
        .await
        .expect("gate wait");
    assert_eq!(outcome.decision(), CoreDecision::Wait);

    let status = BudgetStatusService::new(pool.clone())
        .status(project, None, now + Duration::seconds(2))
        .await
        .expect("status");
    assert_eq!(status.decision, WireDecision::Wait);
    assert_eq!(status.project_limit_micros, Some(100));
    assert_eq!(status.project_remaining_micros, Some(0));
    assert_eq!(status.daily_remaining_micros, Some(0));
    assert_eq!(status.waits.len(), 1);
    assert_eq!(status.waits[0].task_id.as_uuid(), task_wait);
    assert_eq!(status.waits[0].reason_code, "project_budget_exceeded");

    // HTTP read endpoint: manager can read, outsider gets 404, no extra fields accepted.
    let manager_session = login(&app, "manager@s02-status.test").await;
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/budgets/status"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["project_remaining_micros"], 0);
    // The HTTP endpoint uses the server clock; the seeded spend is on the fixed test day, so
    // today's daily bucket is untouched while the project lifetime cap remains exhausted.
    assert_eq!(response.body["daily_limit_micros"], 100);
    assert_eq!(response.body["daily_remaining_micros"], 100);
    assert_eq!(
        response.body["waits"][0]["reason_code"],
        "project_budget_exceeded"
    );
    let bad_query = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/budgets/status?unknown=1"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(bad_query.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn partial_budget_increase_keeps_run_unaffordable_and_hub_wait_visible_until_sufficient() {
    let Some(db) = migrated_test_db_or_skip(
        "partial_budget_increase_keeps_run_unaffordable_and_hub_wait_visible_until_sufficient",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-partial-raise").await;
    let manager = seed_account(pool, "manager@s02-partial-raise.test", "member").await;
    p3_04_support::add_membership(pool, project, manager, "manager", manager).await;
    let now = fixed_now();
    // Run estimate = agent (40+20) + reviewer (20+10) = 90 micros at 1 micro/token.
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(70), now).await;
    let _worker = seed_worker_at(pool, "s02-partial-raise-worker", now).await;

    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("initial tick");
    let wait_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM budget_waits WHERE project_id = $1 AND task_id = $2 \
         AND cleared_at IS NULL",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("initial wait row");
    let initial_reason: String =
        sqlx::query_scalar("SELECT reason_code FROM budget_waits WHERE id = $1")
            .bind(wait_id)
            .fetch_one(pool)
            .await
            .expect("initial wait reason");
    assert_eq!(initial_reason, "project_budget_exceeded");
    let run_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("commands");
    assert_eq!(run_commands, 0);
    let reservations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_reservations WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("reservations");
    assert_eq!(reservations, 0);

    let status = BudgetStatusService::new(pool.clone())
        .status(project, Some(task), now + Duration::seconds(1))
        .await
        .expect("initial status");
    assert_eq!(status.project_limit_micros, Some(70));
    assert_eq!(status.project_remaining_micros, Some(70));
    assert_eq!(status.waits.len(), 1);
    assert_eq!(status.waits[0].task_id.as_uuid(), task);
    assert_eq!(status.waits[0].reason_code, "project_budget_exceeded");

    // Partial increase 70 -> 80 is still below the 90 whole-run estimate. The wait must remain
    // open with its reason visible instead of being cleared by zero-candidate reconciliation.
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(80), None),
                daily_limit: BudgetLimit::new(Some(80), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            now + Duration::seconds(2),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("partial raise");
    let open_wait: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, reason_code FROM budget_waits WHERE project_id = $1 AND task_id = $2 \
         AND cleared_at IS NULL",
    )
    .bind(project)
    .bind(task)
    .fetch_optional(pool)
    .await
    .expect("open wait after partial raise");
    assert_eq!(
        open_wait,
        Some((wait_id, "project_budget_exceeded".to_owned())),
        "partial increase must leave the wait open with the original reason"
    );
    let reservations_after_partial: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_reservations WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("reservations after partial");
    assert_eq!(reservations_after_partial, 0);
    let run_commands_after_partial: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("commands after partial");
    assert_eq!(run_commands_after_partial, 0);

    let status = BudgetStatusService::new(pool.clone())
        .status(project, Some(task), now + Duration::seconds(3))
        .await
        .expect("partial status");
    assert_eq!(status.project_limit_micros, Some(80));
    assert_eq!(status.project_remaining_micros, Some(80));
    assert_eq!(status.waits.len(), 1);
    assert_eq!(status.waits[0].task_id.as_uuid(), task);
    assert_eq!(status.waits[0].reason_code, "project_budget_exceeded");

    // The Hub HTTP status endpoint exposes the same wait reason while still unaffordable.
    let session = login(&app, "manager@s02-partial-raise.test").await;
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/budgets/status?task_id={task}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["project_limit_micros"], 80);
    assert_eq!(response.body["project_remaining_micros"], 80);
    assert_eq!(response.body["waits"][0]["task_id"], task.to_string());
    assert_eq!(
        response.body["waits"][0]["reason_code"],
        "project_budget_exceeded"
    );

    // Another supervisor tick while still unaffordable must not admit or clear the wait.
    SupervisorService::new(pool.clone())
        .tick(now + Duration::seconds(4))
        .await
        .expect("partial tick");
    let still_open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_waits WHERE id = $1 AND cleared_at IS NULL",
    )
    .bind(wait_id)
    .fetch_one(pool)
    .await
    .expect("still open");
    assert_eq!(still_open, 1);
    let run_commands_still: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("commands still");
    assert_eq!(run_commands_still, 0);

    // Sufficient capacity (90 covers the whole-run estimate exactly) clears the wait reason and
    // allows the supervisor to reserve capacity and queue the run.
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(90), None),
                daily_limit: BudgetLimit::new(Some(90), None),
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            now + Duration::seconds(5),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("sufficient raise");
    let wait_cleared_at: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT cleared_at FROM budget_waits WHERE id = $1")
            .bind(wait_id)
            .fetch_one(pool)
            .await
            .expect("cleared wait");
    assert!(
        wait_cleared_at.is_some(),
        "sufficient capacity must clear the open wait"
    );
    let cleared_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.wait_cleared'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("cleared events");
    assert_eq!(cleared_events, 1);
    let cleared_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'budget.wait_cleared'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("cleared audits");
    assert_eq!(cleared_audits, 1);

    let status = BudgetStatusService::new(pool.clone())
        .status(project, Some(task), now + Duration::seconds(6))
        .await
        .expect("sufficient status");
    assert_eq!(status.project_limit_micros, Some(90));
    assert_eq!(status.project_remaining_micros, Some(90));
    assert!(
        status.waits.is_empty(),
        "sufficient capacity must clear the Hub wait reason"
    );

    SupervisorService::new(pool.clone())
        .tick(now + Duration::seconds(7))
        .await
        .expect("sufficient tick");
    let reserved_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND status = 'active'",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("active reservation total");
    assert_eq!(reserved_total, 90);
    let reservation_phase: String = sqlx::query_scalar(
        "SELECT phase FROM budget_reservations WHERE project_id = $1 AND task_id = $2 \
         AND status = 'active'",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation phase");
    assert_eq!(reservation_phase, "run");
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("queued run command");
    assert_eq!(queued, 1);
}

#[tokio::test]
async fn cancellation_after_reported_usage_preserves_spend_and_never_double_counts() {
    let Some(db) = migrated_test_db_or_skip(
        "cancellation_after_reported_usage_preserves_spend_and_never_double_counts",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task(pool, "s02-cancel-after-usage").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-cancel-after-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(now).await.expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(approved_result_with_ai_usage(60, 30)),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(3)),
        now: now + Duration::seconds(4),
    };
    let completed = queue
        .complete_command(&request, app.state.worker_completion_hook())
        .await
        .expect("complete run with usage");
    assert!(!completed.replayed);
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let reservation_status: String = sqlx::query_scalar(
        "SELECT status FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation status");
    assert_eq!(reservation_status, "consumed");

    // Human cancellation after usage was reported must preserve recorded spend and never convert
    // the consumed reservation back to a release/refund or double count on result replay.
    queue
        .cancel_task(&CancelTaskRequest {
            task_id: task,
            expected_revision: None,
            reason: Some("stop after usage".to_owned()),
            actor: QueueActor::User(owner),
            now: now + Duration::seconds(5),
        })
        .await
        .expect("cancel task after usage");
    let task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("task status");
    assert_eq!(task_status, "cancelled");
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let reservation_after: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation after cancel");
    assert_eq!(reservation_after.0, "consumed");

    let replay = queue
        .complete_command(&request, app.state.worker_completion_hook())
        .await
        .expect("duplicate completion replay");
    assert!(replay.replayed);
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend events");
    assert_eq!(events, 2);
}

#[tokio::test]
async fn explicit_zero_partial_phase_usage_settles_once_with_incomplete_flags() {
    let Some(db) = migrated_test_db_or_skip(
        "explicit_zero_partial_phase_usage_settles_once_with_incomplete_flags",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-explicit-zero-partial").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-explicit-zero-worker", now).await;

    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");

    // Agent reports an explicit-zero known subtotal but marks both counters incomplete because a
    // later completed step was unreported; reviewer reports complete explicit-zero cost. Known
    // numeric subtotals and completeness flags must survive settlement independently and replay
    // must not duplicate spend.
    let mut result = approved_result_with_ai_usage(0, 0);
    result["agent"]["stats"]["ai_usage"]["agent"] = json!({
        "input_tokens": 0,
        "output_tokens": 0,
        "cost_micros": 0,
        "cost_known": false,
        "tokens_known": false
    });
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(result),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(3)),
        now: now + Duration::seconds(4),
    };
    let completed = queue
        .complete_command(&request, app.state.worker_completion_hook())
        .await
        .expect("complete explicit-zero partial usage");
    assert!(!completed.replayed);
    let ledger_rows = || async {
        sqlx::query_as::<_, (String, i64, i64, i64, bool, bool)>(
            "SELECT source, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
             FROM spend_ledger WHERE project_id = $1 ORDER BY source",
        )
        .bind(project)
        .fetch_all(pool)
        .await
        .expect("ledger rows")
    };
    let expected = vec![
        ("reviewer_usage".to_owned(), 0, 20, 10, true, true),
        ("run_usage".to_owned(), 0, 0, 0, false, false),
    ];
    assert_eq!(
        ledger_rows().await,
        expected,
        "known explicit-zero subtotals must persist with their independent incomplete flags"
    );
    assert_eq!(spend_summary(pool, project).await, (2, 0));
    let reservation_status: String = sqlx::query_scalar(
        "SELECT status FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation status");
    assert_eq!(reservation_status, "consumed");
    for _ in 0..2 {
        let replay = queue
            .complete_command(&request, app.state.worker_completion_hook())
            .await
            .expect("duplicate explicit-zero partial usage replay");
        assert!(replay.replayed);
        assert_eq!(ledger_rows().await, expected);
        assert_eq!(spend_summary(pool, project).await, (2, 0));
    }
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend events");
    assert_eq!(events, 2);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend audits");
    assert_eq!(audits, 2);
}

async fn assert_known_run_usage(
    app: &TestApp,
    viewer: &p3_04_support::Session,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    [input, output, cost]: [u64; 3],
) {
    p3_04_support::assert_run_usage(
        app,
        viewer,
        project,
        task,
        run,
        &json!({"input_tokens":input, "output_tokens":output, "cost_micros":cost}),
        &json!({"input_tokens":"known", "output_tokens":"known", "cost_micros":"known"}),
    )
    .await;
    let unchanged: bool = sqlx::query_scalar(
        "SELECT tokens_in IS NULL AND tokens_out IS NULL AND cost_usd IS NULL FROM runs WHERE id=$1"
    ).bind(run).fetch_one(&app.pool).await.unwrap();
    assert!(unchanged, "ledger fallback must be read only");
}

#[tokio::test]
async fn legacy_lease_late_usage_before_sweep() {
    let Some(db) = migrated_test_db_or_skip("legacy_lease_late_usage_before_sweep").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-late-lease").await;
    let viewer = p3_04_support::usage_viewer(&app, project, "before-sweep").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-late-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(now).await.expect("supervisor tick");
    let queue = QueueService::with_config(
        pool.clone(),
        atrium_server::queue::QueueConfig {
            lease_ttl: Duration::seconds(173),
            ..Default::default()
        },
    );
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let run_id = claimed.run.as_ref().expect("run").id;

    let expired_at = claimed.lease_expires_at;
    sqlx::query("UPDATE worker_commands SET lease_expires_at=$2 WHERE id=$1")
        .bind(claimed.command.id)
        .bind(now + Duration::minutes(90))
        .execute(pool)
        .await
        .unwrap();
    // A longer configured TTL must also be honored beyond the protocol default.
    queue
        .append_worker_events(&atrium_server::queue::AppendWorkerEventsRequest {
            command_id: claimed.command.id,
            worker_id: worker,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            events: vec![atrium_server::queue::WorkerEventInput {
                worker_seq: 1,
                event_type: "run.started".into(),
                occurred_at: now + Duration::seconds(2),
                payload: json!({}),
            }],
            now: expired_at - Duration::milliseconds(1),
        })
        .await
        .expect("valid until configured expiry");
    let reservation_end = expired_at + Duration::seconds(1);
    sqlx::query("UPDATE budget_reservations SET expires_at=$2 WHERE run_id=$1 AND phase='run'")
        .bind(run_id)
        .bind(reservation_end)
        .execute(pool)
        .await
        .unwrap();
    let renewal = atrium_server::queue::RenewLeaseRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        extend_ms: None,
        now: expired_at,
    };
    assert!(matches!(
        queue
            .renew_lease_with_phase(&renewal, Some("reviewer"))
            .await,
        Err(QueueError::LeaseLost)
    ));
    let unchanged: bool = sqlx::query_scalar(
        "SELECT status='active' AND expires_at=$2 FROM budget_reservations WHERE run_id=$1 AND phase='run'",
    )
    .bind(run_id)
    .bind(reservation_end)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(unchanged);
    let late_request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(approved_result_with_ai_usage(60, 30)),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(expired_at),
        now: expired_at,
    };
    assert_no_spend_without_lease_proof(&queue, &app, pool, project, &late_request).await;
    let late_error = queue
        .complete_command(&late_request, app.state.worker_completion_hook())
        .await
        .expect_err("late result still loses the lease");
    assert!(
        matches!(late_error, QueueError::LeaseLost),
        "{late_error:?}"
    );
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let active: bool = sqlx::query_scalar(
        "SELECT status='running' AND result IS NULL FROM worker_commands WHERE id=$1",
    )
    .bind(claimed.command.id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(active);
    assert_known_run_usage(&app, &viewer, project, task, run_id, [60, 30, 90]).await;
    let recovered = queue.recover_expired(expired_at).await.unwrap();
    assert_eq!(recovered.recovered_commands[0].run_id, Some(run_id));
    let receipt = async || {
        sqlx::query_scalar::<_, serde_json::Value>("SELECT result FROM worker_commands WHERE id=$1")
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .unwrap()
    };
    let original = receipt().await;
    assert_eq!(original["failure_reason"], "lease_lost");
    assert_known_run_usage(&app, &viewer, project, task, run_id, [60, 30, 90]).await;
    assert!(matches!(
        queue
            .complete_command(&late_request, app.state.worker_completion_hook())
            .await,
        Err(QueueError::LeaseLost)
    ));
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    assert_known_run_usage(&app, &viewer, project, task, run_id, [60, 30, 90]).await;
    assert_eq!(receipt().await, original);
    assert_run_ledger_counts(pool, run_id, 2, 90, "before sweep", "replay").await;
}

#[tokio::test]
async fn lease_expiry_with_late_and_duplicate_delivery_settles_usage_once() {
    let Some(db) = migrated_test_db_or_skip(
        "lease_expiry_with_late_and_duplicate_delivery_settles_usage_once",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-late-lease").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-late-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(now).await.expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let run_id = claimed.run.as_ref().expect("run").id;

    // Lease expiry recovers the command and releases the run reservation as expired.
    let expired_at = now + Duration::seconds(122);
    let recovered = queue.recover_expired(expired_at).await.expect("recover");
    assert_eq!(recovered.recovered_commands.len(), 1);
    let reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND run_id = $3",
    )
    .bind(project)
    .bind(task)
    .bind(run_id)
    .fetch_one(pool)
    .await
    .expect("expired run reservation");
    assert_eq!(reservation.0, "released");
    assert_eq!(reservation.1.as_deref(), Some("expired"));
    // The replacement run_task command enqueued by recovery carries its own active reservation.
    let replacement: (String, Option<Uuid>) = sqlx::query_as(
        "SELECT status, run_id FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'active' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("replacement reservation");
    assert_eq!(replacement.0, "active");
    assert_eq!(replacement.1, None);

    let late_result = json!({
        "summary": "late worker result",
        "agent": {
            "stats": {
                "ai_usage": {
                    "agent": {
                        "input_tokens": 40,
                        "output_tokens": 20,
                        "cost_micros": 60,
                        "cost_known": true,
                        "tokens_known": true
                    },
                    "reviewer": {
                        "input_tokens": 20,
                        "output_tokens": 10,
                        "cost_micros": 30,
                        "cost_known": true,
                        "tokens_known": true
                    }
                }
            }
        }
    });
    let late_request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(late_result.clone()),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(expired_at),
        now: expired_at,
    };
    assert_no_spend_without_lease_proof(&queue, &app, pool, project, &late_request).await;
    let late_error = queue
        .complete_command(&late_request, app.state.worker_completion_hook())
        .await
        .expect_err("late result still loses the lease");
    assert!(
        matches!(late_error, QueueError::LeaseLost),
        "{late_error:?}"
    );
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let sources: Vec<String> =
        sqlx::query_scalar("SELECT source FROM spend_ledger WHERE run_id = $1 ORDER BY source")
            .bind(run_id)
            .fetch_all(pool)
            .await
            .expect("late sources");
    assert_eq!(sources, vec!["reviewer_usage", "run_usage"]);

    // Duplicate delivery replays idempotently (lease still lost, no double count/event/audit).
    let duplicate_error = queue
        .complete_command(&late_request, app.state.worker_completion_hook())
        .await
        .expect_err("duplicate late result");
    assert!(matches!(duplicate_error, QueueError::LeaseLost));
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend events");
    assert_eq!(events, 2);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend audits");
    assert_eq!(audits, 2);

    // A conflicting late payload for the same run/attempt/source is rejected, not double counted.
    let mut conflict = late_request.clone();
    conflict.result = Some(json!({
        "summary": "late conflicting result",
        "agent": {
            "stats": {
                "ai_usage": {
                    "agent": {
                        "input_tokens": 40,
                        "output_tokens": 20,
                        "cost_micros": 999,
                        "cost_known": true,
                        "tokens_known": true
                    }
                }
            }
        }
    }));
    let conflict_error = queue
        .complete_command(&conflict, app.state.worker_completion_hook())
        .await
        .expect_err("conflicting late usage");
    assert!(
        matches!(conflict_error, QueueError::IdempotencyConflict(_)),
        "{conflict_error:?}"
    );
    assert_eq!(spend_summary(pool, project).await, (2, 90));
}

#[tokio::test]
async fn cancellation_after_agent_and_reviewer_preserves_usage_once_on_duplicate_delivery() {
    let Some(db) = migrated_test_db_or_skip(
        "cancellation_after_agent_and_reviewer_preserves_usage_once_on_duplicate_delivery",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task(pool, "s02-cancel-reviewer-usage").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-cancel-reviewer-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(now).await.expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let run_id = claimed.run.as_ref().expect("run").id;

    // Human cancellation while the worker has already executed agent and reviewer phases:
    // the command terminates as cancelled, clears the lease hash, and keeps no stored result.
    queue
        .cancel_task(&CancelTaskRequest {
            task_id: task,
            expected_revision: None,
            reason: Some("stop after agent and reviewer executed".to_owned()),
            actor: QueueActor::User(owner),
            now: now + Duration::seconds(2),
        })
        .await
        .expect("cancel task after both phases");
    let cancelled_command: (String, Option<serde_json::Value>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .expect("cancelled command");
    assert_eq!(cancelled_command.0, "cancelled");
    assert!(
        cancelled_command.1.is_none(),
        "cancelled command starts without a stored result"
    );
    assert_eq!(spend_summary(pool, project).await, (0, 0));

    // Late cancelled-result delivery still carries both phases' actual usage; it is rejected as
    // lease-lost but settled once into the ledger (never lost, never double counted).
    let late_request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Cancelled,
        result: Some(approved_result_with_ai_usage(60, 30)),
        error: Some(json!({
            "code": "cancelled",
            "classification": "infrastructure",
            "retryable": false,
            "message": "Command was cancelled by the server."
        })),
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(3)),
        now: now + Duration::seconds(4),
    };
    assert_no_spend_without_lease_proof(&queue, &app, pool, project, &late_request).await;
    let late_error = queue
        .complete_command(&late_request, app.state.worker_completion_hook())
        .await
        .expect_err("late cancelled result still loses the lease");
    assert!(
        matches!(late_error, QueueError::LeaseLost),
        "{late_error:?}"
    );
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let sources: Vec<String> =
        sqlx::query_scalar("SELECT source FROM spend_ledger WHERE run_id = $1 ORDER BY source")
            .bind(run_id)
            .fetch_all(pool)
            .await
            .expect("late sources");
    assert_eq!(sources, vec!["reviewer_usage", "run_usage"]);
    let reservation_after: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation after cancellation");
    assert_eq!(reservation_after.0, "released");
    assert_eq!(reservation_after.1.as_deref(), Some("cancelled"));

    // Duplicate delivery is idempotent: same two ledger rows, events and audits once only.
    let duplicate_error = queue
        .complete_command(&late_request, app.state.worker_completion_hook())
        .await
        .expect_err("duplicate late cancelled result");
    assert!(matches!(duplicate_error, QueueError::LeaseLost));
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend events");
    assert_eq!(events, 2);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend audits");
    assert_eq!(audits, 2);

    // A conflicting payload for the same run/attempt/source is rejected, never double counted.
    let mut conflict = late_request.clone();
    conflict.result = Some(approved_result_with_ai_usage(60, 999));
    conflict.now = now + Duration::seconds(5);
    let conflict_error = queue
        .complete_command(&conflict, app.state.worker_completion_hook())
        .await
        .expect_err("conflicting late usage");
    assert!(
        matches!(conflict_error, QueueError::IdempotencyConflict(_)),
        "{conflict_error:?}"
    );
    assert_eq!(spend_summary(pool, project).await, (2, 90));
}

#[tokio::test]
async fn requeue_rechecks_pricing_and_preserves_known_zero() {
    let Some(db) = migrated_test_db_or_skip("s02_requeue_prices").await else {
        return;
    };
    let pool = db.pool();
    let (_, project, task) = seed_project_task(pool, "requeue-prices").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    sqlx::query("UPDATE projects SET settings=settings #- '{ai_budget,pricing}' WHERE id=$1")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    let queue = QueueService::new(pool.clone());
    let request = QueueTaskRequest {
        task_id: task,
        expected_revision: None,
        payload: None,
        priority: None,
        actor: QueueActor::System,
        now,
    };
    let command = queue.queue_task(&request).await.unwrap().command.id;
    sqlx::query(
        "UPDATE projects SET settings=jsonb_set(settings,'{ai_budget,pricing}',$2) WHERE id=$1",
    )
    .bind(project)
    .bind(json!({"input_micros_per_million_tokens":0,"output_micros_per_million_tokens":0}))
    .execute(pool)
    .await
    .unwrap();
    for _ in 0..2 {
        let replay = queue.queue_task(&request).await.unwrap();
        assert!(replay.replayed);
        assert_eq!(replay.command.id, command);
    }
    let state: Vec<(String, bool, i64, i64)> = sqlx::query_as(
        "SELECT status,cost_known,cost_micros,tokens FROM budget_reservations
         WHERE task_id=$1 ORDER BY status",
    )
    .bind(task)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        state,
        [
            ("active".to_owned(), true, 0, 90),
            ("released".to_owned(), false, 0, 90)
        ]
    );
    set_limits(pool, project, Some(89), now).await;
    configure_priced_ai_budget(pool, project).await;
    assert!(matches!(
        queue.queue_task(&request).await,
        Err(QueueError::BudgetUnavailable(_))
    ));
    let denied: bool = sqlx::query_scalar(
        "SELECT c.status='cancelled' AND t.status='ready' AND t.attempts_used=0
         AND EXISTS(SELECT FROM budget_waits WHERE task_id=t.id AND cleared_at IS NULL)
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1",
    )
    .bind(command)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(denied);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_separate_call_cannot_clear_a_whole_run_budget_wait() {
    let Some(db) = migrated_test_db_or_skip("s02_distinct_call").await else {
        return;
    };
    let pool = db.pool();
    let (_, project, task) = seed_project_task(pool, "distinct-call").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(90), now).await;
    let mut tx = pool.begin().await.unwrap();
    let separate = GateRequest::new(project, now)
        .with_task(task)
        .with_call_estimate(
            &priced_reviewer_estimate(),
            Some("separate-reviewer".to_owned()),
        );
    assert_eq!(
        gate_and_reserve_in_tx(&mut tx, &separate)
            .await
            .unwrap()
            .decision(),
        CoreDecision::Allow
    );
    assert_eq!(
        ensure_run_admission_reservation_in_tx(&mut tx, project, task, now)
            .await
            .unwrap(),
        CoreDecision::Wait
    );
    // A replay of this separate phase neither pays for the waiting run nor
    // makes its Hub explanation obsolete.
    let replay = gate_and_reserve_in_tx(&mut tx, &separate).await.unwrap();
    assert_eq!(replay.decision(), CoreDecision::Allow);
    assert!(!replay.wait_cleared, "the queued run still needs 90 micros");
    tx.commit().await.unwrap();
    for (offset, limit) in [(1, 119), (2, 120)] {
        let at = now + Duration::seconds(offset);
        set_limits(pool, project, Some(limit), at).await;
        let status = BudgetStatusService::new(pool.clone())
            .status(project, Some(task), at)
            .await
            .unwrap();
        assert_eq!(status.waits.len(), usize::from(limit < 120));
        assert_eq!(status.project_remaining_micros, Some(limit - 30));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn direct_queue_admissions_wait_for_a_price_edit_before_locking_tasks() {
    let Some(db) = migrated_test_db_or_skip("s02_enqueue_price").await else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let queue = QueueService::new(pool.clone());
    for explicit in [false, true] {
        let (_, project, task) =
            seed_project_task(pool, &format!("price-enqueue-{explicit}")).await;
        configure_priced_ai_budget(pool, project).await;
        set_limits(pool, project, Some(90), now).await;
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("UPDATE projects SET settings=jsonb_set(settings,'{ai_budget,reviewer_input_tokens}','21') WHERE id=$1")
            .bind(project).execute(writer.as_mut()).await.unwrap();
        let enqueue = async {
            if explicit {
                queue
                    .queue_task(&QueueTaskRequest {
                        task_id: task,
                        expected_revision: None,
                        payload: None,
                        priority: None,
                        actor: QueueActor::System,
                        now,
                    })
                    .await
                    .map(|outcome| outcome.command.id)
            } else {
                queue
                    .enqueue_run_task(&EnqueueRunTaskRequest {
                        task_id: task,
                        idempotency_key: None,
                        payload: json!({}),
                        priority: None,
                        actor: QueueActor::System,
                        now,
                    })
                    .await
                    .map(|outcome| outcome.command.id)
            }
        };
        tokio::pin!(enqueue);
        tokio::select! {
            early=&mut enqueue => panic!("admission skipped the pricing lock: {early:?}"),
            ()=wait_for_lock_wait(pool,"FROM projects",Some(false),"admission pricing lock") => {}
        }
        sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
            .bind(task)
            .fetch_one(writer.as_mut())
            .await
            .expect("enqueue holds task before price lock");
        writer.commit().await.unwrap();
        assert!(matches!(
            enqueue.await,
            Err(QueueError::BudgetUnavailable(_))
        ));
        let waiting: bool = sqlx::query_scalar(
            "SELECT attempts_used=0 AND status='ready'
             AND EXISTS(SELECT FROM budget_waits WHERE task_id=$1 AND cleared_at IS NULL)
             AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1)
             AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$1)
             FROM tasks WHERE id=$1",
        )
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(waiting);
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_claim_must_observe_the_committing_price_before_locking_a_task() {
    let Some(db) = migrated_test_db_or_skip("s02_price_writer").await else {
        return;
    };
    let pool = db.pool();
    let now = fixed_now();
    let (_, project, task) = seed_project_task(pool, "price-writer").await;
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(90), now).await;
    let worker = seed_worker_at(pool, "price-writer", now).await;
    let queue = QueueService::new(pool.clone());
    queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: None,
            priority: None,
            actor: QueueActor::System,
            now,
        })
        .await
        .unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("UPDATE projects SET settings=jsonb_set(settings,'{ai_budget,reviewer_input_tokens}','21') WHERE id=$1")
        .bind(project).execute(writer.as_mut()).await.unwrap();
    let request = ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: 1,
        now: now + Duration::seconds(1),
    };
    let claim = queue.claim_next(&request);
    tokio::pin!(claim);
    tokio::select! {
        early = &mut claim => panic!("worker skipped the pricing lock: {:?}",early.map(|c|c.is_some())),
        () = wait_for_lock_wait(pool,"FROM projects",Some(false),"worker pricing lock") => {}
    }
    // A limits writer reconciles task waits after locking the project.
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(task)
        .fetch_one(writer.as_mut())
        .await
        .expect("claim took task before project");
    writer.commit().await.unwrap();
    assert!(claim.await.unwrap().is_none());
    let waiting: bool = sqlx::query_scalar(
        "SELECT attempts_used=0 AND status='ready'
         AND EXISTS(SELECT FROM budget_waits WHERE task_id=$1 AND cleared_at IS NULL)
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$1 AND status='active')
         FROM tasks WHERE id=$1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(waiting);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn claim_cannot_spend_an_obsolete_estimate_between_ticks() {
    let Some(db) = migrated_test_db_or_skip("claim_reprice").await else {
        return;
    };
    let pool = db.pool();
    let queue = QueueService::new(pool.clone());
    let now = fixed_now();
    for (index, change) in ["price", "project", "task", "affordable"]
        .into_iter()
        .enumerate()
    {
        let (_, project, task) = seed_project_task(pool, &format!("claim-price-{index}")).await;
        configure_priced_ai_budget(pool, project).await;
        set_limits(pool, project, Some(90), now).await;
        let worker = seed_worker_at(pool, &format!("claim-price-{index}"), now).await;
        let queued = queue
            .queue_task(&QueueTaskRequest {
                task_id: task,
                expected_revision: None,
                payload: None,
                priority: None,
                actor: QueueActor::System,
                now,
            })
            .await
            .unwrap();
        let edited = now + Duration::seconds(1);
        match change {
            "task" => set_limits_with_task(pool, project, task, Some(90), Some(89), edited).await,
            "project" => set_limits(pool, project, Some(89), edited).await,
            _ => {
                let price: i64 = if change == "affordable" {
                    500_000
                } else {
                    2_000_000
                };
                sqlx::query("UPDATE projects SET settings=jsonb_set(settings,
                     '{ai_budget,pricing,input_micros_per_million_tokens}',to_jsonb($2::bigint)) WHERE id=$1")
                    .bind(project).bind(price).execute(pool).await.unwrap();
            }
        }
        let claim = queue
            .claim_next(&ClaimContext {
                worker_id: worker,
                allowed_project_ids: vec![project],
                supported_kinds: vec![CommandKind::RunTask],
                available_slots: 1,
                now: now + Duration::seconds(2),
            })
            .await
            .unwrap();
        if change == "affordable" {
            let claim = claim.expect("cheaper command is still authorized");
            assert_eq!(claim.command.id, queued.command.id);
            let rows: Vec<(i64, i64, Uuid)> = sqlx::query_as(
                "SELECT cost_micros,tokens,run_id FROM budget_reservations
                 WHERE task_id=$1 AND status='active'",
            )
            .bind(task)
            .fetch_all(pool)
            .await
            .unwrap();
            assert_eq!(rows, [(60, 90, claim.run.unwrap().id)]);
        } else {
            assert!(claim.is_none(), "started paid work after {change} changed");
            let state:(String,bool,bool)=sqlx::query_as(
                "SELECT t.status, EXISTS(SELECT FROM budget_waits WHERE task_id=t.id AND cleared_at IS NULL),
                  t.attempts_used=0 AND c.status='cancelled' AND c.finished_at IS NOT NULL AND c.claimed_at IS NULL
                  AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
                  AND NOT EXISTS(SELECT FROM runs WHERE task_id=t.id)
                 FROM tasks t JOIN worker_commands c ON c.task_id=t.id WHERE c.id=$1")
                .bind(queued.command.id).fetch_one(pool).await.unwrap();
            assert_eq!(
                state,
                (
                    if change == "task" { "blocked" } else { "ready" }.to_owned(),
                    change != "task",
                    true
                )
            );
        }
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn claiming_a_run_keeps_the_estimate_through_the_first_lease() {
    let Some(db) = migrated_test_db_or_skip("s02_first_lease").await else {
        return;
    };
    let pool = db.pool();
    let (_, project, task) = seed_project_task(pool, "first-lease").await;
    let queue = QueueService::new(pool.clone());
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(90), now).await;
    let worker = seed_worker_at(pool, "first-lease", now).await;
    queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: None,
            priority: None,
            actor: QueueActor::System,
            now,
        })
        .await
        .unwrap();
    let original = now + Duration::seconds(2);
    sqlx::query(
        "UPDATE budget_reservations SET expires_at=$2 WHERE task_id=$1 AND status='active'",
    )
    .bind(task)
    .bind(original)
    .execute(pool)
    .await
    .unwrap();
    let claim = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: original - Duration::milliseconds(1),
        })
        .await
        .unwrap()
        .unwrap();
    let expiry: OffsetDateTime = sqlx::query_scalar(
        "SELECT expires_at FROM budget_reservations WHERE run_id=$1 AND status='active'",
    )
    .bind(claim.run.unwrap().id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(expiry, claim.lease_expires_at);
    let second = seed_task(pool, project, "Another full run").await;
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(
        ensure_run_admission_reservation_in_tx(&mut tx, project, second, original)
            .await
            .unwrap(),
        CoreDecision::Wait
    );
    tx.commit().await.unwrap();
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_execution_after_reservation_expiry_is_not_claimed_until_reserved() {
    let Some(db) = migrated_test_db_or_skip(
        "delayed_execution_after_reservation_expiry_is_not_claimed_until_reserved",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-delayed").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-delayed-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    let first_tick = supervisor.tick(now).await.expect("first tick");
    assert!(first_tick.published);
    let old_command: Uuid = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued' ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("initial queued command");
    let active_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'active'",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("initial reservation");
    assert_eq!(active_before, 1);

    // Worker claims long after the run reservation TTL (3600s) expired.
    let delayed = now + Duration::seconds(3_600);
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2, status = 'idle' WHERE id = $1")
        .bind(worker)
        .bind(delayed)
        .execute(pool)
        .await
        .expect("worker heartbeat at delayed time");
    let queue = QueueService::new(pool.clone());
    let delayed_claim = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: delayed,
        })
        .await
        .expect("delayed claim");
    assert!(
        delayed_claim.is_none(),
        "expired reservation must prevent delayed execution"
    );
    let old_status: String = sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
        .bind(old_command)
        .fetch_one(pool)
        .await
        .expect("old command status");
    assert_eq!(old_status, "cancelled");
    let runs_after_delayed: i64 =
        sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("runs after delayed claim");
    assert_eq!(runs_after_delayed, 0);
    let task_after_delayed: (String, i32) =
        sqlx::query_as("SELECT status, attempts_used FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("task after delayed claim");
    assert_eq!(task_after_delayed, ("ready".to_owned(), 0));
    let expired_reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("expired reservation");
    assert_eq!(expired_reservation.0, "released");
    assert_eq!(expired_reservation.1.as_deref(), Some("expired"));

    // The next supervisor tick re-estimates/re-reserves and enqueues a fresh command that can be
    // claimed and turned into a run.
    supervisor.tick(delayed).await.expect("re-reserve tick");
    let new_command: Uuid = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued' ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("requeued command");
    assert_ne!(new_command, old_command);
    let active_reservations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'active' \
           AND expires_at > $3",
    )
    .bind(project)
    .bind(task)
    .bind(delayed)
    .fetch_one(pool)
    .await
    .expect("re-reserved capacity");
    assert_eq!(active_reservations, 1);
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: delayed + Duration::seconds(1),
        })
        .await
        .expect("claim after re-reserve")
        .expect("claimed after re-reserve");
    assert_eq!(claimed.command.id, new_command);
    assert!(claimed.run.is_some());
    let task_running: (String, i32) =
        sqlx::query_as("SELECT status, attempts_used FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("task running");
    assert_eq!(task_running, ("running".to_owned(), 1));
}

async fn assert_no_spend_without_lease_proof(
    queue: &QueueService,
    app: &TestApp,
    pool: &PgPool,
    project: Uuid,
    request: &CompleteCommandRequest,
) {
    let before = spend_summary(pool, project).await;
    let mut invalid = request.clone();
    "invalid-test-lease".clone_into(&mut invalid.lease_token);
    let error = queue
        .complete_command(&invalid, app.state.worker_completion_hook())
        .await
        .expect_err("missing lease proof must not be accepted for accounting");
    assert!(matches!(error, QueueError::LeaseLost));
    assert_eq!(
        spend_summary(pool, project).await,
        before,
        "late accounting requires the original lease proof even after cancellation or expiry"
    );
}

#[tokio::test]
async fn late_aggregate_consumes_only_legacy_tranches_in_place_before_finish() {
    use atrium_server::budgets::{RunSpendRecord, record_run_spend_in_tx};

    let Some(db) = migrated_test_db_or_skip("late_legacy_tranches").await else {
        return;
    };
    let pool = db.pool();
    let (_, project, task) = seed_project_task(pool, "late-legacy-tranches").await;
    let now = fixed_now();
    set_limits(pool, project, Some(10_000), now).await;
    let reserve = |at| async move {
        let mut request = GateRequest::new(project, at)
            .with_task(task)
            .with_call_estimate(&priced_agent_estimate(), None);
        request.reservation_phase = "run";
        let mut tx = pool.begin().await.unwrap();
        let hold = gate_and_reserve_in_tx(&mut tx, &request).await.unwrap();
        tx.commit().await.unwrap();
        hold.reservation_id.unwrap()
    };
    let first = reserve(now).await;
    let second = reserve(now + Duration::seconds(1)).await;
    let run = seed_run(pool, task, 1).await;
    sqlx::query("UPDATE runs SET status='failed', finished_at=$2 WHERE id=$1")
        .bind(run)
        .bind(now + Duration::seconds(2))
        .execute(pool)
        .await
        .unwrap();
    let newer = reserve(now + Duration::seconds(3)).await;
    for replay in [false, true] {
        let mut tx = pool.begin().await.unwrap();
        let outcome = record_run_spend_in_tx(
            &mut tx,
            RunSpendRecord {
                project_id: project,
                task_id: task,
                run_id: run,
                attempt: 1,
                usage: Some(atrium_contracts::common::TokenUsage {
                    input_tokens: 40,
                    output_tokens: 20,
                    cost_micros: 60,
                }),
                occurred_at: now + Duration::seconds(4),
                source: None,
                actor: None,
            },
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(outcome.replayed, replay);
        let states: Vec<(String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT status, run_id, spend_entry_id FROM budget_reservations
             WHERE id IN ($1,$2,$3) ORDER BY created_seq",
        )
        .bind(first)
        .bind(second)
        .bind(newer)
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(
            states,
            vec![
                ("consumed".into(), Some(run), Some(outcome.entry.id)),
                ("consumed".into(), Some(run), None),
                ("active".into(), None, None),
            ]
        );
        assert_run_ledger_counts(pool, run, 1, 60, "legacy", "late aggregate").await;
    }
}

#[tokio::test]
async fn late_usage_after_next_attempt_started_keeps_new_run_reservation_active() {
    let Some(db) = migrated_test_db_or_skip(
        "late_usage_after_next_attempt_started_keeps_new_run_reservation_active",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-late-next-attempt").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-late-next-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(now).await.expect("initial supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed_attempt1 = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim attempt 1")
        .expect("attempt 1 claimed");
    let run1 = claimed_attempt1.run.as_ref().expect("run 1").id;
    let reservation1: (Uuid, Option<Uuid>, String) = sqlx::query_as(
        "SELECT id, run_id, status FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("run 1 reservation");
    assert_eq!(
        reservation1.1,
        Some(run1),
        "claim must bind reservation to run 1"
    );

    // Attempt 1 loses its lease; its reservation is released and the task returns to Ready.
    let expired_at = now + Duration::seconds(122);
    let recovered = queue
        .recover_expired(expired_at)
        .await
        .expect("recover lease");
    assert_eq!(recovered.recovered_commands.len(), 1);
    let reservation1_status: (String, Option<String>) =
        sqlx::query_as("SELECT status, released_reason FROM budget_reservations WHERE id = $1")
            .bind(reservation1.0)
            .fetch_one(pool)
            .await
            .expect("expired reservation 1");
    assert_eq!(reservation1_status.0, "released");
    assert_eq!(reservation1_status.1.as_deref(), Some("expired"));

    // Supervisor re-estimates/re-reserves a fresh run reservation and a worker starts attempt 2.
    let retry_at = now + Duration::seconds(123);
    supervisor.tick(retry_at).await.expect("retry tick");
    // The supervisor's run-estimate is already excluded from generic matching.
    // The model-call API also accepts a task-only agent hold before claim gives
    // the caller a run ID. This hold did not exist while attempt 1 was running.
    let key = "agent:late-next-attempt";
    let mut tx = pool.begin().await.unwrap();
    let hold = reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(project, task, None, key, priced_agent_estimate(), retry_at),
    )
    .await
    .unwrap();
    assert_eq!(hold.decision(), CoreDecision::Allow);
    tx.commit().await.unwrap();
    let assert_unbound = || async {
        assert_eq!(
            reservation_link_state(pool, key).await,
            ("active".into(), None, None, false),
            "attempt 1 must not consume a later task-only model call"
        );
        let bound: Option<Uuid> =
            sqlx::query_scalar("SELECT run_id FROM budget_reservations WHERE reservation_key=$1")
                .bind(key)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(bound, None);
    };
    sqlx::query("UPDATE workers SET last_heartbeat_at = $2, status = 'idle' WHERE id = $1")
        .bind(worker)
        .bind(retry_at)
        .execute(pool)
        .await
        .expect("worker heartbeat");
    let claimed_attempt2 = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: retry_at + Duration::seconds(1),
        })
        .await
        .expect("claim attempt 2")
        .expect("attempt 2 claimed");
    let run2 = claimed_attempt2.run.as_ref().expect("run 2").id;
    assert_ne!(run1, run2);
    let reservation2: (Uuid, Option<Uuid>, String) = sqlx::query_as(
        "SELECT id, run_id, status FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND id <> $3 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .bind(reservation1.0)
    .fetch_one(pool)
    .await
    .expect("run 2 reservation");
    assert_ne!(reservation2.0, reservation1.0);
    assert_eq!(reservation2.1, Some(run2));
    assert_eq!(reservation2.2, "active");
    assert_unbound().await;

    // Late delivery from attempt 1 settles actual consumption once for run 1 and must not
    // consume or corrupt attempt 2's active reservation.
    let late_request = CompleteCommandRequest {
        command_id: claimed_attempt1.command.id,
        worker_id: worker,
        lease_id: claimed_attempt1.lease_id,
        lease_token: claimed_attempt1.lease_token.clone(),
        idempotency_key: Some(claimed_attempt1.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(approved_result_with_ai_usage(60, 30)),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(125)),
        now: now + Duration::seconds(130),
    };
    let late_error = queue
        .complete_command(&late_request, app.state.worker_completion_hook())
        .await
        .expect_err("late delivery loses lease");
    assert!(
        matches!(late_error, QueueError::LeaseLost),
        "{late_error:?}"
    );
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let run1_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
        .bind(run1)
        .fetch_one(pool)
        .await
        .expect("run 1 ledger");
    let run2_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
        .bind(run2)
        .fetch_one(pool)
        .await
        .expect("run 2 ledger");
    assert_eq!(run1_rows, 2);
    assert_eq!(run2_rows, 0);
    assert_unbound().await;
    let reservation2_after: (String, Option<Uuid>, Option<String>) = sqlx::query_as(
        "SELECT status, run_id, released_reason FROM budget_reservations WHERE id = $1",
    )
    .bind(reservation2.0)
    .fetch_one(pool)
    .await
    .expect("reservation 2 after late delivery");
    assert_eq!(reservation2_after.0, "active");
    assert_eq!(reservation2_after.1, Some(run2));
    assert_eq!(reservation2_after.2, None);

    // Repeating the late delivery is idempotent and still leaves attempt 2 capacity untouched.
    let duplicate = chrono_like_shift(&late_request, now + Duration::seconds(131));
    let duplicate_error = queue
        .complete_command(&duplicate, app.state.worker_completion_hook())
        .await
        .expect_err("duplicate late delivery loses lease");
    assert!(matches!(duplicate_error, QueueError::LeaseLost));
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let reservation2_final: (String, Option<Uuid>) =
        sqlx::query_as("SELECT status, run_id FROM budget_reservations WHERE id = $1")
            .bind(reservation2.0)
            .fetch_one(pool)
            .await
            .expect("reservation 2 final");
    assert_eq!(reservation2_final, ("active".to_owned(), Some(run2)));
    assert_unbound().await;
    assert_run_ledger_counts(pool, run1, 2, 90, "late", "replay").await;
    assert_run_ledger_counts(pool, run2, 0, 0, "next", "replay").await;
    let viewer = p3_04_support::usage_viewer(&app, project, "next-attempt").await;
    assert_known_run_usage(&app, &viewer, project, task, run1, [60, 30, 90]).await;
    p3_04_support::assert_run_usage(
        &app,
        &viewer,
        project,
        task,
        run2,
        &json!(null),
        &json!(null),
    )
    .await;

    // A real, independently reserved call during attempt 2 must appear only
    // on that attempt, with the original whole-run reservation still active.
    let key2 = "agent:active-attempt-2";
    let mut tx = pool.begin().await.unwrap();
    let extra = reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            Some(run2),
            key2,
            priced_agent_estimate(),
            now + Duration::seconds(132),
        ),
    )
    .await
    .unwrap();
    assert_eq!(extra.decision(), CoreDecision::Allow);
    let call = settle_model_call_in_tx(
        &mut tx,
        &ModelCallSettlementRequest {
            reservation_key: key2.to_owned(),
            usage: ReportedUsage::known(12, 4, 17),
            source: None,
            occurred_at: now + Duration::seconds(133),
            actor: None,
        },
    )
    .await
    .unwrap();
    assert!(!call.replayed);
    tx.commit().await.unwrap();
    let late = chrono_like_shift(&late_request, now + Duration::seconds(134));
    assert!(matches!(
        queue
            .complete_command(&late, app.state.worker_completion_hook())
            .await,
        Err(QueueError::LeaseLost)
    ));
    assert_known_run_usage(&app, &viewer, project, task, run1, [60, 30, 90]).await;
    assert_known_run_usage(&app, &viewer, project, task, run2, [12, 4, 17]).await;
    assert_run_ledger_counts(pool, run1, 2, 90, "late", "after second charge").await;
    assert_run_ledger_counts(pool, run2, 1, 17, "next", "after second charge").await;
    assert_unbound().await;
    let still_active: bool = sqlx::query_scalar(
        "SELECT status='active' AND run_id=$2 FROM budget_reservations WHERE id=$1",
    )
    .bind(reservation2.0)
    .bind(run2)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(still_active);
}

fn chrono_like_shift(
    request: &CompleteCommandRequest,
    now: OffsetDateTime,
) -> CompleteCommandRequest {
    let mut clone = request.clone();
    clone.now = now;
    clone
}

#[tokio::test]
async fn reservation_expiry_before_review_blocks_phase_and_releases_capacity() {
    let Some(db) = migrated_test_db_or_skip(
        "reservation_expiry_before_review_blocks_phase_and_releases_capacity",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-expire-before-review").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-expire-review-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(now).await.expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let run_id = claimed.run.as_ref().expect("run").id;
    // Make the run reservation expire while the command lease is still valid so the pre-review
    // checkpoint (which renews the lease through the server) hits only reservation expiry.
    let early_expiry = now + Duration::seconds(10);
    sqlx::query(
        "UPDATE budget_reservations SET expires_at = $2 \
         WHERE project_id = $1 AND task_id = $3 AND run_id = $4 AND status = 'active'",
    )
    .bind(project)
    .bind(early_expiry)
    .bind(task)
    .bind(run_id)
    .execute(pool)
    .await
    .expect("shorten reservation expiry");
    let renewal_at = now + Duration::seconds(11);
    let original_lease_expiry: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .expect("lease expiry");
    assert!(original_lease_expiry > renewal_at, "lease is still live");
    let renewal_error = queue
        .renew_lease(&RenewLeaseRequest {
            command_id: claimed.command.id,
            worker_id: worker,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            extend_ms: Some(60_000),
            now: renewal_at,
        })
        .await
        .expect_err("expired reservation must block the review checkpoint");
    assert!(
        matches!(renewal_error, QueueError::LeaseLost),
        "{renewal_error:?}"
    );
    let expired_reservation: (String, Option<String>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, released_reason, released_at FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .bind(run_id)
    .fetch_one(pool)
    .await
    .expect("expired reservation");
    assert_eq!(expired_reservation.0, "released");
    assert_eq!(expired_reservation.1.as_deref(), Some("expired"));
    assert_eq!(expired_reservation.2, Some(renewal_at));
    let lease_after: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .expect("lease after rejected checkpoint");
    assert_eq!(
        lease_after, original_lease_expiry,
        "rejected review checkpoint must not extend the lease"
    );

    // A dedicated reviewer call reservation also expires before launch; validity check rejects it
    // and releases capacity, while late actual reviewer usage still settles exactly once.
    let review_task = seed_task(pool, project, "Reviewer reservation task").await;
    let review_run = seed_run(pool, review_task, 1).await;
    let review_at = now + Duration::seconds(20);
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &ModelCallReservationRequest {
            project_id: project,
            task_id: review_task,
            run_id: Some(review_run),
            phase: ModelCallPhase::Reviewer,
            estimate: None,
            reservation_key: "review:expire-before-launch".to_owned(),
            ttl: Duration::seconds(10),
            now: review_at,
            actor: None,
            unknown_policy: UnknownCostPolicy::default(),
        },
    )
    .await
    .expect("reserve reviewer call");
    tx.commit().await.expect("commit");
    let mut tx = pool.begin().await.expect("tx");
    let valid = model_call_reservation_valid_in_tx(
        &mut tx,
        "review:expire-before-launch",
        review_at + Duration::seconds(11),
    )
    .await
    .expect("validity check");
    tx.commit().await.expect("commit");
    assert!(
        !valid,
        "expired reviewer reservation must not authorize review"
    );
    let settled = {
        let mut tx = pool.begin().await.expect("tx");
        let settled = settle_model_call_in_tx(
            &mut tx,
            &ModelCallSettlementRequest {
                reservation_key: "review:expire-before-launch".to_owned(),
                usage: ReportedUsage::known(20, 10, 30),
                source: None,
                occurred_at: review_at + Duration::seconds(15),
                actor: None,
            },
        )
        .await
        .expect("late reviewer settlement");
        tx.commit().await.expect("commit");
        settled
    };
    assert!(!settled.replayed);
    assert_eq!(settled.spend.entry.cost_micros, 30);
    assert_eq!(settled.reservation_status, "released");
    let review_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE run_id = $1")
            .bind(review_run)
            .fetch_one(pool)
            .await
            .expect("reviewer ledger rows");
    assert_eq!(review_rows, 1);
    let active_reviewer: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active' AND reservation_key LIKE 'review:%'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active reviewer reservations");
    assert_eq!(active_reviewer, 0);
    let _ = app;
}

#[tokio::test]
async fn every_queue_admission_path_reserves_and_unreserved_command_is_not_claimed() {
    let Some(db) = migrated_test_db_or_skip(
        "every_queue_admission_path_reserves_and_unreserved_command_is_not_claimed",
    )
    .await
    else {
        return;
    };
    let _app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, _seeded_task) = seed_project_task(pool, "s02-admission-paths").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-admission-worker", now).await;
    let queue = QueueService::new(pool.clone());

    // Direct queue_task admission (no supervisor tick) must estimate and reserve agent+reviewer
    // capacity before the command exists and can be claimed.
    let queued_task = seed_task(pool, project, "Direct queue admission").await;
    queue
        .queue_task(&QueueTaskRequest {
            task_id: queued_task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("direct queue admission");
    let reservation: (String, i64, bool) = sqlx::query_as(
        "SELECT status, cost_micros, cost_known FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(queued_task)
    .fetch_one(pool)
    .await
    .expect("direct admission reservation");
    assert_eq!(reservation.0, "active");
    assert_eq!(
        reservation.1, 90,
        "whole-run estimate includes the reviewer"
    );
    assert!(reservation.2);
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim direct admission")
        .expect("direct admission claimed");
    assert_eq!(claimed.command.task_id, Some(queued_task));

    // A legacy/directly inserted queued command without any reservation is not admitted: claim
    // cancels it as stale, creates no run and never launches a model call.
    let legacy_task = seed_task(pool, project, "Legacy unreserved command").await;
    let legacy_command = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key, \
         payload, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, 'run_task', 'queued', $4, '{}'::jsonb, 0, $5, $5)",
    )
    .bind(legacy_command)
    .bind(project)
    .bind(legacy_task)
    .bind(format!("legacy-unreserved:{legacy_command}"))
    .bind(now + Duration::seconds(2))
    .execute(pool)
    .await
    .expect("legacy queued command");
    let rejected = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(3),
        })
        .await
        .expect("unreserved claim must be rejected");
    assert!(rejected.is_none(), "unreserved command must not be claimed");
    let legacy_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(legacy_command)
            .fetch_one(pool)
            .await
            .expect("legacy command status");
    assert_eq!(legacy_status, "cancelled");
    let legacy_runs: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(legacy_task)
        .fetch_one(pool)
        .await
        .expect("legacy runs");
    assert_eq!(legacy_runs, 0);

    // enqueue_run_task (used by review/feedback/ops/recovery internal paths) also reserves before
    // queuing, so the replacement command is admitted with an active whole-run reservation.
    let outcome = queue
        .enqueue_run_task(&EnqueueRunTaskRequest {
            task_id: legacy_task,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::System,
            now: now + Duration::seconds(4),
        })
        .await
        .expect("reserved re-enqueue");
    assert_ne!(outcome.command.id, legacy_command);
    let legacy_reservation: (String, i64) = sqlx::query_as(
        "SELECT status, cost_micros FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'active' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(legacy_task)
    .fetch_one(pool)
    .await
    .expect("re-enqueue reservation");
    assert_eq!(legacy_reservation, ("active".to_owned(), 90));

    // A budget-denied admission is rejected without leaving an unreserved queued command behind.
    let denied_task = seed_task(pool, project, "Budget-denied admission").await;
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(10_000), None),
                daily_limit: BudgetLimit::UNLIMITED,
                task_limits: vec![TaskBudgetLimitRecord {
                    task_id: denied_task,
                    limit: BudgetLimit::new(Some(10), None),
                }],
                expected_revision: None,
                if_match: None,
            },
            now + Duration::seconds(5),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("task limit");
    let denied = queue
        .queue_task(&QueueTaskRequest {
            task_id: denied_task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now: now + Duration::seconds(6),
        })
        .await
        .expect_err("task budget limit must reject unreserved admission");
    assert!(
        matches!(denied, QueueError::BudgetUnavailable(_)),
        "{denied:?}"
    );
    let denied_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(denied_task)
    .fetch_one(pool)
    .await
    .expect("denied commands");
    assert_eq!(denied_commands, 0);
    let denied_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND status = 'active'",
    )
    .bind(project)
    .bind(denied_task)
    .fetch_one(pool)
    .await
    .expect("denied active reservations");
    assert_eq!(denied_active, 0);
}

struct PausedUsageHook {
    entered: Arc<Notify>,
    release: Arc<Notify>,
    inner: BudgetSpendCompletionHook,
}

impl CommandCompletionHook for PausedUsageHook {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            self.entered.notify_one();
            self.release.notified().await;
            self.inner.on_completed(context, tx).await
        })
    }
}

#[tokio::test]
async fn cancellation_racing_result_delivery_preserves_usage_once() {
    let Some(db) =
        migrated_test_db_or_skip("cancellation_racing_result_delivery_preserves_usage_once").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task(pool, "s02-cancel-race").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-cancel-race-worker", now).await;

    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(approved_result_with_ai_usage(60, 30)),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(3)),
        now: now + Duration::seconds(4),
    };

    // Result delivery wins the race: the completion transaction holds the command row lock and is
    // paused before its hook locks the task. Cancellation blocks on the command lock (never takes
    // the task lock first), so there is no cancellation-vs-delivery deadlock and usage is stored.
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let hook = PausedUsageHook {
        entered: Arc::clone(&entered),
        release: Arc::clone(&release),
        inner: BudgetSpendCompletionHook::new(),
    };
    let complete_queue = QueueService::new(pool.clone());
    let complete_request = request.clone();
    let complete_fut = tokio::spawn(async move {
        complete_queue
            .complete_command(&complete_request, &hook)
            .await
    });
    entered.notified().await;
    let cancel_queue = QueueService::new(pool.clone());
    let cancel_request = CancelTaskRequest {
        task_id: task,
        expected_revision: None,
        reason: Some("cancel racing result delivery".to_owned()),
        actor: QueueActor::User(owner),
        now: now + Duration::seconds(5),
    };
    let cancel_fut = tokio::spawn(async move { cancel_queue.cancel_task(&cancel_request).await });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    release.notify_one();
    let completed = complete_fut
        .await
        .expect("complete join")
        .expect("result delivery completes without deadlock");
    assert!(!completed.replayed);
    cancel_fut
        .await
        .expect("cancel join")
        .expect("cancellation completes");
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let reservation_status: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation status");
    assert_eq!(reservation_status.0, "consumed");
    assert_eq!(reservation_status.1.as_deref(), Some("completed"));
    let replay = queue
        .complete_command(&request, app.state.worker_completion_hook())
        .await
        .expect("duplicate delivery replay");
    assert!(replay.replayed);
    assert_eq!(spend_summary(pool, project).await, (2, 90));
}

#[tokio::test]
async fn cancellation_wins_race_with_result_delivery_and_settles_usage_once() {
    let Some(db) = migrated_test_db_or_skip(
        "cancellation_wins_race_with_result_delivery_and_settles_usage_once",
    )
    .await
    else {
        return;
    };
    let _app = TestApp::new(&db);
    let pool = db.pool();
    let (owner, project, task) = seed_project_task(pool, "s02-cancel-wins-race").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(10_000), now).await;
    let worker = seed_worker_at(pool, "s02-cancel-wins-worker", now).await;

    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(approved_result_with_ai_usage(60, 30)),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(4)),
        now: now + Duration::seconds(4),
    };

    // Hold the cancellation transaction open (task/command already marked cancelled, lease hash
    // cleared, reservation released) while result delivery starts and blocks on the command row.
    // Committing cancellation then forces the late-delivery path to settle usage exactly once.
    let mut cancel_tx = pool.begin().await.expect("begin cancel race tx");
    cancel_task_in_tx(
        &mut cancel_tx,
        &CancelTaskRequest {
            task_id: task,
            expected_revision: None,
            reason: Some("cancel wins race".to_owned()),
            actor: QueueActor::User(owner),
            now: now + Duration::seconds(2),
        },
    )
    .await
    .expect("cancel in tx");
    let complete_queue = QueueService::new(pool.clone());
    let complete_request = request.clone();
    let complete_fut = tokio::spawn(async move {
        let hook = BudgetSpendCompletionHook::new();
        complete_queue
            .complete_command(&complete_request, &hook)
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    cancel_tx
        .commit()
        .await
        .expect("commit cancellation race tx");
    let error = complete_fut
        .await
        .expect("complete join")
        .expect_err("late result loses the lease");
    assert!(matches!(error, QueueError::LeaseLost), "{error:?}");
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("task status");
    assert_eq!(task_status, "cancelled");
    let reservation_status: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("reservation status");
    assert_eq!(reservation_status.0, "released");
    assert_eq!(reservation_status.1.as_deref(), Some("cancelled"));

    let mut duplicate = request;
    duplicate.now = now + Duration::seconds(6);
    let duplicate_hook = BudgetSpendCompletionHook::new();
    let duplicate_error = queue
        .complete_command(&duplicate, &duplicate_hook)
        .await
        .expect_err("duplicate late result still loses lease");
    assert!(matches!(duplicate_error, QueueError::LeaseLost));
    assert_eq!(spend_summary(pool, project).await, (2, 90));
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend events");
    assert_eq!(events, 2);
}

#[tokio::test]
async fn failure_before_a_session_serializes_release_and_readmission_with_pricing() {
    let Some(db) = migrated_test_db_or_skip("s02-no-session-pricing").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_, project, task) = seed_project_task(pool, "s02-no-session-pricing").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(90), now).await;
    let worker = seed_worker_at(pool, "s02-no-session-worker", now).await;
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .unwrap();
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .unwrap()
        .unwrap();
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Failed,
        result: Some(
            json!({"failure":{"reason":"worktree_failed","classification":"infrastructure",
            "message":"Worktree unavailable before start.","retryable":true,
            "diagnostics":{"model_session_started":false}}}),
        ),
        error: Some(
            json!({"code":"worktree_failed","classification":"infrastructure",
            "message":"Worktree unavailable before start.","retryable":true}),
        ),
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(2)),
        now: now + Duration::seconds(3),
    };
    let complete = || queue.complete_command(&request, app.state.worker_completion_hook());
    let result = support::db::with_project_reader(pool, project, task, complete())
        .await
        .unwrap();
    assert!(!result.replayed);
    assert!(complete().await.unwrap().replayed);
    assert_eq!(spend_summary(pool, project).await, (0, 0));
    let persisted:bool=sqlx::query_scalar(
        "SELECT t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=1
         AND (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND status='queued')=1
         AND (SELECT count(*) FROM budget_reservations WHERE task_id=t.id AND status='active' AND run_id IS NULL)=1
         AND (SELECT count(*) FROM budget_reservations WHERE task_id=t.id AND status='released' AND released_reason='completed' AND run_id=$2)=1
         FROM tasks t WHERE t.id=$1"
    ).bind(task).bind(claimed.command.run_id).fetch_one(pool).await.unwrap();
    assert!(persisted);
    drop(app);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn usage_settlement_precedes_retry_admission_for_budget_gate() {
    let Some(db) =
        migrated_test_db_or_skip("usage_settlement_precedes_retry_admission_for_budget_gate").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-settle-before-retry").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    // Whole-run estimate is 90 (agent 60 + reviewer 30). Limit 200 leaves room for the initial
    // reservation and a 90 retry estimate (180) if actual spend were not settled yet, but actual
    // spend 150 + retry estimate 90 exceeds the limit and must block automatic requeue.
    set_limits(pool, project, Some(200), now).await;
    let worker = seed_worker_at(pool, "s02-settle-before-retry-worker", now).await;

    let supervisor = SupervisorService::new(pool.clone());
    supervisor.tick(now).await.expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Failed,
        result: Some(approved_result_with_ai_usage(90, 60)),
        error: Some(json!({
            "code": "infra",
            "classification": "infrastructure",
            "retryable": true,
            "message": "Worker connection was lost after model calls."
        })),
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(now + Duration::seconds(1)),
        finished_at: Some(now + Duration::seconds(3)),
        now: now + Duration::seconds(4),
    };
    let completed = queue
        .complete_command(&request, app.state.worker_completion_hook())
        .await
        .expect("complete infrastructure failure with usage");
    assert!(!completed.replayed);
    assert_eq!(
        spend_summary(pool, project).await,
        (2, 150),
        "actual usage must be settled in the same completion transaction"
    );

    let task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("task status");
    assert_eq!(task_status, "ready");
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands \
         WHERE task_id = $1 AND kind = 'run_task' AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("active commands");
    assert_eq!(
        active_commands, 0,
        "the retry must not be admitted before actual spend and reservation consumption are visible to the budget gate"
    );
    let active_reservations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'active'",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("active reservations");
    assert_eq!(active_reservations, 0);
    let consumed_original: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND phase = 'run' AND status = 'consumed'",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("consumed reservation");
    assert_eq!(consumed_original, 1);
    let wait: (String, String) = sqlx::query_as(
        "SELECT reason_code, t.title FROM budget_waits w JOIN tasks t ON t.id = w.task_id \
         WHERE w.project_id = $1 AND w.task_id = $2 AND w.cleared_at IS NULL",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("budget wait");
    assert_eq!(wait.0, "project_budget_exceeded");
    assert!(wait.1.contains("Task s02-settle-before-retry"));
}

async fn assert_settlement_race_blocks_competing_admission(
    pool: &PgPool,
    label: &str,
    phase: ModelCallPhase,
    source: &'static str,
    use_run_phase_settlement: bool,
) {
    let (_owner, project, task) =
        seed_project_task(pool, &format!("s02-settle-race-{label}")).await;
    let now = fixed_now();
    // Last capacity is 120 micros. The original reservation estimates 60 and settles actual
    // usage 100; the competing admission asks for 60. Before settlement is visible the old sum
    // (60 active + 60 competing = 120) fits, so an unserialized admission would over-admit; after
    // settlement commits (100 spend + 60 competing = 160 > 120) it must be denied.
    set_limits(pool, project, Some(120), now).await;
    let run = seed_run(pool, task, 1).await;
    let price = Some(ModelPrice::new(1_000_000, 1_000_000));
    let estimate = estimate_model_call(phase, TokenEstimate::new(40, 20), price);
    assert_eq!(estimate.cost_micros, Some(60));
    let key = format!("s02-settle-race-{label}");
    let reservation = ModelCallReservationRequest {
        project_id: project,
        task_id: task,
        run_id: Some(run),
        phase,
        estimate: Some(estimate),
        reservation_key: key.clone(),
        ttl: Duration::minutes(30),
        now,
        actor: None,
        unknown_policy: UnknownCostPolicy::default(),
    };
    let mut tx = pool.begin().await.expect("reserve tx");
    let reserved = reserve_model_call_in_tx(&mut tx, &reservation)
        .await
        .expect("reserve original call");
    assert_eq!(reserved.decision(), CoreDecision::Allow);
    tx.commit().await.expect("commit original reservation");

    let pause_key = install_reservation_consumption_pause_trigger(pool)
        .await
        .expect("install consumption pause trigger");
    let mut pause_conn = acquire_advisory_lock(pool, pause_key)
        .await
        .expect("hold consumption pause lock");

    let settlement_usage = ReportedUsage::known(30, 10, 100);
    let settlement_at = now + Duration::seconds(1);
    let settle_pool = pool.clone();
    let settle_key = key.clone();
    let settle = tokio::spawn(async move {
        let mut tx = settle_pool.begin().await.expect("settlement tx");
        if use_run_phase_settlement {
            let usage = RunPhaseUsage::new(source, settlement_usage, true, true);
            record_run_phase_usage_in_tx(
                &mut tx,
                project,
                task,
                run,
                1,
                &[usage],
                settlement_at,
                None,
            )
            .await?;
        } else {
            let report = ModelCallSettlementReport {
                reservation_key: settle_key,
                usage: settlement_usage,
                cost_complete: true,
                tokens_complete: true,
                source: Some(source.to_owned()),
                occurred_at: settlement_at,
                actor: None,
            };
            settle_model_call_report_in_tx(&mut tx, &report).await?;
        }
        tx.commit().await?;
        Ok::<(), BudgetError>(())
    });
    wait_for_lock_wait(
        pool,
        "budget_reservations",
        Some(true),
        &format!("{label}: paused settlement consumption"),
    )
    .await;

    let competing_task = seed_task(pool, project, &format!("Competing {label}")).await;
    let competing_request = ModelCallReservationRequest {
        project_id: project,
        task_id: competing_task,
        run_id: None,
        phase: ModelCallPhase::Agent,
        estimate: Some(priced_agent_estimate()),
        reservation_key: format!("s02-settle-race-compete-{label}"),
        ttl: Duration::minutes(30),
        now: now + Duration::seconds(2),
        actor: None,
        unknown_policy: UnknownCostPolicy::default(),
    };
    let competing_pool = pool.clone();
    let competing = tokio::spawn(async move {
        let mut tx = competing_pool.begin().await.expect("competing tx");
        let outcome = reserve_model_call_in_tx(&mut tx, &competing_request).await?;
        tx.commit().await?;
        Ok::<_, BudgetError>(outcome)
    });
    wait_for_lock_wait(
        pool,
        "FROM projects",
        Some(false),
        &format!("{label}: competing admission waiting on settlement project lock"),
    )
    .await;
    release_advisory_lock(&mut pause_conn, pause_key)
        .await
        .expect("release consumption pause lock");
    settle
        .await
        .expect("join settlement")
        .expect("settlement succeeds");
    let competing_outcome = competing
        .await
        .expect("join competing admission")
        .expect("competing admission");
    assert_eq!(
        competing_outcome.decision(),
        CoreDecision::Wait,
        "{label}: competing admission must be denied after settlement uses the last capacity"
    );
    assert!(
        competing_outcome.reservation_id.is_none(),
        "{label}: denied admission must not create a reservation"
    );

    let rows: Vec<(String, i64, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT source, cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE project_id = $1 ORDER BY id ASC",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("settled ledger rows");
    assert_eq!(
        rows,
        vec![(source.to_owned(), 100, 30, 10, true, true)],
        "{label}: original usage must be recorded exactly once"
    );
    let reservation_status: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations WHERE reservation_key = $1",
    )
    .bind(&key)
    .fetch_one(pool)
    .await
    .expect("original reservation status");
    assert_eq!(
        reservation_status,
        ("consumed".to_owned(), Some("completed".to_owned())),
        "{label}: original reservation must be consumed"
    );
    let reservation_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_reservations WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("reservation count");
    assert_eq!(
        reservation_count, 1,
        "{label}: no excess reservation may be created by the competing admission"
    );
    let active_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active reserved total");
    assert_eq!(active_total, 0, "{label}: last capacity must be consumed");
    let spend_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("budget spend events");
    assert_eq!(spend_events, 1, "{label}: one spend event");
    let spend_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("budget spend audits");
    assert_eq!(spend_audits, 1, "{label}: one spend audit");

    // Duplicate delivery of the same settlement remains idempotent: no second ledger row, event
    // or audit, and the original usage stays exactly once.
    let mut tx = pool.begin().await.expect("replay tx");
    if use_run_phase_settlement {
        let usage = RunPhaseUsage::new(source, settlement_usage, true, true);
        let outcomes = record_run_phase_usage_in_tx(
            &mut tx,
            project,
            task,
            run,
            1,
            &[usage],
            settlement_at,
            None,
        )
        .await
        .expect("replay run settlement");
        assert!(outcomes.iter().all(|outcome| outcome.replayed));
    } else {
        let report = ModelCallSettlementReport {
            reservation_key: key.clone(),
            usage: settlement_usage,
            cost_complete: true,
            tokens_complete: true,
            source: Some(source.to_owned()),
            occurred_at: settlement_at,
            actor: None,
        };
        let replay = settle_model_call_report_in_tx(&mut tx, &report)
            .await
            .expect("replay model call settlement");
        assert!(replay.replayed);
        assert_eq!(replay.reservation_status, "consumed");
    }
    tx.commit().await.expect("commit replay");
    let ledger_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("ledger count after replay");
    assert_eq!(
        ledger_count, 1,
        "{label}: duplicate delivery must not duplicate spend"
    );
    let spend_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend total after replay");
    assert_eq!(
        spend_total, 100,
        "{label}: spend must not be lost or double counted"
    );
    let replay_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend events after replay");
    assert_eq!(replay_events, 1, "{label}: replay emits no duplicate event");
    let replay_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("spend audits after replay");
    assert_eq!(replay_audits, 1, "{label}: replay emits no duplicate audit");
}

#[tokio::test]
async fn settlement_of_last_capacity_serializes_with_competing_admission_for_run_reviewer_and_model_call()
 {
    let Some(db) = migrated_test_db_or_skip(
        "settlement_of_last_capacity_serializes_with_competing_admission_for_run_reviewer_and_model_call",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    for (label, phase, source, use_run_phase_settlement) in [
        ("agent-run-phase", ModelCallPhase::Agent, "run_usage", true),
        (
            "reviewer-run-phase",
            ModelCallPhase::Reviewer,
            "reviewer_usage",
            true,
        ),
        (
            "agent-model-call",
            ModelCallPhase::Agent,
            "run_usage",
            false,
        ),
        (
            "reviewer-model-call",
            ModelCallPhase::Reviewer,
            "reviewer_usage",
            false,
        ),
    ] {
        assert_settlement_race_blocks_competing_admission(
            pool,
            label,
            phase,
            source,
            use_run_phase_settlement,
        )
        .await;
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn partial_tokens_are_preserved_and_hub_status_exposes_token_and_task_balances() {
    let Some(db) = migrated_test_db_or_skip(
        "partial_tokens_are_preserved_and_hub_status_exposes_token_and_task_balances",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-partial-tokens").await;
    let now = fixed_now();
    let manager = seed_account(pool, "manager@s02-partial-tokens.test", "member").await;
    p3_04_support::add_membership(pool, project, manager, "manager", manager).await;
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(10_000), Some(1_000)),
                daily_limit: BudgetLimit::new(Some(10_000), Some(1_000)),
                task_limits: vec![TaskBudgetLimitRecord {
                    task_id: task,
                    limit: BudgetLimit::new(Some(1_000), Some(500)),
                }],
                expected_revision: None,
                if_match: None,
            },
            now,
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("limits");
    let run = seed_run(pool, task, 1).await;
    let estimate = estimate_model_call(
        ModelCallPhase::Agent,
        TokenEstimate::new(40, 20),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    );
    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(project, task, Some(run), "agent:partial", estimate, now),
    )
    .await
    .expect("reserve partial call");
    tx.commit().await.expect("commit");

    // Input tokens and cost are known; output tokens are missing and must stay unknown rather
    // than being fabricated as a known zero. Known input consumption is still recorded/counted.
    let mut tx = pool.begin().await.expect("tx");
    settle_model_call_in_tx(
        &mut tx,
        &ModelCallSettlementRequest {
            reservation_key: "agent:partial".to_owned(),
            usage: ReportedUsage {
                input_tokens: Some(120),
                output_tokens: None,
                cost_micros: Some(60),
            },
            source: None,
            occurred_at: now + Duration::seconds(1),
            actor: None,
        },
    )
    .await
    .expect("settle partial call");
    tx.commit().await.expect("commit");

    let row = sqlx::query(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE run_id = $1",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("partial ledger row");
    assert_eq!(row.get::<i64, _>("cost_micros"), 60);
    assert_eq!(row.get::<i64, _>("tokens_in"), 120);
    assert_eq!(row.get::<i64, _>("tokens_out"), 0);
    assert!(row.get::<bool, _>("cost_known"));
    assert!(!row.get::<bool, _>("tokens_known"));

    let status = BudgetStatusService::new(pool.clone())
        .status(project, Some(task), now + Duration::seconds(2))
        .await
        .expect("task status");
    assert_eq!(status.project_spent_tokens, 120);
    assert_eq!(status.project_remaining_tokens, Some(880));
    assert_eq!(status.daily_spent_tokens, 120);
    assert_eq!(status.daily_remaining_tokens, Some(880));
    assert_eq!(status.task_spent_tokens, 120);
    assert_eq!(status.task_remaining_tokens, Some(380));
    assert_eq!(status.task_remaining_micros, Some(940));
    assert_eq!(status.unknown_token_entries, 1);

    let session = login(&app, "manager@s02-partial-tokens.test").await;
    let response = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/budgets/status?task_id={task}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["task_id"], task.to_string());
    assert_eq!(response.body["project_remaining_tokens"], 880);
    // The HTTP endpoint uses the server clock; the fixed test-day spend is outside today's UTC
    // bucket, so daily token capacity is untouched while project/task lifetime totals persist.
    assert_eq!(response.body["daily_remaining_tokens"], 1000);
    assert_eq!(response.body["task_remaining_micros"], 940);
    assert_eq!(response.body["task_remaining_tokens"], 380);
    assert_eq!(response.body["unknown_token_entries"], 1);
}

#[tokio::test]
async fn ai_budget_migration_adds_flags_and_reapplies_idempotently() {
    let Some(db) =
        migrated_test_db_or_skip("ai_budget_migration_adds_flags_and_reapplies_idempotently").await
    else {
        return;
    };
    let pool = db.pool();
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_name = 'budget_reservations'",
    )
    .fetch_all(pool)
    .await
    .expect("columns");
    for column in [
        "phase",
        "cost_known",
        "tokens_known",
        "spend_entry_id",
        "spend_link_provisional",
    ] {
        assert!(
            columns.iter().any(|item| item == column),
            "missing {column}"
        );
    }
    let indexes: Vec<String> =
        sqlx::query_scalar("SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'")
            .fetch_all(pool)
            .await
            .expect("indexes");
    for index in [
        "budget_reservations_run_active_idx",
        "budget_reservations_active_phase_idx",
    ] {
        assert!(indexes.iter().any(|item| item == index), "missing {index}");
    }
    // Guarded DDL can be reapplied safely after embedded migrations.
    sqlx::raw_sql(include_str!(
        "../migrations/0067_ai_budget_reservations.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0067");
    sqlx::raw_sql(include_str!(
        "../migrations/0068_spend_ledger_partial_tokens.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0068");
    sqlx::raw_sql(include_str!(
        "../migrations/0069_spend_ledger_partial_cost.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0069");
    sqlx::raw_sql(include_str!(
        "../migrations/0070_design_generation_budget.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0070");
    sqlx::raw_sql(include_str!(
        "../migrations/0071_model_call_spend_idempotency.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0071");
    sqlx::raw_sql(include_str!(
        "../migrations/0072_budget_reservation_spend_link.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0072");
    sqlx::raw_sql(include_str!(
        "../migrations/0073_budget_reservation_sequence.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0073");
    sqlx::raw_sql(include_str!(
        "../migrations/0074_budget_spend_link_provisional.sql"
    ))
    .execute(pool)
    .await
    .expect("reapply 0074");
    let ledger_index: String = sqlx::query_scalar(
        "SELECT indexdef::text FROM pg_indexes \
         WHERE schemaname = 'public' AND indexname = 'spend_ledger_run_attempt_source_key'",
    )
    .fetch_one(pool)
    .await
    .expect("ledger source index");
    assert!(
        ledger_index.contains("model-call:%"),
        "model-call spend rows must be excluded from the run/attempt/source unique index"
    );
    db.run_migrations().await.expect("migrations rerun");
}

#[tokio::test]
async fn conflicting_reservation_key_reuse_is_rejected_without_consuming_capacity() {
    let Some(db) = migrated_test_db_or_skip(
        "conflicting_reservation_key_reuse_is_rejected_without_consuming_capacity",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-key-conflict").await;
    let other_task = seed_task(pool, project, "Other key-conflict task").await;
    let run = seed_run(pool, task, 1).await;
    let now = fixed_now();
    set_limits(pool, project, Some(1_000), now).await;

    let original = reservation_request(
        project,
        task,
        Some(run),
        "agent:conflict",
        priced_agent_estimate(),
        now,
    );
    let mut tx = pool.begin().await.expect("tx");
    let first = reserve_model_call_in_tx(&mut tx, &original)
        .await
        .expect("initial reserve");
    tx.commit().await.expect("commit");
    assert_eq!(first.decision(), CoreDecision::Allow);
    let reservation_id = first.reservation_id.expect("reservation id");

    // Same key with a different reservation amount is a conflicting payload, not an idempotent
    // replay and must not create a second row or replace the stored reservation.
    let conflicting_estimate = estimate_model_call(
        ModelCallPhase::Agent,
        TokenEstimate::new(80, 40),
        Some(ModelPrice::new(1_000_000, 1_000_000)),
    );
    assert_eq!(conflicting_estimate.cost_micros, Some(120));
    let mut tx = pool.begin().await.expect("tx");
    let conflict = reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            Some(run),
            "agent:conflict",
            conflicting_estimate,
            now,
        ),
    )
    .await
    .expect_err("conflicting amount must be rejected");
    tx.rollback().await.expect("rollback");
    assert!(
        matches!(conflict, BudgetError::IdempotencyConflict(_)),
        "{conflict:?}"
    );

    // Same key with a different phase is also rejected.
    let mut phase_conflict = original.clone();
    phase_conflict.phase = ModelCallPhase::Reviewer;
    let mut tx = pool.begin().await.expect("tx");
    let conflict = reserve_model_call_in_tx(&mut tx, &phase_conflict)
        .await
        .expect_err("conflicting phase must be rejected");
    tx.rollback().await.expect("rollback");
    assert!(
        matches!(conflict, BudgetError::IdempotencyConflict(_)),
        "{conflict:?}"
    );

    // Same key reused for another task or run is rejected as a conflict.
    let mut tx = pool.begin().await.expect("tx");
    let conflict = reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            other_task,
            None,
            "agent:conflict",
            priced_agent_estimate(),
            now,
        ),
    )
    .await
    .expect_err("different task must be rejected");
    tx.rollback().await.expect("rollback");
    assert!(matches!(conflict, BudgetError::Conflict(_)), "{conflict:?}");
    let other_run = seed_run(pool, task, 2).await;
    let mut tx = pool.begin().await.expect("tx");
    let conflict = reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            Some(other_run),
            "agent:conflict",
            priced_agent_estimate(),
            now,
        ),
    )
    .await
    .expect_err("different run must be rejected");
    tx.rollback().await.expect("rollback");
    assert!(matches!(conflict, BudgetError::Conflict(_)), "{conflict:?}");

    // The original row is untouched; an identical replay still reuses it idempotently.
    let rows: Vec<(Uuid, String, String, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT id, status, phase, cost_micros, tokens, cost_known, tokens_known \
         FROM budget_reservations WHERE reservation_key = 'agent:conflict'",
    )
    .fetch_all(pool)
    .await
    .expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, reservation_id);
    assert_eq!(rows[0].1, "active");
    assert_eq!(rows[0].2, "agent");
    assert_eq!(rows[0].3, 60);
    assert_eq!(rows[0].4, 60);
    assert!(rows[0].5);
    assert!(rows[0].6);

    let mut tx = pool.begin().await.expect("tx");
    let replay = reserve_model_call_in_tx(&mut tx, &original)
        .await
        .expect("identical replay");
    tx.commit().await.expect("commit");
    assert_eq!(replay.decision(), CoreDecision::Allow);
    assert_eq!(replay.reservation_id, Some(reservation_id));
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE reservation_key = 'agent:conflict'",
    )
    .fetch_one(pool)
    .await
    .expect("count");
    assert_eq!(count, 1);
}

#[tokio::test]
async fn identical_late_delivery_across_utc_midnight_replays_and_preserves_original_bucket() {
    let Some(db) = migrated_test_db_or_skip(
        "identical_late_delivery_across_utc_midnight_replays_and_preserves_original_bucket",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-midnight-replay").await;
    let run = seed_run(pool, task, 1).await;
    let day = time::Date::from_calendar_date(2026, Month::December, 15).expect("date");
    let before_midnight = day.with_hms(23, 59, 30).expect("time").assume_utc();
    set_limits(pool, project, Some(1_000), before_midnight).await;

    let mut tx = pool.begin().await.expect("tx");
    reserve_model_call_in_tx(
        &mut tx,
        &reservation_request(
            project,
            task,
            Some(run),
            "agent:midnight",
            priced_agent_estimate(),
            before_midnight,
        ),
    )
    .await
    .expect("reserve");
    tx.commit().await.expect("commit");

    let first_at = day.with_hms(23, 59, 45).expect("time").assume_utc();
    let settle_first = ModelCallSettlementRequest {
        reservation_key: "agent:midnight".to_owned(),
        usage: ReportedUsage::known(40, 20, 60),
        source: None,
        occurred_at: first_at,
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let first = settle_model_call_in_tx(&mut tx, &settle_first)
        .await
        .expect("first settle");
    tx.commit().await.expect("commit");
    assert!(!first.replayed);
    assert_eq!(first.spend.entry.bucket_date, day);

    // The identical late delivery arrives after UTC midnight. It must replay the original entry
    // (idempotent, no duplicate spend, no extra event/audit) and keep the original daily bucket.
    let after_midnight = day
        .next_day()
        .expect("next day")
        .with_hms(0, 0, 30)
        .expect("time")
        .assume_utc();
    let settle_replay = ModelCallSettlementRequest {
        occurred_at: after_midnight,
        ..settle_first.clone()
    };
    let mut tx = pool.begin().await.expect("tx");
    let replay = settle_model_call_in_tx(&mut tx, &settle_replay)
        .await
        .expect("late replay across midnight");
    tx.commit().await.expect("commit");
    assert!(replay.replayed);
    assert_eq!(replay.spend.entry.id, first.spend.entry.id);
    assert_eq!(replay.spend.entry.bucket_date, day);
    assert_eq!(replay.spend.entry.occurred_at, first_at);
    assert_eq!(replay.spend.entry.cost_micros, 60);

    let rows: Vec<(time::Date, i64)> = sqlx::query_as(
        "SELECT bucket_date, cost_micros FROM spend_ledger WHERE project_id = $1 AND run_id = $2",
    )
    .bind(project)
    .bind(run)
    .fetch_all(pool)
    .await
    .expect("ledger rows");
    assert_eq!(rows, vec![(day, 60)]);
    let next_day_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger \
         WHERE project_id = $1 AND bucket_date = $2",
    )
    .bind(project)
    .bind(day.next_day().expect("next day"))
    .fetch_one(pool)
    .await
    .expect("next day total");
    assert_eq!(
        next_day_total, 0,
        "late replay must not move spend into the next day's bucket"
    );
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("events");
    assert_eq!(events, 1);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'budget.spend_recorded'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audits");
    assert_eq!(audits, 1);
}

#[tokio::test]
async fn insufficient_capacity_creates_no_reservation_and_cannot_authorize_calls() {
    let Some(db) = migrated_test_db_or_skip(
        "insufficient_capacity_creates_no_reservation_and_cannot_authorize_calls",
    )
    .await
    else {
        return;
    };
    let _app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-insufficient").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    // Whole-run estimate is 90 micros; 70 is insufficient for agent + reviewer capacity.
    set_limits(pool, project, Some(70), now).await;
    let worker = seed_worker_at(pool, "s02-insufficient-worker", now).await;
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");

    let commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("commands");
    assert_eq!(
        commands, 0,
        "insufficient capacity must not queue a claimable run command"
    );
    let reservations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_reservations WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("reservations");
    assert_eq!(
        reservations, 0,
        "a waiting admission must not hold reserved capacity"
    );
    let wait_reason: String = sqlx::query_scalar(
        "SELECT reason_code FROM budget_waits WHERE task_id = $1 AND cleared_at IS NULL",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("wait reason");
    assert_eq!(wait_reason, "project_budget_exceeded");

    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim");
    assert!(
        claimed.is_none(),
        "nothing claimable while budget is insufficient"
    );

    let run = seed_run(pool, task, 1).await;
    let mut tx = pool.begin().await.expect("tx");
    assert!(
        !run_phase_reservation_valid_in_tx(&mut tx, project, task, run, "agent", now)
            .await
            .expect("agent validity"),
        "absent reservation cannot authorize agent model call"
    );
    assert!(
        !run_phase_reservation_valid_in_tx(&mut tx, project, task, run, "reviewer", now)
            .await
            .expect("reviewer validity"),
        "absent reservation cannot authorize reviewer model call"
    );
    assert!(
        !model_call_reservation_valid_in_tx(&mut tx, "never-reserved", now)
            .await
            .expect("named call validity"),
        "unknown reservation key cannot authorize a model call"
    );
    tx.commit().await.expect("commit");
}

#[tokio::test]
async fn agent_only_reservation_cannot_authorize_reviewer_phase_checkpoint() {
    let Some(db) = migrated_test_db_or_skip(
        "agent_only_reservation_cannot_authorize_reviewer_phase_checkpoint",
    )
    .await
    else {
        return;
    };
    let _app = TestApp::new(&db);
    let pool = db.pool();
    let (_owner, project, task) = seed_project_task(pool, "s02-phase-checkpoint").await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    set_limits(pool, project, Some(1_000), now).await;
    let worker = seed_worker_at(pool, "s02-phase-worker", now).await;
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let run_id = claimed.run.as_ref().expect("run").id;

    // Simulate a reservation that only covers the agent phase: it must authorize the agent
    // checkpoint but never the reviewer checkpoint.
    let updated = sqlx::query(
        "UPDATE budget_reservations SET phase = 'agent' \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3 AND status = 'active'",
    )
    .bind(project)
    .bind(task)
    .bind(run_id)
    .execute(pool)
    .await
    .expect("phase update")
    .rows_affected();
    assert_eq!(updated, 1);

    let renewal = |at: OffsetDateTime| RenewLeaseRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        extend_ms: Some(60_000),
        now: at,
    };
    queue
        .renew_lease_with_phase(&renewal(now + Duration::seconds(5)), Some("agent"))
        .await
        .expect("agent checkpoint allowed by agent reservation");
    let lease_before: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .expect("lease before");
    let error = queue
        .renew_lease_with_phase(&renewal(now + Duration::seconds(6)), Some("reviewer"))
        .await
        .expect_err("reviewer checkpoint must reject agent-only reservation");
    assert!(matches!(error, QueueError::LeaseLost), "{error:?}");
    let lease_after: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .expect("lease after");
    assert_eq!(
        lease_after, lease_before,
        "rejected reviewer checkpoint must not extend the lease"
    );
    let still_active: String = sqlx::query_scalar(
        "SELECT status FROM budget_reservations WHERE project_id = $1 AND task_id = $2 \
         AND run_id = $3 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .bind(task)
    .bind(run_id)
    .fetch_one(pool)
    .await
    .expect("reservation status");
    assert_eq!(still_active, "active");

    // A whole-run reservation covers the reviewer phase and authorizes the checkpoint.
    sqlx::query(
        "UPDATE budget_reservations SET phase = 'run' \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3 AND status = 'active'",
    )
    .bind(project)
    .bind(task)
    .bind(run_id)
    .execute(pool)
    .await
    .expect("restore phase");
    queue
        .renew_lease_with_phase(&renewal(now + Duration::seconds(7)), Some("reviewer"))
        .await
        .expect("whole-run reservation authorizes reviewer phase");
}

async fn seed_competing_audit_task(pool: &PgPool, project: Uuid, label: &str) -> Uuid {
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status) \
         VALUES ($1, $2, $3, 'audit', 'ready')",
    )
    .bind(task)
    .bind(project)
    .bind(format!("Competing audit task {label}"))
    .execute(pool)
    .await
    .expect("competing audit task");
    task
}

struct RunPhaseRaceSetup {
    project: Uuid,
    task: Uuid,
    worker: Uuid,
    run_id: Uuid,
    claimed: atrium_server::queue::ClaimedCommand,
    renewal_at: OffsetDateTime,
    competing_at: OffsetDateTime,
    original_lease_expiry: OffsetDateTime,
}

async fn seed_run_phase_race(
    pool: &PgPool,
    slug: &str,
    with_trigger: bool,
) -> (
    RunPhaseRaceSetup,
    Option<(i64, sqlx::pool::PoolConnection<Postgres>)>,
) {
    let (_owner, project, task) = seed_project_task(pool, slug).await;
    let now = fixed_now();
    configure_priced_ai_budget(pool, project).await;
    // Whole-run estimate is 90 micros; an audit competitor needs 60, so only one fits.
    set_limits(pool, project, Some(90), now).await;
    let worker = seed_worker_at(pool, &format!("{slug}-worker"), now).await;
    SupervisorService::new(pool.clone())
        .tick(now)
        .await
        .expect("supervisor tick");
    let queue = QueueService::new(pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(1),
        })
        .await
        .expect("claim")
        .expect("claimed run");
    let run_id = claimed.run.as_ref().expect("run").id;
    let reservation_expiry = now + Duration::seconds(61);
    let updated = sqlx::query(
        "UPDATE budget_reservations SET expires_at = $2 \
         WHERE project_id = $1 AND task_id = $3 AND run_id = $4 AND status = 'active'",
    )
    .bind(project)
    .bind(reservation_expiry)
    .bind(task)
    .bind(run_id)
    .execute(pool)
    .await
    .expect("shorten reservation expiry")
    .rows_affected();
    assert_eq!(updated, 1);
    let original_lease_expiry: OffsetDateTime =
        sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(pool)
            .await
            .expect("original lease expiry");
    let renewal_at = now + Duration::seconds(30);
    let competing_at = now + Duration::seconds(81);
    assert!(original_lease_expiry > renewal_at);
    assert!(competing_at > reservation_expiry);
    let pause = if with_trigger {
        let key = install_reservation_expiry_pause_trigger(pool)
            .await
            .expect("install expiry pause trigger");
        let conn = acquire_advisory_lock(pool, key)
            .await
            .expect("hold expiry pause lock");
        Some((key, conn))
    } else {
        None
    };
    (
        RunPhaseRaceSetup {
            project,
            task,
            worker,
            run_id,
            claimed,
            renewal_at,
            competing_at,
            original_lease_expiry,
        },
        pause,
    )
}

async fn assert_run_phase_race_loser_capacity(
    pool: &PgPool,
    setup: &RunPhaseRaceSetup,
    competing_task: Uuid,
) {
    let original_reservation: (String, Option<String>) = sqlx::query_as(
        "SELECT status, released_reason FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(setup.project)
    .bind(setup.task)
    .bind(setup.run_id)
    .fetch_one(pool)
    .await
    .expect("original run reservation");
    assert_eq!(
        original_reservation,
        ("released".to_owned(), Some("expired".to_owned()))
    );
    let active: Vec<(String, Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT phase, task_id, cost_micros FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active' ORDER BY created_at ASC, id ASC",
    )
    .bind(setup.project)
    .fetch_all(pool)
    .await
    .expect("active reservations");
    assert_eq!(
        active,
        vec![("run".to_owned(), Some(competing_task), 60)],
        "only the competing admission may retain capacity"
    );
    let uncertain: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active'",
    )
    .bind(setup.project)
    .fetch_one(pool)
    .await
    .expect("active reserved total");
    assert!(uncertain <= 90, "capacity must stay within project limit");
}

#[tokio::test]
async fn model_phase_waits_for_budget_writers_before_locking_evidence_or_reservations() {
    let Some(db) = migrated_test_db_or_skip("s02_phase_lock_order").await else {
        return;
    };
    let pool = db.pool();
    let (setup, _) = seed_run_phase_race(pool, "s02-phase-order", false).await;
    let queue = QueueService::new(pool.clone());
    for phase in ["agent", "reviewer"] {
        let renewal = RenewLeaseRequest {
            command_id: setup.claimed.command.id,
            worker_id: setup.worker,
            lease_id: setup.claimed.lease_id,
            lease_token: setup.claimed.lease_token.clone(),
            extend_ms: Some(120_000),
            now: setup.renewal_at,
        };
        let granted = support::db::with_project_reader(
            pool,
            setup.project,
            setup.task,
            Box::pin(queue.renew_lease_with_phase(&renewal, Some(phase))),
        )
        .await
        .unwrap();
        let covered: bool = sqlx::query_scalar(
            "SELECT b.status='active' AND b.expires_at>=c.lease_expires_at AND c.lease_expires_at=$2
             FROM worker_commands c JOIN budget_reservations b ON b.run_id=c.run_id
             WHERE c.id=$1 AND b.phase='run'",
        ).bind(renewal.command_id).bind(granted.expires_at).fetch_one(pool).await.unwrap();
        assert!(covered, "phase {phase} lost its budget coverage");
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn concurrent_expiry_competing_admission_blocks_run_phase_authorization() {
    let Some(db) = migrated_test_db_or_skip(
        "concurrent_expiry_competing_admission_blocks_run_phase_authorization",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    for (index, phase) in ["agent", "reviewer"].into_iter().enumerate() {
        let (setup, pause) =
            seed_run_phase_race(pool, &format!("s02-phase-race-lose-{index}"), false).await;
        assert!(pause.is_none());
        let competing_task =
            seed_competing_audit_task(pool, setup.project, &format!("phase lose {phase}")).await;
        let mut competing_tx = pool.begin().await.expect("competing tx");
        let competing_outcome = ensure_run_admission_reservation_in_tx(
            &mut competing_tx,
            setup.project,
            competing_task,
            setup.competing_at,
        )
        .await
        .expect("competing admission");
        assert_eq!(competing_outcome, CoreDecision::Allow);
        let renewal = RenewLeaseRequest {
            command_id: setup.claimed.command.id,
            worker_id: setup.worker,
            lease_id: setup.claimed.lease_id,
            lease_token: setup.claimed.lease_token.clone(),
            extend_ms: Some(120_000),
            now: setup.renewal_at,
        };
        let queue = QueueService::new(pool.clone());
        let wait_pool = pool.clone();
        let (renewal_result, ()) = tokio::join!(
            queue.renew_lease_with_phase(&renewal, Some(phase)),
            async move {
                wait_for_lock_wait(
                    &wait_pool,
                    "FROM projects",
                    Some(false),
                    "run phase authorization racing expiry",
                )
                .await;
                competing_tx
                    .commit()
                    .await
                    .expect("commit competing admission");
            }
        );
        let error = renewal_result.expect_err("phase authorization must lose to expiry");
        assert!(matches!(error, QueueError::LeaseLost), "{phase}: {error:?}");
        let lease_after: OffsetDateTime =
            sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
                .bind(setup.claimed.command.id)
                .fetch_one(pool)
                .await
                .expect("lease after rejected phase authorization");
        assert_eq!(
            lease_after, setup.original_lease_expiry,
            "{phase}: rejected authorization must not extend the lease"
        );
        assert_run_phase_race_loser_capacity(pool, &setup, competing_task).await;
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn run_phase_authorization_winning_expiry_race_keeps_reservation_covering_lease() {
    let Some(db) = migrated_test_db_or_skip(
        "run_phase_authorization_winning_expiry_race_keeps_reservation_covering_lease",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    for (index, phase) in ["agent", "reviewer"].into_iter().enumerate() {
        let (setup, pause) =
            seed_run_phase_race(pool, &format!("s02-phase-race-win-{index}"), true).await;
        let (pause_key, mut pause_conn) = pause.expect("pause trigger");
        let competing_task =
            seed_competing_audit_task(pool, setup.project, &format!("phase win {phase}")).await;
        let renewal = RenewLeaseRequest {
            command_id: setup.claimed.command.id,
            worker_id: setup.worker,
            lease_id: setup.claimed.lease_id,
            lease_token: setup.claimed.lease_token.clone(),
            extend_ms: Some(120_000),
            now: setup.renewal_at,
        };
        let queue = QueueService::new(pool.clone());
        let start = Arc::new(Notify::new());
        let start_competing = Arc::clone(&start);
        let competing_pool = pool.clone();
        let wait_pool = pool.clone();
        let project = setup.project;
        let competing_at = setup.competing_at;
        let (renewal_result, competing_outcome, ()) = tokio::join!(
            queue.renew_lease_with_phase(&renewal, Some(phase)),
            async move {
                start_competing.notified().await;
                let mut tx = competing_pool.begin().await.expect("competing tx");
                let outcome = ensure_run_admission_reservation_in_tx(
                    &mut tx,
                    project,
                    competing_task,
                    competing_at,
                )
                .await
                .expect("competing admission");
                tx.commit().await.expect("commit competing admission");
                outcome
            },
            async {
                wait_for_lock_wait(
                    &wait_pool,
                    "budget_reservations",
                    Some(true),
                    "paused run phase extension",
                )
                .await;
                start.notify_one();
                wait_for_lock_wait(
                    &wait_pool,
                    "FROM projects",
                    Some(false),
                    "competing admission waiting on the authorizing project",
                )
                .await;
                release_advisory_lock(&mut pause_conn, pause_key)
                    .await
                    .expect("release expiry pause");
            }
        );
        let renewal = renewal_result.expect("winning phase authorization");
        let expected_lease_expiry = setup.renewal_at + Duration::seconds(120);
        assert_eq!(
            renewal.expires_at, expected_lease_expiry,
            "{phase}: renewed lease expiry"
        );
        let lease_after: OffsetDateTime =
            sqlx::query_scalar("SELECT lease_expires_at FROM worker_commands WHERE id = $1")
                .bind(setup.claimed.command.id)
                .fetch_one(pool)
                .await
                .expect("renewed lease expiry");
        assert_eq!(lease_after, expected_lease_expiry, "{phase}");
        let reservation: (String, Option<OffsetDateTime>) = sqlx::query_as(
            "SELECT status, expires_at FROM budget_reservations \
             WHERE project_id = $1 AND task_id = $2 AND run_id = $3 \
               AND status = 'active' ORDER BY created_at DESC LIMIT 1",
        )
        .bind(setup.project)
        .bind(setup.task)
        .bind(setup.run_id)
        .fetch_one(pool)
        .await
        .expect("active run reservation covering lease");
        assert_eq!(reservation.0, "active", "{phase}");
        assert_eq!(
            reservation.1,
            Some(expected_lease_expiry),
            "{phase}: successful authorization must retain an active reservation covering its lease"
        );
        assert_eq!(competing_outcome, CoreDecision::Wait);
        let competing_reservations: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM budget_reservations WHERE task_id = $1 AND status = 'active'",
        )
        .bind(competing_task)
        .fetch_one(pool)
        .await
        .expect("competing reservations");
        assert_eq!(competing_reservations, 0);
        let active: Vec<(String, Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT phase, task_id, cost_micros FROM budget_reservations \
             WHERE project_id = $1 AND status = 'active' ORDER BY created_at ASC, id ASC",
        )
        .bind(setup.project)
        .fetch_all(pool)
        .await
        .expect("active reservations");
        assert_eq!(
            active,
            vec![("run".to_owned(), Some(setup.task), 90)],
            "{phase}: only the authorized run reservation holds capacity"
        );
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn run_phase_renewal_does_not_extend_expired_rows_in_mixed_expiry_set() {
    let Some(db) = migrated_test_db_or_skip(
        "run_phase_renewal_does_not_extend_expired_rows_in_mixed_expiry_set",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (setup, pause) = seed_run_phase_race(pool, "s02-mixed-expiry", false).await;
    assert!(pause.is_none());
    let original_reservation: Uuid = sqlx::query_scalar(
        "SELECT id FROM budget_reservations \
         WHERE project_id = $1 AND task_id = $2 AND run_id = $3 AND status = 'active'",
    )
    .bind(setup.project)
    .bind(setup.task)
    .bind(setup.run_id)
    .fetch_one(pool)
    .await
    .expect("original run reservation");
    let expired_reservation = Uuid::now_v7();
    let expired_at = setup.renewal_at - Duration::seconds(10);
    sqlx::query(
        "INSERT INTO budget_reservations \
         (id, project_id, task_id, run_id, reservation_key, phase, expires_at) \
         VALUES ($1, $2, $3, $4, $5, 'run', $6)",
    )
    .bind(expired_reservation)
    .bind(setup.project)
    .bind(setup.task)
    .bind(setup.run_id)
    .bind(format!("mixed-expiry:{}", Uuid::now_v7()))
    .bind(expired_at)
    .execute(pool)
    .await
    .expect("insert expired active mixed reservation");

    let renewal = RenewLeaseRequest {
        command_id: setup.claimed.command.id,
        worker_id: setup.worker,
        lease_id: setup.claimed.lease_id,
        lease_token: setup.claimed.lease_token.clone(),
        extend_ms: Some(120_000),
        now: setup.renewal_at,
    };
    let renewed = QueueService::new(pool.clone())
        .renew_lease_with_phase(&renewal, Some("agent"))
        .await
        .expect("live reservation still authorizes the renewal");
    assert_eq!(
        renewed.expires_at,
        setup.renewal_at + Duration::seconds(120)
    );
    let live_row: (String, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT status, expires_at FROM budget_reservations WHERE id = $1")
            .bind(original_reservation)
            .fetch_one(pool)
            .await
            .expect("live reservation row");
    assert_eq!(live_row.0, "active");
    assert_eq!(live_row.1, Some(renewed.expires_at));
    let expired_row: (String, Option<String>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, released_reason, expires_at FROM budget_reservations WHERE id = $1",
    )
    .bind(expired_reservation)
    .fetch_one(pool)
    .await
    .expect("expired mixed reservation row");
    assert_eq!(
        expired_row,
        (
            "released".to_owned(),
            Some("expired".to_owned()),
            Some(expired_at)
        ),
        "renewal must not extend or reactivate an expired row in a mixed-expiry set"
    );
    let active_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM budget_reservations \
         WHERE project_id = $1 AND run_id = $2 AND status = 'active'",
    )
    .bind(setup.project)
    .bind(setup.run_id)
    .fetch_all(pool)
    .await
    .expect("active reservation ids");
    assert_eq!(active_ids, vec![original_reservation]);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn design_generation_estimate_preserves_unknown_vs_explicit_zero_price() {
    let Some(db) = migrated_test_db_or_skip(
        "design_generation_estimate_preserves_unknown_vs_explicit_zero_price",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_owner, project, _task) = seed_project_task(pool, "s02-design-estimate").await;
    let mut tx = pool.begin().await.expect("tx");
    let unknown = estimate_design_generation_in_tx(&mut tx, project)
        .await
        .expect("unknown price estimate");
    tx.commit().await.expect("commit");
    assert_eq!(unknown.cost_micros, None);
    assert!(!unknown.cost_known());
    assert!(unknown.tokens_known);
    assert_eq!(
        unknown.tokens, DEFAULT_AGENT_TOKEN_ESTIMATE,
        "default agent estimate is used for the designer model call"
    );

    sqlx::query("UPDATE projects SET settings = $1::jsonb WHERE id = $2")
        .bind(
            json!({
                "ai_budget": {
                    "agent_input_tokens": 40,
                    "agent_output_tokens": 20,
                    "pricing": {
                        "input_micros_per_million_tokens": 0,
                        "output_micros_per_million_tokens": 0
                    }
                }
            })
            .to_string(),
        )
        .bind(project)
        .execute(pool)
        .await
        .expect("zero price settings");
    let mut tx = pool.begin().await.expect("tx");
    let zero = estimate_design_generation_in_tx(&mut tx, project)
        .await
        .expect("zero price estimate");
    tx.commit().await.expect("commit");
    assert_eq!(zero.cost_micros, Some(0));
    assert!(
        zero.cost_known(),
        "explicit zero price is known zero, not unknown"
    );
    assert_eq!(zero.reservation_amount().cost_micros, 0);
}
