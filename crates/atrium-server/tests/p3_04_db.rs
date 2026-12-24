//! P3-04 real-PostgreSQL service tests: limits revisions, ledger idempotency/concurrent replay,
//! budget gate wait/block/reservations concurrency, UTC rollover wake hints and boost lifecycle.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p3_04_support;
mod support;

use std::sync::Arc;

use atrium_contracts::budgets::BoostKind as WireBoostKind;
use atrium_contracts::budgets::{BoostListQuery, BoostStatus, SpendLedgerQuery};
use atrium_contracts::common::TokenUsage;
use atrium_core::boost::{
    MAX_BOOST_SLOTS_PER_BOOST, MAX_COMBINED_BOOST_SLOTS, evaluate_boost_release,
    validate_boost_grant,
};
use atrium_core::budget::{
    BudgetGateDecision as CoreDecision, BudgetLimit, BudgetReasonCode, SpendAmount,
    UnknownCostPolicy,
};
use atrium_server::budgets::{
    BoostService, BudgetActor, BudgetError, BudgetGateService, BudgetLimitService,
    DEFAULT_RESERVATION_TTL, GateRequest, GrantBoostInput, NewSpendEntry, ReplaceBudgetLimitsInput,
    RevokeBoostInput, RunSpendRecord, SpendLedgerService, TaskBudgetLimitRecord,
    append_spend_entry_in_tx, record_run_spend_in_tx, replace_limits_in_tx,
};
use sqlx::{PgPool, Row};
use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time};
use tokio::sync::Barrier;
use uuid::Uuid;

use p3_04_support::seed_task;
use support::db::migrated_test_db_or_skip;

fn utc(year: i32, month: Month, day: u8, hour: u8, minute: u8, second: u8) -> OffsetDateTime {
    let date = Date::from_calendar_date(year, month, day).expect("date");
    let time = Time::from_hms(hour, minute, second).expect("time");
    PrimitiveDateTime::new(date, time).assume_utc()
}

async fn seed_project_and_task(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Budget DB User')")
        .bind(account)
        .bind(format!("{slug}@example.test"))
        .execute(pool)
        .await
        .expect("account");
    let project = Uuid::now_v7();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, $2, $3, $4)")
        .bind(project)
        .bind(format!("Project {slug}"))
        .bind(slug)
        .bind(account)
        .execute(pool)
        .await
        .expect("project");
    let task = seed_task(pool, project, &format!("Task {slug}")).await;
    (project, task)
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

async fn task_state(pool: &PgPool, task_id: Uuid) -> (String, i32, Option<String>) {
    let row = sqlx::query(
        "SELECT status, attempts_used, needs_attention_reason FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("task state");
    (row.get(0), row.get(1), row.get(2))
}

async fn event_types(pool: &PgPool, project_id: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT type FROM events WHERE project_id = $1 ORDER BY seq")
        .bind(project_id)
        .fetch_all(pool)
        .await
        .expect("events")
}

async fn audit_actions(pool: &PgPool, project_id: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT action FROM audit_events WHERE project_id = $1 ORDER BY seq")
        .bind(project_id)
        .fetch_all(pool)
        .await
        .expect("audits")
}

#[tokio::test]
async fn budget_limits_crud_revisions_audit_and_archive_checks() {
    let Some(db) =
        migrated_test_db_or_skip("budget_limits_crud_revisions_audit_and_archive_checks").await
    else {
        return;
    };
    let pool = db.pool();
    let (project, task) = seed_project_and_task(pool, "limits-crud").await;
    let (other_project, other_task) = seed_project_and_task(pool, "limits-crud-other").await;
    let service = BudgetLimitService::new(pool.clone());
    let now = utc(2026, Month::December, 15, 12, 0, 0);

    let initial = service.get_limits(project).await.expect("initial limits");
    assert_eq!(initial.revision, 1);
    assert_eq!(initial.project, BudgetLimit::UNLIMITED);
    assert_eq!(initial.daily, BudgetLimit::UNLIMITED);
    assert_eq!(initial.tasks.len(), 0);
    let view = initial.to_view().expect("view");
    assert_eq!(view.revision, 1);
    assert_eq!(view.project_id.as_uuid(), project);

    let input = ReplaceBudgetLimitsInput {
        project_limit: BudgetLimit::new(Some(5_000_000), Some(50_000)),
        daily_limit: BudgetLimit::new(Some(1_000_000), None),
        task_limits: vec![TaskBudgetLimitRecord {
            task_id: task,
            limit: BudgetLimit::new(Some(250_000), Some(2_000)),
        }],
        expected_revision: Some(1),
        if_match: Some(1),
    };
    let updated = service
        .replace_limits(project, &input, now, None, &BudgetActor::system())
        .await
        .expect("replace");
    assert_eq!(updated.revision, 2);
    assert_eq!(updated.project.limit_micros, Some(5_000_000));
    assert_eq!(updated.daily.limit_tokens, None);
    assert_eq!(updated.tasks.len(), 1);
    assert_eq!(updated.tasks[0].task_id, task);
    assert_eq!(updated.tasks[0].limit.limit_tokens, Some(2_000));

    let fetched = service.get_limits(project).await.expect("fetched");
    assert_eq!(fetched, updated);
    assert_eq!(
        fetched.limits_for_task(Some(task)),
        atrium_core::budget::BudgetLimits::new(
            BudgetLimit::new(Some(5_000_000), Some(50_000)),
            BudgetLimit::new(Some(1_000_000), None),
            BudgetLimit::new(Some(250_000), Some(2_000)),
        )
    );
    assert_eq!(fetched.limits_for_task(None).task, BudgetLimit::UNLIMITED);

    // Stale expected_revision/If-Match returns revision_conflict with current revision.
    let stale = ReplaceBudgetLimitsInput {
        expected_revision: Some(1),
        if_match: None,
        ..input.clone()
    };
    assert!(matches!(
        service
            .replace_limits(project, &stale, now, None, &BudgetActor::system())
            .await,
        Err(BudgetError::RevisionConflict { current: 2 })
    ));
    let stale_if_match = ReplaceBudgetLimitsInput {
        expected_revision: None,
        if_match: Some(1),
        ..input.clone()
    };
    assert!(matches!(
        service
            .replace_limits(project, &stale_if_match, now, None, &BudgetActor::system())
            .await,
        Err(BudgetError::RevisionConflict { current: 2 })
    ));

    // Conditional replacement succeeds and bumps revision.
    let second = ReplaceBudgetLimitsInput {
        project_limit: BudgetLimit::new(Some(7_000_000), None),
        daily_limit: BudgetLimit::UNLIMITED,
        task_limits: Vec::new(),
        expected_revision: Some(2),
        if_match: Some(2),
    };
    let updated = service
        .replace_limits(project, &second, now, None, &BudgetActor::system())
        .await
        .expect("second replace");
    assert_eq!(updated.revision, 3);
    assert_eq!(updated.tasks.len(), 0);
    assert_eq!(updated.project, BudgetLimit::new(Some(7_000_000), None));

    // Task from another project is rejected.
    let cross_project = ReplaceBudgetLimitsInput {
        project_limit: BudgetLimit::UNLIMITED,
        daily_limit: BudgetLimit::UNLIMITED,
        task_limits: vec![TaskBudgetLimitRecord {
            task_id: other_task,
            limit: BudgetLimit::new(Some(1), None),
        }],
        expected_revision: None,
        if_match: None,
    };
    assert!(matches!(
        service
            .replace_limits(project, &cross_project, now, None, &BudgetActor::system())
            .await,
        Err(BudgetError::Validation(_))
    ));
    let _ = other_project;

    // Events and audit rows were written for the two successful updates only.
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.updated")
            .count(),
        2
    );
    assert_eq!(
        audit_actions(pool, project)
            .await
            .iter()
            .filter(|action| action.as_str() == "budget.limits_updated")
            .count(),
        2
    );

    // Archived projects reject mutations (service defense in depth).
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive");
    assert!(matches!(
        service
            .replace_limits(project, &input, now, None, &BudgetActor::system())
            .await,
        Err(BudgetError::Conflict(_))
    ));
    // Reads remain available on archived projects.
    assert_eq!(
        service
            .get_limits(project)
            .await
            .expect("archived read")
            .revision,
        3
    );
}

