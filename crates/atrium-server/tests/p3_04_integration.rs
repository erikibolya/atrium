//! P3-04 integration tests with the P2-06 run completion hook: worker usage records spend once
//! transactionally, gates the next task, keeps over-budget tasks Ready without attempts, and
//! temporary boosts feed bounded project capacity.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p3_04_support;
mod support;

use std::sync::Arc;

use atrium_contracts::budgets::BoostKind as WireBoostKind;
use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::ReviewVerdict as WireVerdict;
use atrium_contracts::worker::{
    AgentRunStats, CommitSummary, ReviewerOutcome, RunTaskResult, VerifyEvidence,
};
use atrium_core::TaskKind;
use atrium_core::budget::{BudgetGateDecision as CoreDecision, BudgetLimit, UnknownCostPolicy};
use atrium_server::budgets::{
    BoostService, BudgetActor, BudgetGateService, BudgetLimitService, BudgetSpendCompletionHook,
    GateRequest, GrantBoostInput, ReplaceBudgetLimitsInput, TaskBudgetLimitRecord,
};
use atrium_server::queue::{
    ClaimContext, ClaimedCommand, CommandCompletionStatus, CommandKind, CompleteCommandRequest,
    CreateTaskInput, QueueActor, QueueService, QueueTaskRequest,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use p3_04_support::{TestApp, seed_project, seed_worker};
use support::db::migrated_test_db_or_skip;

fn sample_usage(cost_micros: u64) -> TokenUsage {
    TokenUsage {
        input_tokens: 100,
        output_tokens: 50,
        cost_micros,
    }
}

fn approve_result(task_id: Uuid, agent_usage: Option<TokenUsage>) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some(format!("atrium/task-{task_id}")),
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
            session_id: Some("ses_p304".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(50),
            usage: agent_usage.unwrap_or(TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cost_micros: 0,
            }),
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(ReviewerOutcome {
            verdict: Some(WireVerdict::Approve),
            findings: Vec::new(),
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_p304".to_owned()),
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed task".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    }
}

async fn create_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'P304 Int User')")
        .bind(account)
        .bind(format!("{slug}@example.test"))
        .execute(pool)
        .await
        .expect("account");
    let project = seed_project(pool, slug, account).await;
    sqlx::query("UPDATE projects SET verify_command = 'verify.sh' WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("verify command");
    (account, project)
}

async fn queue_and_claim(
    service: &QueueService,
    worker: Uuid,
    project: Uuid,
    account: Uuid,
    title: &str,
    now: OffsetDateTime,
) -> (Uuid, ClaimedCommand) {
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("P304 integration task".to_owned()),
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: Some("Verify passes and reviewer approves.".to_owned()),
            retry_guidance: None,
            actor: QueueActor::User(account),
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
            actor: QueueActor::User(account),
            now: now + Duration::seconds(1),
        })
        .await
        .expect("queue task");
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: now + Duration::seconds(2),
        })
        .await
        .expect("claim")
        .expect("claimed");
    (task.id, claimed)
}

async fn complete_claimed(
    service: &QueueService,
    hook: &dyn atrium_server::queue::CommandCompletionHook,
    task_id: Uuid,
    claimed: &ClaimedCommand,
    usage: Option<TokenUsage>,
    agent_usage: Option<TokenUsage>,
    now: OffsetDateTime,
) -> atrium_server::queue::CompletionOutcome {
    let result = approve_result(task_id, agent_usage);
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: claimed.command.worker_id.expect("worker"),
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(result).expect("result")),
                error: None,
                usage: usage.map(|value| serde_json::to_value(value).expect("usage")),
                artifacts: Vec::new(),
                started_at: claimed.command.started_at.or(Some(now)),
                finished_at: Some(now),
                now,
            },
            hook,
        )
        .await
        .expect("complete run")
}

async fn make_ready_task(pool: &PgPool, project: Uuid, title: &str) -> Uuid {
    let task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, $3, 'ready')")
        .bind(task)
        .bind(project)
        .bind(title)
        .execute(pool)
        .await
        .expect("ready task");
    task
}

#[tokio::test]
async fn p2_06_completion_usage_records_spend_once_and_gates_next_task() {
    let Some(db) =
        migrated_test_db_or_skip("p2_06_completion_usage_records_spend_once_and_gates_next_task")
            .await
    else {
        return;
    };
    let app = TestApp::with_completion_hook(&db, Arc::new(BudgetSpendCompletionHook::new()));
    let pool = db.pool();
    let (account, project) = create_project(pool, "p304-completion").await;
    // Runs awaiting human approval stay active and occupy their assigned agent; add a third
    // programmer so the three sequential tasks in this budget test are not agent-capacity gated.
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status) \
         VALUES ($1, $2, 'programmer', 'Extra P304 Programmer', 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .execute(pool)
    .await
    .expect("insert extra programmer");
    let worker = seed_worker(pool, "p304-completion-worker").await;
    let service = QueueService::new(pool.clone());
    let now = OffsetDateTime::now_utc() - Duration::minutes(30);
    let limits = BudgetLimitService::new(pool.clone());
    limits
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(100_000), None),
                daily_limit: BudgetLimit::UNLIMITED,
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

    // First run completes with envelope usage 60_000 (agent usage different to prove priority).
    let (task_one, claimed_one) =
        queue_and_claim(&service, worker, project, account, "Run one", now).await;
    let completed = complete_claimed(
        &service,
        app.state.worker_completion_hook(),
        task_one,
        &claimed_one,
        Some(sample_usage(60_000)),
        Some(sample_usage(999_999)),
        now + Duration::seconds(5),
    )
    .await;
    assert!(!completed.replayed);

    let ledger_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("ledger rows");
    assert_eq!(ledger_rows, 1);
    let row = sqlx::query(
        "SELECT source, cost_micros, tokens_in, tokens_out, cost_known, tokens_known, bucket_date::text AS bucket \
         FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("ledger row");
    assert_eq!(row.get::<String, _>("source"), "run_usage");
    assert_eq!(row.get::<i64, _>("cost_micros"), 60_000);
    assert_eq!(row.get::<i64, _>("tokens_in"), 100);
    assert_eq!(row.get::<i64, _>("tokens_out"), 50);
    assert!(row.get::<bool, _>("cost_known"));
    assert!(row.get::<bool, _>("tokens_known"));
    let expected_bucket =
        atrium_core::budget::utc_day_bucket((now + Duration::seconds(5)).unix_timestamp() * 1000)
            .to_string();
    assert_eq!(row.get::<String, _>("bucket"), expected_bucket);
    // P2 run cost_usd and reconciled cost_micros agree after completion.
    let run_row = sqlx::query(
        "SELECT cost_usd::double precision AS cost_usd, cost_micros \
         FROM runs WHERE id = $1",
    )
    .bind(claimed_one.run.as_ref().expect("run").id)
    .fetch_one(pool)
    .await
    .expect("run row");
    assert!((run_row.get::<f64, _>("cost_usd") - 0.06).abs() < 1e-9);
    assert_eq!(run_row.get::<Option<i64>, _>("cost_micros"), Some(60_000));

    // Duplicate result replay (same payload) is idempotent and records no second spend/event.
    let replay_result = approve_result(task_one, Some(sample_usage(999_999)));
    let replay = service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed_one.command.id,
                worker_id: claimed_one.command.worker_id.expect("worker"),
                lease_id: claimed_one.lease_id,
                lease_token: claimed_one.lease_token.clone(),
                idempotency_key: Some(claimed_one.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(replay_result).expect("result")),
                error: None,
                usage: Some(serde_json::to_value(sample_usage(60_000)).expect("usage")),
                artifacts: Vec::new(),
                started_at: claimed_one
                    .command
                    .started_at
                    .or(Some(now + Duration::seconds(5))),
                finished_at: Some(now + Duration::seconds(5)),
                now: now + Duration::seconds(6),
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("replay completion");
    assert!(replay.replayed);
    let ledger_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("ledger rows after replay");
    assert_eq!(ledger_rows, 1);

    // Gate next task: 60k recorded against 100k project limit => Allow.
    let gate = BudgetGateService::new(pool.clone());
    let next_task = make_ready_task(pool, project, "Next task one").await;
    let allowed = gate
        .evaluate_gate(&GateRequest::new(project, now + Duration::seconds(10)).with_task(next_task))
        .await
        .expect("gate allow");
    assert_eq!(allowed.decision(), CoreDecision::Allow);
    assert_eq!(allowed.spend.project_total.cost_micros, 60_000);
    assert_eq!(allowed.evaluation.remaining.project_micros, Some(40_000));

    // Second run adds 50k => total 110k > 100k. Next task waits Ready with zero attempts.
    let (task_two, claimed_two) = queue_and_claim(
        &service,
        worker,
        project,
        account,
        "Run two",
        now + Duration::seconds(7),
    )
    .await;
    complete_claimed(
        &service,
        app.state.worker_completion_hook(),
        task_two,
        &claimed_two,
        Some(sample_usage(50_000)),
        None,
        now + Duration::seconds(12),
    )
    .await;
    let ledger_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("ledger total");
    assert_eq!(ledger_total, 110_000);

    let waiting_task = make_ready_task(pool, project, "Next task two").await;
    let waited = gate
        .evaluate_gate(
            &GateRequest::new(project, now + Duration::seconds(15)).with_task(waiting_task),
        )
        .await
        .expect("gate wait");
    assert_eq!(waited.decision(), CoreDecision::Wait);
    assert!(waited.wait_started);
    let task_row = sqlx::query("SELECT status, attempts_used FROM tasks WHERE id = $1")
        .bind(waiting_task)
        .fetch_one(pool)
        .await
        .expect("task row");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(task_row.get::<i32, _>("attempts_used"), 0);
    let queued_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND status = 'queued'",
    )
    .bind(waiting_task)
    .fetch_one(pool)
    .await
    .expect("queued count");
    assert_eq!(queued_commands, 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.wait_started'",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("wait events"),
        1
    );

    // Raising the budget reconciles the wait and allows the task.
    limits
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(200_000), None),
                daily_limit: BudgetLimit::UNLIMITED,
                task_limits: Vec::new(),
                expected_revision: Some(2),
                if_match: None,
            },
            now + Duration::seconds(20),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("raise budget");
    let allowed_again = gate
        .evaluate_gate(
            &GateRequest::new(project, now + Duration::seconds(21)).with_task(waiting_task),
        )
        .await
        .expect("gate allow after raise");
    assert_eq!(allowed_again.decision(), CoreDecision::Allow);
    assert!(!allowed_again.wait_started);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.wait_cleared'",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("cleared events"),
        1
    );

    // Missing usage in a completion records an honest unknown row (no fabricated cost).
    let (task_three, claimed_three) = queue_and_claim(
        &service,
        worker,
        project,
        account,
        "Run three unknown",
        now + Duration::seconds(25),
    )
    .await;
    let mut no_usage_result = approve_result(task_three, None);
    no_usage_result.agent = None;
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed_three.command.id,
                worker_id: claimed_three.command.worker_id.expect("worker"),
                lease_id: claimed_three.lease_id,
                lease_token: claimed_three.lease_token.clone(),
                idempotency_key: Some(claimed_three.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(no_usage_result).expect("result")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed_three
                    .command
                    .started_at
                    .or(Some(now + Duration::seconds(27))),
                finished_at: Some(now + Duration::seconds(30)),
                now: now + Duration::seconds(30),
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete without usage");
    let unknown_row = sqlx::query(
        "SELECT cost_micros, tokens_in, tokens_out, cost_known, tokens_known \
         FROM spend_ledger WHERE project_id = $1 AND run_id = $2",
    )
    .bind(project)
    .bind(claimed_three.run.as_ref().expect("run").id)
    .fetch_one(pool)
    .await
    .expect("unknown row");
    assert_eq!(unknown_row.get::<i64, _>("cost_micros"), 0);
    assert!(!unknown_row.get::<bool, _>("cost_known"));
    assert!(!unknown_row.get::<bool, _>("tokens_known"));
    let unknown_task = make_ready_task(pool, project, "Unknown policy task").await;
    let mut unknown_request =
        GateRequest::new(project, now + Duration::seconds(35)).with_task(unknown_task);
    unknown_request.unknown_policy = UnknownCostPolicy::Wait;
    let unknown_wait = gate
        .evaluate_gate(&unknown_request)
        .await
        .expect("unknown wait");
    assert_eq!(unknown_wait.decision(), CoreDecision::Wait);
    assert_eq!(unknown_wait.evaluation.unknown_cost_entries, 1);
    assert_eq!(unknown_wait.evaluation.unknown_token_entries, 1);
}