#[tokio::test]
async fn concurrent_budget_limit_replace_is_serialized_by_project_lock() {
    let Some(db) =
        migrated_test_db_or_skip("concurrent_budget_limit_replace_is_serialized_by_project_lock")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (project, _task) = seed_project_and_task(pool, "limits-concurrent").await;
    let now = utc(2026, Month::December, 15, 12, 0, 0);
    let barrier = Arc::new(Barrier::new(2));
    let make_input = |limit: u64| ReplaceBudgetLimitsInput {
        project_limit: BudgetLimit::new(Some(limit), None),
        daily_limit: BudgetLimit::UNLIMITED,
        task_limits: Vec::new(),
        expected_revision: Some(1),
        if_match: None,
    };
    let mut handles = Vec::new();
    for limit in [100, 200] {
        let pool = pool.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.expect("begin");
            barrier.wait().await;
            let result = replace_limits_in_tx(
                &mut tx,
                project,
                &make_input(limit),
                now,
                None,
                &BudgetActor::system(),
            )
            .await;
            match result {
                Ok(record) => {
                    tx.commit().await.expect("commit");
                    Ok(record.revision)
                }
                Err(error) => Err(error),
            }
        }));
    }
    let mut successes = 0;
    let mut conflicts = 0;
    for handle in handles {
        match handle.await.expect("join") {
            Ok(revision) => {
                assert_eq!(revision, 2);
                successes += 1;
            }
            Err(BudgetError::RevisionConflict { current }) => {
                assert_eq!(current, 2);
                conflicts += 1;
            }
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    assert_eq!(successes, 1);
    assert_eq!(conflicts, 1);
    let stored = BudgetLimitService::new(pool.clone())
        .get_limits(project)
        .await
        .expect("stored");
    assert_eq!(stored.revision, 2);
}

#[tokio::test]
async fn spend_ledger_is_idempotent_under_replay_and_concurrent_completions() {
    let Some(db) = migrated_test_db_or_skip(
        "spend_ledger_is_idempotent_under_replay_and_concurrent_completions",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (project, task) = seed_project_and_task(pool, "ledger-idem").await;
    let run = seed_run(pool, task, 1).await;
    let now = utc(2026, Month::December, 15, 12, 0, 0);
    let usage = TokenUsage {
        input_tokens: 120,
        output_tokens: 30,
        cost_micros: 250_000,
    };
    let make = || RunSpendRecord {
        project_id: project,
        task_id: task,
        run_id: run,
        attempt: 1,
        usage: Some(usage),
        occurred_at: now,
        source: None,
        actor: None,
    };

    // First record appends one row, event and audit.
    let mut tx = pool.begin().await.expect("tx");
    let first = record_run_spend_in_tx(&mut tx, make())
        .await
        .expect("first spend");
    tx.commit().await.expect("commit");
    assert!(!first.replayed);
    assert_eq!(first.entry.cost_micros, 250_000);
    assert_eq!(first.entry.tokens_in, 120);
    assert_eq!(first.entry.tokens_out, 30);
    assert!(first.entry.cost_known);
    assert!(first.entry.tokens_known);

    // Same record replays without a second row/event/audit.
    let mut tx = pool.begin().await.expect("tx");
    let replay = record_run_spend_in_tx(&mut tx, make())
        .await
        .expect("replay");
    tx.commit().await.expect("commit");
    assert!(replay.replayed);
    assert_eq!(replay.entry.id, first.entry.id);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE project_id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("count");
    assert_eq!(count, 1);
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.spend_recorded")
            .count(),
        1
    );
    assert_eq!(
        audit_actions(pool, project)
            .await
            .iter()
            .filter(|action| action.as_str() == "budget.spend_recorded")
            .count(),
        1
    );

    // Conflicting payload for the same run/attempt/source is rejected.
    let mut tx = pool.begin().await.expect("tx");
    let conflict = record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            usage: Some(TokenUsage {
                input_tokens: 120,
                output_tokens: 30,
                cost_micros: 999_999,
            }),
            ..make()
        },
    )
    .await;
    assert!(matches!(conflict, Err(BudgetError::IdempotencyConflict(_))));
    tx.rollback().await.expect("rollback");

    // Concurrent duplicate completion transactions still produce one row/event/audit.
    let run_two = seed_run(pool, task, 2).await;
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let pool = pool.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.expect("tx");
            barrier.wait().await;
            let outcome = record_run_spend_in_tx(
                &mut tx,
                RunSpendRecord {
                    project_id: project,
                    task_id: task,
                    run_id: run_two,
                    attempt: 2,
                    usage: Some(TokenUsage {
                        input_tokens: 10,
                        output_tokens: 5,
                        cost_micros: 100_000,
                    }),
                    occurred_at: now,
                    source: None,
                    actor: None,
                },
            )
            .await
            .expect("append");
            tx.commit().await.expect("commit");
            outcome
        }));
    }
    let mut replayed = 0;
    let mut fresh = 0;
    for handle in handles {
        let outcome = handle.await.expect("join");
        if outcome.replayed {
            replayed += 1;
        } else {
            fresh += 1;
        }
    }
    assert_eq!(fresh, 1);
    assert_eq!(replayed, 1);
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("sum");
    assert_eq!(total, 350_000);
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.spend_recorded")
            .count(),
        2
    );

    // Honest unknown usage row and aggregation queries.
    let run_unknown = seed_run(pool, task, 3).await;
    let mut tx = pool.begin().await.expect("tx");
    let unknown = record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: task,
            run_id: run_unknown,
            attempt: 3,
            usage: None,
            occurred_at: now,
            source: None,
            actor: None,
        },
    )
    .await
    .expect("unknown spend");
    tx.commit().await.expect("commit");
    assert!(!unknown.entry.cost_known);
    assert!(!unknown.entry.tokens_known);
    assert_eq!(unknown.entry.cost_micros, 0);

    let ledger = SpendLedgerService::new(pool.clone());
    let totals = ledger.project_totals(project, now).await.expect("totals");
    assert_eq!(totals.project.cost_micros, 350_000);
    assert_eq!(totals.project.total_tokens(), 165);
    assert_eq!(totals.daily.cost_micros, 350_000);
    assert_eq!(totals.unknown_cost_entries, 1);
    assert_eq!(totals.unknown_token_entries, 1);
    assert_eq!(totals.bucket_date.to_string(), "2026-12-15");
    let task_totals = ledger
        .task_totals(project, task, now)
        .await
        .expect("task totals");
    assert_eq!(task_totals.task.cost_micros, 350_000);
    let by_task = ledger.spend_by_task(project, None).await.expect("by task");
    assert_eq!(by_task.len(), 1);
    assert_eq!(by_task[0].task_id, task);
    assert_eq!(by_task[0].spend.cost_micros, 350_000);
    let day = Date::from_calendar_date(2026, Month::December, 15).expect("day");
    let by_day = ledger
        .spend_by_day(project, day, day)
        .await
        .expect("by day");
    assert_eq!(by_day.len(), 1);
    assert_eq!(by_day[0].spend.cost_micros, 350_000);

    // Cursor pagination and filters on ledger entries.
    let first_page = ledger
        .list_entries(
            project,
            &SpendLedgerQuery {
                limit: Some(2),
                ..SpendLedgerQuery::default()
            },
        )
        .await
        .expect("page 1");
    assert_eq!(first_page.items.len(), 2);
    assert!(first_page.has_more);
    let cursor = first_page.next_cursor.clone().expect("cursor");
    let second_page = ledger
        .list_entries(
            project,
            &SpendLedgerQuery {
                limit: Some(2),
                cursor: Some(cursor),
                ..SpendLedgerQuery::default()
            },
        )
        .await
        .expect("page 2");
    assert_eq!(second_page.items.len(), 1);
    assert!(!second_page.has_more);
    assert!(second_page.next_cursor.is_none());
    let filtered = ledger
        .list_entries(
            project,
            &SpendLedgerQuery {
                task_id: Some(atrium_contracts::ids::TaskId::from_uuid(task)),
                source: Some("run_usage".to_owned()),
                ..SpendLedgerQuery::default()
            },
        )
        .await
        .expect("filtered");
    assert_eq!(filtered.items.len(), 3);
    assert!(
        filtered
            .items
            .iter()
            .all(|entry| entry.source == "run_usage")
    );

    // UTC day bucket isolation: next UTC midnight is a different daily bucket.
    let next_day = utc(2026, Month::December, 16, 0, 0, 0);
    let totals_next = ledger
        .project_totals(project, next_day)
        .await
        .expect("next day");
    assert_eq!(totals_next.project.cost_micros, 350_000);
    assert_eq!(totals_next.daily.cost_micros, 0);
    assert_eq!(totals_next.bucket_date.to_string(), "2026-12-16");

    // Datetime validation and unknown-project read errors.
    assert!(matches!(
        ledger.project_totals(Uuid::now_v7(), now).await,
        Err(BudgetError::NotFound(_))
    ));
}

#[tokio::test]
async fn spend_adjustment_append_is_idempotent_and_validated() {
    let Some(db) =
        migrated_test_db_or_skip("spend_adjustment_append_is_idempotent_and_validated").await
    else {
        return;
    };
    let pool = db.pool();
    let (project, task) = seed_project_and_task(pool, "ledger-adjust").await;
    let (other_project, _other_task) = seed_project_and_task(pool, "ledger-adjust-other").await;
    let now = utc(2026, Month::December, 15, 12, 0, 0);
    let entry = NewSpendEntry {
        project_id: project,
        task_id: Some(task),
        design_generation_job_id: None,
        run_id: None,
        attempt: None,
        source: "adjustment".to_owned(),
        idempotency_key: "adjustment:one".to_owned(),
        cost_micros: 25,
        tokens_in: 0,
        tokens_out: 0,
        cost_known: true,
        tokens_known: true,
        occurred_at: now,
        created_at: now,
    };
    let mut tx = pool.begin().await.expect("tx");
    let first = append_spend_entry_in_tx(&mut tx, &entry)
        .await
        .expect("append adjustment");
    tx.commit().await.expect("commit");
    assert!(!first.replayed);
    assert_eq!(first.entry.cost_micros, 25);
    assert_eq!(first.entry.run_id, None);

    let mut tx = pool.begin().await.expect("tx");
    let replay = append_spend_entry_in_tx(&mut tx, &entry)
        .await
        .expect("replay adjustment");
    tx.commit().await.expect("commit");
    assert!(replay.replayed);
    assert_eq!(replay.entry.id, first.entry.id);

    let mut conflict = entry.clone();
    conflict.cost_micros = 26;
    let mut tx = pool.begin().await.expect("tx");
    assert!(matches!(
        append_spend_entry_in_tx(&mut tx, &conflict).await,
        Err(BudgetError::IdempotencyConflict(_))
    ));
    tx.rollback().await.expect("rollback");

    // Known partial subtotals are preserved independently from incomplete completeness flags.
    let mut partial = entry.clone();
    partial.idempotency_key = "adjustment:partial".to_owned();
    partial.cost_micros = 25;
    partial.cost_known = false;
    let mut tx = pool.begin().await.expect("tx");
    let appended_partial = append_spend_entry_in_tx(&mut tx, &partial)
        .await
        .expect("append known partial cost subtotal");
    tx.commit().await.expect("commit");
    assert_eq!(appended_partial.entry.cost_micros, 25);
    assert!(!appended_partial.entry.cost_known);
    let mut tx = pool.begin().await.expect("tx");
    let replayed_partial = append_spend_entry_in_tx(&mut tx, &partial)
        .await
        .expect("replay partial cost subtotal");
    tx.commit().await.expect("commit");
    assert!(replayed_partial.replayed);
    assert_eq!(replayed_partial.entry.id, appended_partial.entry.id);

    // Out-of-range amounts and cross-project tasks are still rejected before persistence.
    let mut bad_amount = entry.clone();
    bad_amount.idempotency_key = "adjustment:overflow".to_owned();
    bad_amount.cost_micros = u64::MAX;
    let mut tx = pool.begin().await.expect("tx");
    assert!(matches!(
        append_spend_entry_in_tx(&mut tx, &bad_amount).await,
        Err(BudgetError::Validation(_))
    ));
    tx.rollback().await.expect("rollback");
    let mut cross_project = entry.clone();
    cross_project.idempotency_key = "adjustment:cross".to_owned();
    cross_project.project_id = other_project;
    let mut tx = pool.begin().await.expect("tx");
    assert!(matches!(
        append_spend_entry_in_tx(&mut tx, &cross_project).await,
        Err(BudgetError::Validation(_))
    ));
    tx.rollback().await.expect("rollback");
}