#[tokio::test]
async fn temporary_boost_feeds_bounded_capacity_and_expiry_releases_it() {
    let Some(db) =
        migrated_test_db_or_skip("temporary_boost_feeds_bounded_capacity_and_expiry_releases_it")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project_a) = create_project(pool, "p304-cap-a").await;
    let (_other, project_b) = create_project(pool, "p304-cap-b").await;
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("time");
    let boosts = BoostService::new(pool.clone());
    let grant = GrantBoostInput {
        project_id: project_a,
        kind: WireBoostKind::CapacitySlots,
        slots: 4,
        starts_at: now,
        expires_at: now + Duration::hours(1),
        reason: Some("Capacity crunch".to_owned()),
        created_by: Some(account),
        now,
        actor: BudgetActor::user(account, None, None),
    };
    let boost = boosts.grant_boost(&grant).await.expect("grant");
    let (allocation_a, summary_a) = boosts
        .active_capacity(project_a, 2, 4, now + Duration::minutes(1))
        .await
        .expect("capacity a");
    assert_eq!(summary_a.active_slots, 4);
    assert_eq!(allocation_a.total_capacity, 4);
    assert_eq!(allocation_a.granted_slots, 2);
    assert!(allocation_a.capped);
    let (allocation_b, summary_b) = boosts
        .active_capacity(project_b, 2, 4, now + Duration::minutes(1))
        .await
        .expect("capacity b");
    assert_eq!(summary_b.active_slots, 0);
    assert_eq!(allocation_b.total_capacity, 2);
    assert_eq!(allocation_b.granted_slots, 0);

    // Gate carries active boost slots for the project.
    let gate = BudgetGateService::new(pool.clone());
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 'Boost gate', 'ready')",
    )
    .bind(task)
    .bind(project_a)
    .execute(pool)
    .await
    .expect("task");
    let outcome = gate
        .evaluate_gate(&GateRequest::new(project_a, now + Duration::minutes(1)).with_task(task))
        .await
        .expect("gate");
    assert_eq!(outcome.boost_summary.active_slots, 4);
    let view = outcome.to_view().expect("view");
    assert_eq!(view.active_boost_slots, 4);
    assert_eq!(view.active_boost_count, 1);
    let schedule = gate
        .wake_schedule(project_a, now + Duration::minutes(1))
        .await
        .expect("boost wake schedule");
    assert_eq!(
        schedule.next_boost_transition_at,
        Some(now + Duration::hours(1))
    );
    assert_eq!(schedule.next_wake_at, Some(now + Duration::hours(1)));
    assert_eq!(
        view.next_boost_expiry,
        Some(
            atrium_contracts::time::Timestamp::from_unix_millis(
                (now + Duration::hours(1)).unix_timestamp() * 1000
            )
            .expect("ts")
        )
    );

    // After expiry, capacity returns to base for project A; project B was never affected.
    let after_expiry = now + Duration::hours(2);
    let released = boosts
        .sweep_expired(Some(project_a), after_expiry)
        .await
        .expect("sweep");
    assert_eq!(released.len(), 1);
    assert_eq!(released[0].id, boost.id);
    let (allocation_a, summary_a) = boosts
        .active_capacity(project_a, 2, 4, after_expiry)
        .await
        .expect("capacity after expiry");
    assert_eq!(summary_a.active_slots, 0);
    assert_eq!(allocation_a.total_capacity, 2);
    assert_eq!(allocation_a.granted_slots, 0);
    let (allocation_b, _) = boosts
        .active_capacity(project_b, 2, 4, after_expiry)
        .await
        .expect("capacity b after expiry");
    assert_eq!(allocation_b.total_capacity, 2);
    let gate_after = gate
        .evaluate_gate(&GateRequest::new(project_a, after_expiry).with_task(task))
        .await
        .expect("gate after expiry");
    assert_eq!(gate_after.boost_summary.active_slots, 0);
    // A task limit overage blocks rather than waits and consumes no attempt.
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project_a,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::UNLIMITED,
                daily_limit: BudgetLimit::UNLIMITED,
                task_limits: vec![TaskBudgetLimitRecord {
                    task_id: task,
                    limit: BudgetLimit::new(Some(0), None),
                }],
                expected_revision: None,
                if_match: None,
            },
            after_expiry,
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("task limit");
    // Simulate a spend row over the zero task limit via a run in that task.
    let run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 1, 'succeeded')",
    )
    .bind(run)
    .bind(task)
    .execute(pool)
    .await
    .expect("run");
    let mut tx = pool.begin().await.expect("tx");
    atrium_server::budgets::record_run_spend_in_tx(
        &mut tx,
        atrium_server::budgets::RunSpendRecord {
            project_id: project_a,
            task_id: task,
            run_id: run,
            attempt: 1,
            usage: Some(sample_usage(1)),
            occurred_at: after_expiry,
            source: None,
            actor: None,
        },
    )
    .await
    .expect("spend");
    tx.commit().await.expect("commit");
    let blocked = gate
        .evaluate_gate(
            &GateRequest::new(project_a, after_expiry + Duration::seconds(1)).with_task(task),
        )
        .await
        .expect("blocked");
    assert_eq!(blocked.decision(), CoreDecision::Block);
    assert!(blocked.task_blocked);
    let row = sqlx::query(
        "SELECT status, attempts_used, needs_attention_reason FROM tasks WHERE id = $1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("task");
    assert_eq!(row.get::<String, _>("status"), "blocked");
    assert_eq!(row.get::<i32, _>("attempts_used"), 0);
    assert_eq!(
        row.get::<Option<String>, _>("needs_attention_reason")
            .as_deref(),
        Some("budget_exhausted")
    );
}