#[tokio::test]
async fn budget_gate_waits_blocks_and_reconciles_on_raise_and_rollover() {
    let Some(db) =
        migrated_test_db_or_skip("budget_gate_waits_blocks_and_reconciles_on_raise_and_rollover")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (project, task_wait) = seed_project_and_task(pool, "gate-wait").await;
    let task_block = seed_task(pool, project, "Task cap block").await;
    let limit_service = BudgetLimitService::new(pool.clone());
    let gate_service = BudgetGateService::new(pool.clone());
    let now = utc(2026, Month::December, 15, 22, 0, 0);

    // Project limit 1000 micros, daily 500, task_block 50 later.
    limit_service
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(1_000), None),
                daily_limit: BudgetLimit::new(Some(500), None),
                task_limits: vec![TaskBudgetLimitRecord {
                    task_id: task_block,
                    limit: BudgetLimit::new(Some(50), None),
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

    // Spend 600 on another task before now: over daily (500) but under project (1000).
    let other_task = seed_task(pool, project, "Spend source task").await;
    let spend_run = seed_run(pool, other_task, 1).await;
    let mut tx = pool.begin().await.expect("tx");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: other_task,
            run_id: spend_run,
            attempt: 1,
            usage: Some(TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cost_micros: 600,
            }),
            occurred_at: now - Duration::minutes(10),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("spend");
    tx.commit().await.expect("commit");

    // Daily-only wait: task remains Ready, attempts unchanged, wait events/audit once, wake at midnight.
    let outcome = gate_service
        .evaluate_gate(&GateRequest::new(project, now).with_task(task_wait))
        .await
        .expect("gate wait");
    assert_eq!(outcome.decision(), CoreDecision::Wait);
    assert!(outcome.wait_started);
    assert!(!outcome.wait_cleared);
    assert!(!outcome.task_blocked);
    let (status, attempts, reason) = task_state(pool, task_wait).await;
    assert_eq!(status, "ready");
    assert_eq!(attempts, 0);
    assert!(reason.is_none());
    let wake_at = outcome
        .evaluation
        .wake_at_unix_millis
        .expect("daily wake at");
    let next_midnight = utc(2026, Month::December, 16, 0, 0, 0);
    assert_eq!(wake_at, next_midnight.unix_timestamp() * 1000);
    let view = outcome.to_view().expect("view");
    assert_eq!(
        view.decision,
        atrium_contracts::budgets::BudgetGateDecision::Wait
    );
    assert_eq!(view.reasons[0].code.as_str(), "daily_budget_exceeded");
    assert_eq!(view.daily_remaining_micros, Some(0));

    // Repeating the gate while already waiting does not duplicate events/audit.
    let repeat = gate_service
        .evaluate_gate(&GateRequest::new(project, now).with_task(task_wait))
        .await
        .expect("repeat gate");
    assert_eq!(repeat.decision(), CoreDecision::Wait);
    assert!(!repeat.wait_started);
    let wait_started_events = event_types(pool, project)
        .await
        .iter()
        .filter(|kind| kind.as_str() == "budget.wait_started")
        .count();
    assert_eq!(wait_started_events, 1);
    assert_eq!(
        audit_actions(pool, project)
            .await
            .iter()
            .filter(|action| action.as_str() == "budget.wait_started")
            .count(),
        1
    );

    // Wake schedule exposes the midnight rollover and due task at the boundary.
    let schedule = gate_service
        .wake_schedule(project, now)
        .await
        .expect("schedule");
    assert_eq!(schedule.open_wait_count, 1);
    assert_eq!(schedule.due_wait_task_ids.len(), 0);
    assert_eq!(schedule.next_wake_at, Some(next_midnight));
    assert_eq!(schedule.next_utc_midnight, next_midnight);
    let schedule_due = gate_service
        .wake_schedule(project, next_midnight)
        .await
        .expect("schedule due");
    assert_eq!(schedule_due.due_wait_task_ids, vec![task_wait]);

    // At UTC rollover, daily spend resets: gate clears the wait and allows the task without attempts.
    let after_rollover = next_midnight + Duration::seconds(1);
    let cleared = gate_service
        .evaluate_gate(&GateRequest::new(project, after_rollover).with_task(task_wait))
        .await
        .expect("rollover gate");
    assert_eq!(cleared.decision(), CoreDecision::Allow);
    assert!(cleared.wait_cleared);
    assert!(!cleared.wait_started);
    let (status, attempts, _) = task_state(pool, task_wait).await;
    assert_eq!(status, "ready");
    assert_eq!(attempts, 0);
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.wait_cleared")
            .count(),
        1
    );
    assert_eq!(
        audit_actions(pool, project)
            .await
            .iter()
            .filter(|action| action.as_str() == "budget.wait_cleared")
            .count(),
        1
    );
    // Re-evaluating after clear emits no second wait_cleared.
    let replay = gate_service
        .evaluate_gate(&GateRequest::new(project, after_rollover).with_task(task_wait))
        .await
        .expect("after clear");
    assert_eq!(replay.decision(), CoreDecision::Allow);
    assert!(!replay.wait_cleared);

    // Task cap blocks for attention without consuming an attempt and cancels queued commands.
    let queued_command = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key, \
         payload) VALUES ($1, $2, $3, 'run_task', 'queued', 'cmd:blocked-task:1', '{}'::jsonb)",
    )
    .bind(queued_command)
    .bind(project)
    .bind(task_block)
    .execute(pool)
    .await
    .expect("queued command");
    let task_run = seed_run(pool, task_block, 1).await;
    let mut tx = pool.begin().await.expect("tx");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: task_block,
            run_id: task_run,
            attempt: 1,
            usage: Some(TokenUsage {
                input_tokens: 0,
                output_tokens: 0,
                cost_micros: 51,
            }),
            occurred_at: next_midnight + Duration::seconds(2),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("task spend");
    tx.commit().await.expect("commit");
    let blocked = gate_service
        .evaluate_gate(
            &GateRequest::new(project, next_midnight + Duration::seconds(3)).with_task(task_block),
        )
        .await
        .expect("block gate");
    assert_eq!(blocked.decision(), CoreDecision::Block);
    assert!(blocked.task_blocked);
    let (status, attempts, reason) = task_state(pool, task_block).await;
    assert_eq!(status, "blocked");
    assert_eq!(attempts, 0);
    assert_eq!(reason.as_deref(), Some("budget_exhausted"));
    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(queued_command)
            .fetch_one(pool)
            .await
            .expect("command status");
    assert_eq!(command_status, "cancelled");

    // Unknown usage policy is explicit: default allows with warning, Wait waits, Block blocks.
    let unknown_task = seed_task(pool, project, "Unknown usage task").await;
    let unknown_run = seed_run(pool, unknown_task, 1).await;
    let mut tx = pool.begin().await.expect("tx");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: unknown_task,
            run_id: unknown_run,
            attempt: 1,
            usage: None,
            occurred_at: next_midnight + Duration::seconds(4),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("unknown");
    tx.commit().await.expect("commit");
    let warning = gate_service
        .evaluate_gate(
            &GateRequest::new(project, next_midnight + Duration::seconds(5))
                .with_task(unknown_task),
        )
        .await
        .expect("warning gate");
    assert_eq!(warning.decision(), CoreDecision::Allow);
    assert_eq!(
        warning.evaluation.unknown_reasons,
        vec![
            BudgetReasonCode::UnknownCost,
            BudgetReasonCode::UnknownTokens
        ]
    );
    let mut wait_request =
        GateRequest::new(project, next_midnight + Duration::seconds(6)).with_task(unknown_task);
    wait_request.unknown_policy = UnknownCostPolicy::Wait;
    let unknown_wait = gate_service
        .evaluate_gate(&wait_request)
        .await
        .expect("unknown wait");
    assert_eq!(unknown_wait.decision(), CoreDecision::Wait);
    assert!(unknown_wait.wait_started);

    // Budget raise reconciles and clears the unknown wait in the same transaction.
    limit_service
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(10_000), None),
                daily_limit: BudgetLimit::new(Some(10_000), None),
                task_limits: vec![TaskBudgetLimitRecord {
                    task_id: task_block,
                    limit: BudgetLimit::new(Some(10_000), None),
                }],
                expected_revision: Some(2),
                if_match: None,
            },
            next_midnight + Duration::seconds(7),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("raise limits");
    let cleared_events = event_types(pool, project)
        .await
        .iter()
        .filter(|kind| kind.as_str() == "budget.wait_cleared")
        .count();
    assert_eq!(cleared_events, 2);
}

#[tokio::test]
async fn budget_gate_reservations_are_serialized_and_conserved_under_concurrent_claims() {
    let Some(db) = migrated_test_db_or_skip(
        "budget_gate_reservations_are_serialized_and_conserved_under_concurrent_claims",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (project, _task) = seed_project_and_task(pool, "gate-reserve").await;
    let now = utc(2026, Month::December, 15, 12, 0, 0);
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(100), None),
                daily_limit: BudgetLimit::new(Some(100), None),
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
    let mut tasks = Vec::new();
    for index in 0..5 {
        tasks.push(seed_task(pool, project, &format!("Reservation task {index}")).await);
    }
    let gate = BudgetGateService::new(pool.clone());
    let barrier = Arc::new(Barrier::new(5));
    let mut handles = Vec::new();
    for (index, task) in tasks.iter().copied().enumerate() {
        let gate = gate.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            let request = GateRequest::new(project, now)
                .with_task(task)
                .with_reservation(SpendAmount::new(40, 0, 0), Some(format!("reserve:{index}")));
            (index, gate.gate_and_reserve(&request).await.expect("gate"))
        }));
    }
    let mut allowed = 0;
    let mut waiting = 0;
    for handle in handles {
        let (_index, outcome) = handle.await.expect("join");
        if outcome.decision() == CoreDecision::Allow {
            allowed += 1;
            assert!(outcome.reservation_id.is_some(), "allowed reservation id");
            assert!(!outcome.wait_started);
        } else {
            assert_eq!(outcome.decision(), CoreDecision::Wait);
            waiting += 1;
            assert!(outcome.reservation_id.is_none());
            assert!(outcome.wait_started);
        }
    }
    assert_eq!(allowed, 2, "100 / 40 => exactly two conserved admissions");
    assert_eq!(waiting, 3);
    let reserved: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("reserved");
    assert_eq!(reserved, 80);
    // Waiting tasks are still Ready with zero attempts and no fabricated ledger rows.
    for task in &tasks {
        let (status, attempts, _) = task_state(pool, *task).await;
        assert_eq!(status, "ready");
        assert_eq!(attempts, 0);
    }
    let ledger_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM spend_ledger WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("ledger count");
    assert_eq!(ledger_count, 0);
    let schedule = gate
        .wake_schedule(project, now)
        .await
        .expect("wake schedule");
    assert_eq!(
        schedule.next_reservation_expiry_at,
        Some(now + DEFAULT_RESERVATION_TTL)
    );
    assert_eq!(schedule.next_wake_at, Some(now + DEFAULT_RESERVATION_TTL));

    let active_rows: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT reservation_key, task_id FROM budget_reservations \
         WHERE project_id = $1 AND status = 'active' ORDER BY reservation_key",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .expect("active reservations");
    assert_eq!(active_rows.len(), 2);
    let (release_key, _) = active_rows[0].clone();
    let (_, remaining_task) = active_rows[1].clone();

    // Replaying an existing reservation key is idempotent and returns the same id.
    let replay = gate
        .gate_and_reserve(
            &GateRequest::new(project, now)
                .with_task(remaining_task)
                .with_reservation(SpendAmount::new(40, 0, 0), Some(release_key.clone())),
        )
        .await;
    // The key belongs to a different task in this ordering; assert conflict/idempotency semantics
    // by replaying the key against its own task.
    let owner_task = active_rows[0].1;
    assert!(replay.is_err());
    let replay_same = gate
        .gate_and_reserve(
            &GateRequest::new(project, now)
                .with_task(owner_task)
                .with_reservation(SpendAmount::new(40, 0, 0), Some(release_key.clone())),
        )
        .await
        .expect("idempotent reservation replay");
    assert_eq!(replay_same.decision(), CoreDecision::Allow);
    assert!(replay_same.reservation_id.is_some());
    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active count");
    assert_eq!(
        active_count, 2,
        "idempotent replay must not create a third reservation"
    );

    // Release one reservation deterministically; the remaining task can reserve exact boundary.
    let released = gate
        .release_reservation(&release_key, "cancelled", now + Duration::seconds(1))
        .await
        .expect("release");
    assert!(released);
    let released_again = gate
        .release_reservation(&release_key, "cancelled", now + Duration::seconds(2))
        .await
        .expect("release again");
    assert!(!released_again, "release is idempotent");
    let allowed_after = gate
        .gate_and_reserve(
            &GateRequest::new(project, now + Duration::seconds(3))
                .with_task(remaining_task)
                .with_reservation(SpendAmount::new(60, 0, 0), Some("reserve:after".to_owned())),
        )
        .await
        .expect("after release");
    // Existing 40 + new 60 = 100 exact boundary => Allow.
    assert_eq!(allowed_after.decision(), CoreDecision::Allow);
    assert!(allowed_after.reservation_id.is_some());

    // Completing a run consumes the remaining task's reservations and records actual spend once.
    let run = seed_run(pool, remaining_task, 1).await;
    let mut tx = pool.begin().await.expect("tx");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: remaining_task,
            run_id: run,
            attempt: 1,
            usage: Some(TokenUsage {
                input_tokens: 1,
                output_tokens: 1,
                cost_micros: 10,
            }),
            occurred_at: now + Duration::seconds(4),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("spend");
    tx.commit().await.expect("commit");
    let consumed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND task_id = $2 \
         AND status = 'consumed'",
    )
    .bind(project)
    .bind(remaining_task)
    .fetch_one(pool)
    .await
    .expect("consumed count");
    assert_eq!(consumed, 2);
    let aggregate: (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(spend_entry_id), COUNT(*) FILTER (WHERE spend_link_provisional) \
         FROM budget_reservations WHERE run_id = $1 AND status = 'consumed'",
    )
    .bind(run)
    .fetch_one(pool)
    .await
    .expect("legacy aggregate completion");
    assert_eq!(aggregate, (2, 1, 0), "two holds closed by one final charge");
    let remaining_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("active");
    assert_eq!(remaining_active, 0);
}

#[tokio::test]
async fn boosts_lifecycle_release_once_audit_caps_and_project_isolation() {
    let Some(db) =
        migrated_test_db_or_skip("boosts_lifecycle_release_once_audit_caps_and_project_isolation")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (project, _task) = seed_project_and_task(pool, "boosts-life").await;
    let (other_project, _) = seed_project_and_task(pool, "boosts-life-other").await;
    let account: Uuid = sqlx::query_scalar("SELECT created_by FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("creator");
    let service = BoostService::new(pool.clone());
    let now = utc(2026, Month::December, 15, 12, 0, 0);
    let actor = BudgetActor::user(account, None, None);

    // Granted active boost: event/audit, active summary and capped capacity.
    let grant = GrantBoostInput {
        project_id: project,
        kind: WireBoostKind::CapacitySlots,
        slots: 4,
        starts_at: now - Duration::minutes(1),
        expires_at: now + Duration::hours(1),
        reason: Some("Release crunch".to_owned()),
        created_by: Some(account),
        now,
        actor: actor.clone(),
    };
    let boost = service.grant_boost(&grant).await.expect("grant");
    assert_eq!(boost.slots, 4);
    assert_eq!(boost.reason.as_deref(), Some("Release crunch"));
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.boost_granted")
            .count(),
        1
    );
    assert_eq!(
        audit_actions(pool, project)
            .await
            .iter()
            .filter(|action| action.as_str() == "budget.boost_granted")
            .count(),
        1
    );
    let active = service.active_boosts(project, now).await.expect("active");
    assert_eq!(active.len(), 1);
    let summary = service
        .active_boost_summary(project, now)
        .await
        .expect("summary");
    assert_eq!(summary.active_slots, 4);
    assert_eq!(summary.active_count, 1);
    assert_eq!(summary.next_expiry_at, Some(now + Duration::hours(1)));
    let (allocation, _) = service
        .active_capacity(project, 2, 4, now)
        .await
        .expect("capacity capped");
    assert_eq!(allocation.total_capacity, 4);
    assert_eq!(allocation.granted_slots, 2);
    assert!(allocation.capped);
    let (allocation, _) = service
        .active_capacity(project, 2, 10, now)
        .await
        .expect("capacity uncapped");
    assert_eq!(allocation.total_capacity, 6);
    assert_eq!(allocation.granted_slots, 4);
    assert!(!allocation.capped);

    // Validation and combined-cap bounds.
    assert!(matches!(
        service
            .grant_boost(&GrantBoostInput {
                slots: 0,
                ..grant.clone()
            })
            .await,
        Err(BudgetError::Validation(_))
    ));
    assert!(matches!(
        service
            .grant_boost(&GrantBoostInput {
                slots: MAX_BOOST_SLOTS_PER_BOOST + 1,
                ..grant.clone()
            })
            .await,
        Err(BudgetError::Validation(_))
    ));
    assert!(matches!(
        service
            .grant_boost(&GrantBoostInput {
                expires_at: now - Duration::seconds(1),
                ..grant.clone()
            })
            .await,
        Err(BudgetError::Validation(_))
    ));
    assert!(matches!(
        service
            .grant_boost(&GrantBoostInput {
                starts_at: now,
                expires_at: now + Duration::days(30),
                ..grant.clone()
            })
            .await,
        Err(BudgetError::Validation(_))
    ));
    // Combined projected active/scheduled slots cap at 64.
    let mut granted_slots = 4u32;
    let mut extra_boosts = Vec::new();
    while granted_slots < MAX_COMBINED_BOOST_SLOTS {
        let remaining = MAX_COMBINED_BOOST_SLOTS - granted_slots;
        let slots = remaining.min(MAX_BOOST_SLOTS_PER_BOOST);
        let extra = service
            .grant_boost(&GrantBoostInput {
                project_id: project,
                kind: WireBoostKind::CapacitySlots,
                slots,
                starts_at: now,
                expires_at: now + Duration::hours(1),
                reason: None,
                created_by: Some(account),
                now,
                actor: actor.clone(),
            })
            .await
            .expect("extra boost");
        granted_slots += extra.slots;
        extra_boosts.push(extra);
    }
    assert_eq!(granted_slots, MAX_COMBINED_BOOST_SLOTS);
    assert!(matches!(
        service
            .grant_boost(&GrantBoostInput {
                project_id: project,
                kind: WireBoostKind::CapacitySlots,
                slots: 1,
                starts_at: now,
                expires_at: now + Duration::hours(1),
                reason: None,
                created_by: Some(account),
                now,
                actor: actor.clone(),
            })
            .await,
        Err(BudgetError::Conflict(_))
    ));

    // Expire all currently active boosts by moving time past their expiry; sweep releases once.
    let after_expiry = now + Duration::hours(2);
    let released = service
        .sweep_expired(Some(project), after_expiry)
        .await
        .expect("sweep");
    assert_eq!(released.len(), extra_boosts.len() + 1);
    assert_eq!(
        service
            .active_boosts(project, after_expiry)
            .await
            .expect("active")
            .len(),
        0
    );
    let expired_events = event_types(pool, project)
        .await
        .iter()
        .filter(|kind| kind.as_str() == "budget.boost_expired")
        .count();
    assert_eq!(expired_events, extra_boosts.len() + 1);
    let expired_audits = audit_actions(pool, project)
        .await
        .iter()
        .filter(|action| action.as_str() == "budget.boost_expired")
        .count();
    assert_eq!(expired_audits, extra_boosts.len() + 1);
    let second_sweep = service
        .sweep_expired(Some(project), after_expiry)
        .await
        .expect("second sweep");
    assert_eq!(second_sweep.len(), 0);
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.boost_expired")
            .count(),
        extra_boosts.len() + 1
    );
    let record = service
        .get_boost(project, boost.id, after_expiry)
        .await
        .expect("expired boost");
    assert_eq!(
        record.released_reason,
        Some(atrium_core::boost::BoostReleaseReason::Expired)
    );
    assert!(record.released_at.is_some());
    assert!(record.snapshot().released_at_ms.is_some());
    let release_decision =
        evaluate_boost_release(&record.snapshot(), after_expiry.unix_timestamp() * 1000);
    assert!(
        !release_decision.should_release,
        "release decision idempotent after release"
    );
    let base_projected = service
        .projected_slots(project, after_expiry)
        .await
        .expect("projected");
    assert_eq!(base_projected, 0);
    assert!(validate_boost_grant(MAX_BOOST_SLOTS_PER_BOOST, 0, 10, 5).is_ok());

    // Revoke flow: active boost revokes once, replay emits no duplicate event/audit.
    let now2 = after_expiry + Duration::minutes(1);
    let revoke_target = service
        .grant_boost(&GrantBoostInput {
            project_id: project,
            kind: WireBoostKind::CapacitySlots,
            slots: 3,
            starts_at: now2,
            expires_at: now2 + Duration::hours(1),
            reason: Some("Revoke me".to_owned()),
            created_by: Some(account),
            now: now2,
            actor: actor.clone(),
        })
        .await
        .expect("grant revoke target");
    let revoke_input = RevokeBoostInput {
        project_id: project,
        boost_id: revoke_target.id,
        reason: "Capacity no longer needed".to_owned(),
        revoked_by: Some(account),
        now: now2 + Duration::minutes(1),
        actor: actor.clone(),
    };
    let revoked = service.revoke_boost(&revoke_input).await.expect("revoke");
    assert!(revoked.released);
    assert!(!revoked.replayed);
    assert_eq!(
        revoked.boost.released_reason,
        Some(atrium_core::boost::BoostReleaseReason::Revoked)
    );
    assert!(revoked.boost.revoked_at.is_some());
    assert_eq!(
        revoked.boost.revoke_reason.as_deref(),
        Some("Capacity no longer needed")
    );
    let revoked_again = service
        .revoke_boost(&RevokeBoostInput {
            reason: "Different retry".to_owned(),
            ..revoke_input.clone()
        })
        .await
        .expect("revoke replay");
    assert!(revoked_again.replayed);
    assert!(!revoked_again.released);
    assert_eq!(revoked_again.boost.id, revoke_target.id);
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.boost_revoked")
            .count(),
        1
    );
    assert_eq!(
        audit_actions(pool, project)
            .await
            .iter()
            .filter(|action| action.as_str() == "budget.boost_revoked")
            .count(),
        1
    );
    // Expired boost cannot be revoked and returns a conflict.
    assert!(matches!(
        service
            .revoke_boost(&RevokeBoostInput {
                boost_id: boost.id,
                now: after_expiry + Duration::minutes(2),
                ..revoke_input.clone()
            })
            .await,
        Err(BudgetError::Conflict(_))
    ));
    // Empty revoke reason is rejected by validation before persistence.
    let active_for_reason = service
        .grant_boost(&GrantBoostInput {
            project_id: project,
            kind: WireBoostKind::CapacitySlots,
            slots: 2,
            starts_at: now2,
            expires_at: now2 + Duration::hours(1),
            reason: None,
            created_by: Some(account),
            now: now2,
            actor: actor.clone(),
        })
        .await
        .expect("grant reason target");
    assert!(matches!(
        service
            .revoke_boost(&RevokeBoostInput {
                project_id: project,
                boost_id: active_for_reason.id,
                reason: "   ".to_owned(),
                revoked_by: Some(account),
                now: now2,
                actor: actor.clone(),
            })
            .await,
        Err(BudgetError::Validation(_))
    ));

    // Project isolation: other project cannot list/get/revoke this boost.
    let listed_other = service
        .list_boosts(other_project, &BoostListQuery::default(), now2)
        .await
        .expect("other list");
    assert_eq!(listed_other.items.len(), 0);
    assert!(matches!(
        service.get_boost(other_project, boost.id, now2).await,
        Err(BudgetError::NotFound(_))
    ));
    assert!(matches!(
        service
            .revoke_boost(&RevokeBoostInput {
                project_id: other_project,
                ..revoke_input.clone()
            })
            .await,
        Err(BudgetError::NotFound(_))
    ));

    // List filtering and pagination include active/scheduled/revoked/expired states.
    let listed = service
        .list_boosts(project, &BoostListQuery::default(), now2)
        .await
        .expect("list");
    assert_ne!(listed.items.len(), 0);
    let active_page = service
        .list_boosts(
            project,
            &BoostListQuery {
                status: Some(BoostStatus::Active),
                ..BoostListQuery::default()
            },
            now2,
        )
        .await
        .expect("active list");
    assert!(
        active_page
            .items
            .iter()
            .all(|item| item.status == BoostStatus::Active)
    );
    assert!(
        active_page
            .items
            .iter()
            .any(|item| item.id.as_uuid() == active_for_reason.id)
    );
    let revoked_page = service
        .list_boosts(
            project,
            &BoostListQuery {
                status: Some(BoostStatus::Revoked),
                ..BoostListQuery::default()
            },
            now2,
        )
        .await
        .expect("revoked list");
    assert!(
        revoked_page
            .items
            .iter()
            .any(|item| item.id.as_uuid() == revoke_target.id)
    );
    let page_one = service
        .list_boosts(
            project,
            &BoostListQuery {
                limit: Some(2),
                ..BoostListQuery::default()
            },
            now2,
        )
        .await
        .expect("page 1");
    assert_eq!(page_one.items.len(), 2);
    assert!(page_one.has_more);
    let page_two = service
        .list_boosts(
            project,
            &BoostListQuery {
                limit: Some(2),
                cursor: page_one.next_cursor.clone(),
                ..BoostListQuery::default()
            },
            now2,
        )
        .await
        .expect("page 2");
    assert_ne!(page_two.items.len(), 0);
}

#[tokio::test]
async fn concurrent_boost_grants_and_expiry_sweeps_are_capped_and_released_once() {
    let Some(db) = migrated_test_db_or_skip(
        "concurrent_boost_grants_and_expiry_sweeps_are_capped_and_released_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (project, _task) = seed_project_and_task(pool, "boosts-concurrent").await;
    let account: Uuid = sqlx::query_scalar("SELECT created_by FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("creator");
    let service = BoostService::new(pool.clone());
    let now = utc(2026, Month::December, 15, 12, 0, 0);
    // Pre-fill 48 of the 64 combined slots.
    for _ in 0..3 {
        service
            .grant_boost(&GrantBoostInput {
                project_id: project,
                kind: WireBoostKind::CapacitySlots,
                slots: MAX_BOOST_SLOTS_PER_BOOST,
                starts_at: now,
                expires_at: now + Duration::hours(1),
                reason: None,
                created_by: Some(account),
                now,
                actor: BudgetActor::system(),
            })
            .await
            .expect("prefill boost");
    }
    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let service = service.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            service
                .grant_boost(&GrantBoostInput {
                    project_id: project,
                    kind: WireBoostKind::CapacitySlots,
                    slots: MAX_BOOST_SLOTS_PER_BOOST,
                    starts_at: now,
                    expires_at: now + Duration::hours(1),
                    reason: None,
                    created_by: Some(account),
                    now,
                    actor: BudgetActor::system(),
                })
                .await
        }));
    }
    let mut granted = 0;
    let mut conflicts = 0;
    let mut boosted_id = None;
    for handle in handles {
        match handle.await.expect("join") {
            Ok(record) => {
                granted += 1;
                boosted_id = Some(record.id);
            }
            Err(BudgetError::Conflict(_)) => conflicts += 1,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    assert_eq!(granted, 1);
    assert_eq!(conflicts, 1);
    assert_eq!(
        service
            .projected_slots(project, now)
            .await
            .expect("projected"),
        MAX_COMBINED_BOOST_SLOTS
    );
    assert_eq!(
        event_types(pool, project)
            .await
            .iter()
            .filter(|kind| kind.as_str() == "budget.boost_granted")
            .count(),
        4
    );

    // Concurrent expiry sweeps release each expired boost exactly once (event/audit once).
    let after_expiry = now + Duration::hours(2);
    let barrier = Arc::new(Barrier::new(2));
    let mut sweep_handles = Vec::new();
    for _ in 0..2 {
        let service = service.clone();
        let barrier = Arc::clone(&barrier);
        sweep_handles.push(tokio::spawn(async move {
            barrier.wait().await;
            service
                .sweep_expired(Some(project), after_expiry)
                .await
                .expect("sweep")
        }));
    }
    let mut total_released = 0;
    for handle in sweep_handles {
        total_released += handle.await.expect("join").len();
    }
    assert_eq!(total_released, 4);
    let expired_events = event_types(pool, project)
        .await
        .iter()
        .filter(|kind| kind.as_str() == "budget.boost_expired")
        .count();
    assert_eq!(expired_events, 4);
    let expired_audits = audit_actions(pool, project)
        .await
        .iter()
        .filter(|action| action.as_str() == "budget.boost_expired")
        .count();
    assert_eq!(expired_audits, 4);
    let released_row = service
        .get_boost(project, boosted_id.expect("boost id"), after_expiry)
        .await
        .expect("released boost");
    assert!(released_row.released_at.is_some());
}

#[tokio::test]
async fn boost_reasons_are_redacted_and_archived_projects_reject_grants() {
    let Some(db) =
        migrated_test_db_or_skip("boost_reasons_are_redacted_and_archived_projects_reject_grants")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (project, _task) = seed_project_and_task(pool, "boost-redaction").await;
    let account: Uuid = sqlx::query_scalar("SELECT created_by FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("creator");
    let service = BoostService::new(pool.clone());
    let now = utc(2026, Month::December, 15, 12, 0, 0);
    let secret = "atr_pat_TEST_p304_boost_secret_value";
    let reason = format!("Emergency boost for token={secret}");
    let boost = service
        .grant_boost(&GrantBoostInput {
            project_id: project,
            kind: WireBoostKind::CapacitySlots,
            slots: 2,
            starts_at: now,
            expires_at: now + Duration::hours(1),
            reason: Some(reason.clone()),
            created_by: Some(account),
            now,
            actor: BudgetActor::user(account, None, None),
        })
        .await
        .expect("grant");
    let stored_reason = boost.reason.clone().expect("stored reason");
    assert!(
        !stored_reason.contains(secret),
        "stored reason leaked secret"
    );
    assert!(stored_reason.contains("[REDACTED]"));
    let events_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("events text");
    assert!(!events_text.contains(secret));
    let audit_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit text");
    assert!(!audit_text.contains(secret));
    let revoke_reason = format!("revoke {secret}");
    let revoked = service
        .revoke_boost(&RevokeBoostInput {
            project_id: project,
            boost_id: boost.id,
            reason: revoke_reason,
            revoked_by: Some(account),
            now,
            actor: BudgetActor::user(account, None, None),
        })
        .await
        .expect("revoke");
    let stored_revoke = revoked.boost.revoke_reason.clone().expect("revoke reason");
    assert!(!stored_revoke.contains(secret));
    assert!(stored_revoke.contains("[REDACTED]"));

    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive");
    assert!(matches!(
        service
            .grant_boost(&GrantBoostInput {
                project_id: project,
                kind: WireBoostKind::CapacitySlots,
                slots: 1,
                starts_at: now,
                expires_at: now + Duration::hours(1),
                reason: None,
                created_by: Some(account),
                now,
                actor: BudgetActor::system(),
            })
            .await,
        Err(BudgetError::Conflict(_))
    ));
}
