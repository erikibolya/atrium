//! P9-06 autonomy safeguards parity tests (real PostgreSQL + Axum HTTP).
//!
//! Covers: migration idempotency, generic review refusal for autonomy-linked runs, full-autonomy
//! auto-merge refusal, D-2 proposal gate + validated deterministic proposal pass + task/session
//! links, immutable report regeneration, per-feature approve/request-changes/reject decisions with
//! audit/events, repeated task-attributable failure streak (infrastructure excluded), and
//! mid-session review-mode stop.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::too_many_arguments
)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "p9_06_autonomy_safeguards/report.rs"]
mod report;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::domain::ReviewVerdict as WireVerdict;
use atrium_contracts::worker::{ReviewerOutcome, RunTaskResult, VerifyEvidence};
use atrium_server::autonomy;
use atrium_server::queue::{
    ClaimContext, CommandCompletionStatus, CommandKind, CompleteCommandRequest, QueueActor,
    QueueService, QueueTaskRequest,
};
use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, dt, login, seed_account, seed_project, seed_worker, send, send_json,
};
use support::db::migrated_test_db_or_skip;

fn human_review_required_message() -> &'static str {
    "Autonomy requires human_approval review mode; switch the project review policy to human_approval or cancel this schedule."
}

async fn create_once_schedule(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    name: &str,
    starts_at: &str,
    duration_minutes: u32,
    max_proposals: u32,
) -> String {
    let created = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": name,
            "cadence": "once",
            "timezone": "UTC",
            "starts_at": starts_at,
            "duration_minutes": duration_minutes,
            "budget_cap_micros": 1_000_000,
            "max_proposals": max_proposals,
            "enabled": true,
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    created.body["id"].as_str().expect("schedule id").to_owned()
}

async fn insert_task(
    pool: &sqlx::PgPool,
    project: Uuid,
    title: &str,
    status: &str,
    role_key: Option<&str>,
    autonomy_session_id: Option<Uuid>,
    created_at: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, description, kind, status, priority, \
         role_key, acceptance_criteria, attempts_used, max_attempts, branch_name, \
         autonomy_session_id, created_at, updated_at) \
         VALUES ($1, $2, $3, 'safeguard test task', 'implementation', $4, 10, $5, \
         'Safeguard acceptance criteria', 0, 5, NULL, $6, $7::timestamptz, $7::timestamptz)",
    )
    .bind(id)
    .bind(project)
    .bind(title)
    .bind(status)
    .bind(role_key)
    .bind(autonomy_session_id)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("insert task");
    id
}

async fn insert_feature(
    pool: &sqlx::PgPool,
    project: Uuid,
    session_id: Uuid,
    title: &str,
    created_at: &str,
) -> (Uuid, Uuid) {
    let task_id = insert_task(
        pool,
        project,
        title,
        "review",
        Some("programmer"),
        Some(session_id),
        created_at,
    )
    .await;
    let run_started = "2026-03-28T10:06:00Z";
    sqlx::query("UPDATE tasks SET branch_name = $2, attempts_used = 1 WHERE id = $1")
        .bind(task_id)
        .bind(format!("atrium/task-{task_id}"))
        .execute(pool)
        .await
        .expect("update feature task");
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, branch_name, base_branch, \
         base_commit, head_commit, verify_command, verify_exit_code, verify_output, \
         started_at, finished_at, created_at, updated_at) \
         VALUES ($1, $2, 1, 'waiting_for_approval', $3, 'dev', 'base111', 'head222', \
         'verify.sh', 0, 'tests passed', $4::timestamptz, $4::timestamptz, $4::timestamptz, \
         $4::timestamptz)",
    )
    .bind(run_id)
    .bind(task_id)
    .bind(format!("atrium/task-{task_id}"))
    .bind(run_started)
    .execute(pool)
    .await
    .expect("insert feature run");
    sqlx::query(
        "INSERT INTO review_decisions (id, run_id, task_id, source, verdict, feedback, \
         findings, policy_snapshot, created_at) \
         VALUES ($1, $2, $3, 'reviewer_agent', 'approve', 'Reviewed and verified.', \
         '[]'::jsonb, '{\"decision\":\"reviewer_approve\"}'::jsonb, $4::timestamptz)",
    )
    .bind(Uuid::now_v7())
    .bind(run_id)
    .bind(task_id)
    .bind(run_started)
    .execute(pool)
    .await
    .expect("insert reviewer decision");
    (task_id, run_id)
}

async fn insert_run(
    pool: &sqlx::PgPool,
    task_id: Uuid,
    attempt: i32,
    status: &str,
    failure_class: Option<&str>,
    failure_reason: Option<&str>,
    verify_output: Option<&str>,
    started_at: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
         verify_output, started_at, finished_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8::timestamptz, $8::timestamptz, \
         $8::timestamptz, $8::timestamptz)",
    )
    .bind(id)
    .bind(task_id)
    .bind(attempt)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .bind(verify_output)
    .bind(started_at)
    .execute(pool)
    .await
    .expect("insert run");
    id
}

#[tokio::test]
async fn autonomy_safeguards_migration_and_proposal_gate_links_report_regenerate() {
    let Some(db) = migrated_test_db_or_skip("autonomy_safeguards_proposals_report").await else {
        return;
    };
    // Re-applying the guarded migration DDL is idempotent.
    sqlx::raw_sql(include_str!("../migrations/0029_autonomy_safeguards.sql"))
        .execute(db.pool())
        .await
        .expect("reapply 0029 once");
    sqlx::raw_sql(include_str!("../migrations/0029_autonomy_safeguards.sql"))
        .execute(db.pool())
        .await
        .expect("reapply 0029 twice");
    let task_columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'tasks' ORDER BY ordinal_position",
    )
    .fetch_all(db.pool())
    .await
    .expect("task columns");
    for column in [
        "autonomy_session_id",
        "autonomy_proposal_id",
        "autonomy_scope",
    ] {
        assert!(
            task_columns.contains(&column.to_owned()),
            "missing {column}"
        );
    }
    let loop_has_pointer: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'project_loops' \
           AND column_name = 'active_autonomy_session_id')",
    )
    .fetch_one(db.pool())
    .await
    .expect("loop column");
    assert!(loop_has_pointer);

    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let owner = seed_account(&app.pool, "p906-safeguard-owner@example.test", "owner").await;
    let manager = seed_account(&app.pool, "p906-safeguard-manager@example.test", "member").await;

    // Human queue non-empty suppresses proposals and records the gate in report + audit.
    let human_project = seed_project(&app.pool, "p906-safeguard-human", "Human Queue", owner).await;
    add_membership(&app.pool, human_project, manager, "manager", owner).await;
    let session = login(&app, "p906-safeguard-manager@example.test").await;
    insert_task(
        &app.pool,
        human_project,
        "Human queued work",
        "ready",
        Some("programmer"),
        None,
        "2026-03-28T10:00:00Z",
    )
    .await;
    create_once_schedule(
        &app,
        &session,
        human_project,
        "Suppressed window",
        "2026-03-28T10:05:00.000Z",
        30,
        2,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .expect("tick human start");
    autonomy::tick(&app.pool, dt("2026-03-28T10:35:00.000Z"))
        .await
        .expect("tick human end");
    let human_sessions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{human_project}/autonomy/sessions"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        human_sessions.status,
        StatusCode::OK,
        "{}",
        human_sessions.text
    );
    let human_session_id = human_sessions.body["items"][0]["id"]
        .as_str()
        .expect("session id")
        .to_owned();
    let human_proposals = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{human_project}/autonomy/proposals?session_id={human_session_id}"
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        human_proposals.body["items"].as_array().unwrap().len(),
        0,
        "proposals must wait for an empty human queue"
    );
    let human_report = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{human_project}/autonomy/sessions/{human_session_id}/report"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(human_report.status, StatusCode::OK, "{}", human_report.text);
    assert_eq!(
        human_report.body["report"]["proposal_gate"]["suppression_reason"],
        "human_queue_not_empty"
    );
    assert!(
        human_report.body["report"]["proposal_gate"]["human_queue_depth"]
            .as_u64()
            .unwrap_or(0)
            >= 1
    );
    assert!(human_report.body["report"]["failure_streak"].is_object());
    assert!(human_report.body["report"]["budget"]["proposal_spend_micros"].is_number());

    // Empty human queue: deterministic validated proposal pass creates linked proposals.
    let proposal_project =
        seed_project(&app.pool, "p906-safeguard-props", "Proposal Project", owner).await;
    add_membership(&app.pool, proposal_project, manager, "manager", owner).await;
    insert_task(
        &app.pool,
        proposal_project,
        "Blocked work needing follow-up",
        "blocked",
        Some("reviewer"),
        None,
        "2026-03-28T10:06:00Z",
    )
    .await;
    let schedule_id = create_once_schedule(
        &app,
        &session,
        proposal_project,
        "Proposal window",
        "2026-03-28T10:05:00.000Z",
        30,
        2,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .expect("tick proposal start");
    autonomy::tick(&app.pool, dt("2026-03-28T10:35:00.000Z"))
        .await
        .expect("tick proposal end");
    let sessions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proposal_project}/autonomy/sessions"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(sessions.status, StatusCode::OK, "{}", sessions.text);
    let proposal_session_id = sessions.body["items"][0]["id"]
        .as_str()
        .expect("session id")
        .to_owned();
    let proposals = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{proposal_project}/autonomy/proposals?session_id={proposal_session_id}"
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(proposals.status, StatusCode::OK, "{}", proposals.text);
    let items = proposals.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["session_id"], proposal_session_id.as_str());
    assert_eq!(items[0]["role_key"], "programmer");
    assert_eq!(items[0]["state"], "proposed");
    let proposal_id = items[0]["id"].as_str().unwrap().to_owned();

    let report_v1 = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{proposal_project}/autonomy/sessions/{proposal_session_id}/report"
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(report_v1.status, StatusCode::OK, "{}", report_v1.text);
    assert_eq!(report_v1.body["version"], 1);
    assert_eq!(report_v1.body["trigger"], "window_end");
    assert!(report_v1.body["report"]["proposal_gate"]["suppression_reason"].is_null());
    assert_eq!(
        report_v1.body["report"]["proposals"][0]["session_id"],
        proposal_session_id.as_str()
    );
    assert!(
        report_v1.body["report"]["proposals"][0]["task_id"].is_null(),
        "promoted link is set only after human approval"
    );
    let hash_v1 = report_v1.body["content_hash"].as_str().unwrap().to_owned();
    let report_v1_id = report_v1.body["id"].as_str().unwrap().to_owned();

    // Regenerate appends an immutable on-demand version; unchanged inputs keep the same hash.
    app.set_now(dt("2026-03-28T10:36:00.000Z"));
    let regenerated = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{proposal_project}/autonomy/sessions/{proposal_session_id}/report/regenerate"
        ),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(regenerated.status, StatusCode::OK, "{}", regenerated.text);
    assert_eq!(regenerated.body["version"], 2);
    assert_eq!(regenerated.body["trigger"], "on_demand");
    assert_eq!(regenerated.body["content_hash"], hash_v1);
    assert_ne!(regenerated.body["id"], report_v1_id);
    let old_version = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{proposal_project}/autonomy/sessions/{proposal_session_id}/report?version=1"
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(old_version.status, StatusCode::OK, "{}", old_version.text);
    assert_eq!(old_version.body["id"], report_v1_id);
    let tamper = sqlx::query("UPDATE autonomy_reports SET report = '{}'::jsonb WHERE id = $1")
        .bind(Uuid::parse_str(&report_v1_id).unwrap())
        .execute(&app.pool)
        .await;
    assert!(tamper.is_err(), "old report version must stay immutable");
    let decisions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proposal_project}/autonomy/decisions"),
        session.read_headers(),
        None,
    )
    .await;
    let kinds: Vec<&str> = decisions.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"report.regenerated"));
    let regenerated_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'autonomy.report.regenerated'",
    )
    .bind(proposal_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(regenerated_audit >= 1);

    // Approving the proposal links the created task to its session, proposal and scope.
    app.set_now(dt("2026-03-28T10:40:00.000Z"));
    let approved = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proposal_project}/autonomy/proposals/{proposal_id}/approve"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["state"], "promoted");
    let task_id = approved.body["task_id"]
        .as_str()
        .expect("task id")
        .to_owned();
    let task_row = sqlx::query(
        "SELECT autonomy_session_id, autonomy_proposal_id, autonomy_scope FROM tasks WHERE id = $1",
    )
    .bind(Uuid::parse_str(&task_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("linked task row");
    let linked_session: Option<Uuid> = task_row.try_get("autonomy_session_id").unwrap();
    let linked_proposal: Option<Uuid> = task_row.try_get("autonomy_proposal_id").unwrap();
    let scope: Option<String> = task_row.try_get("autonomy_scope").unwrap();
    assert_eq!(
        linked_session,
        Some(Uuid::parse_str(&proposal_session_id).unwrap())
    );
    assert_eq!(
        linked_proposal,
        Some(Uuid::parse_str(&proposal_id).unwrap())
    );
    assert_eq!(
        scope.as_deref(),
        Some(format!("autonomy:{schedule_id}").as_str())
    );
    let task_view = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_view.status, StatusCode::OK, "{}", task_view.text);
    assert_eq!(
        task_view.body["autonomy_session_id"],
        proposal_session_id.as_str()
    );
    assert_eq!(task_view.body["autonomy_proposal_id"], proposal_id.as_str());
    assert_eq!(
        task_view.body["autonomy_scope"],
        format!("autonomy:{schedule_id}")
    );

    let report_v3 = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{proposal_project}/autonomy/sessions/{proposal_session_id}/report/regenerate"
        ),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(report_v3.status, StatusCode::OK, "{}", report_v3.text);
    assert_eq!(report_v3.body["version"], 3);
    assert_ne!(
        report_v3.body["content_hash"], hash_v1,
        "changed persisted proposal state changes the report hash"
    );
}

#[tokio::test]
async fn autonomy_features_show_only_the_latest_runs_verification_without_rewriting_history() {
    let db = support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let email = "feature-receipts@example.test";
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "feature-receipts", "Receipts", owner).await;
    let other = seed_project(&app.pool, "other-receipts", "Other", owner).await;
    let actor = login(&app, email).await;
    let start = "2026-03-28T10:05:00.000Z";
    create_once_schedule(&app, &actor, project, "Verify records", start, 30, 0).await;
    autonomy::tick(&app.pool, dt(start)).await.unwrap();
    let session: Uuid = sqlx::query_scalar("SELECT id FROM autonomy_sessions WHERE project_id=$1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let mut runs = Vec::new();
    for (index, label) in [
        "Timed out",
        "Reviewer failed",
        "No verify",
        "Incomplete receipt",
    ]
    .iter()
    .enumerate()
    {
        let task = insert_task(
            &app.pool,
            project,
            label,
            "blocked",
            Some("programmer"),
            Some(session),
            start,
        )
        .await;
        insert_run(
            &app.pool,
            task,
            1,
            "failed",
            Some("task_attributable"),
            Some("verify_failed"),
            Some("Previous attempt"),
            start,
        )
        .await;
        let reason = [
            "timeout",
            "reviewer_config_failed",
            "worktree_failed",
            "reviewer_config_failed",
        ][index];
        let run = insert_run(
            &app.pool,
            task,
            2,
            "failed",
            Some(if reason == "reviewer_config_failed" {
                "configuration"
            } else {
                "infrastructure"
            }),
            Some(reason),
            Some("Unrelated later diagnostic"),
            start,
        )
        .await;
        runs.push(run);
        if index == 2 {
            continue;
        }
        sqlx::query("UPDATE runs SET verify_command='verify.sh',verify_exit_code=0 WHERE id=$1")
            .bind(run)
            .execute(&app.pool)
            .await
            .unwrap();
        let receipt = if index == 3 {
            json!({"result":{"verify":{"exit_code":0,"timed_out":false}}})
        } else {
            json!({"result":{"verify":{
                "command":"verify.sh", "exit_code":0, "timed_out":index==0, "duration_ms":42,
                "output_truncated":index==0,
                "output":if index==0 { "partial password=TEST_ReviewSecret" } else { "" }
            }}})
        };
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, idempotency_key, result)
             VALUES ($1,$2,$3,$4,'run_task','failed',$5,$6)"
        ).bind(Uuid::now_v7()).bind(project).bind(task).bind(run).bind(format!("feature:{run}"))
            .bind(receipt).execute(&app.pool).await.unwrap();
    }
    let (_, legacy) = insert_feature(&app.pool, project, session, "Legacy approval", start).await;
    runs.push(legacy);
    insert_task(
        &app.pool,
        project,
        "No run",
        "ready",
        Some("programmer"),
        Some(session),
        start,
    )
    .await;
    let path = format!("/api/v1/projects/{project}/autonomy/sessions/{session}");
    for (suffix, key) in [("", "features"), ("/features", "items")] {
        let response = send(
            &app,
            Method::GET,
            &format!("{path}{suffix}"),
            actor.read_headers(),
            None,
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert!(!response.text.contains("Unrelated later diagnostic"));
        assert!(!response.text.contains("Previous attempt"));
        assert!(!response.text.contains("TEST_ReviewSecret"));
        let cards = response.body[key].as_array().unwrap();
        assert_eq!(cards.len(), 6);
        let card = |i: usize| {
            cards
                .iter()
                .find(|c| c["run_id"] == runs[i].to_string())
                .unwrap()
        };
        assert_eq!(card(0)["verify_output"], "partial password=[REDACTED]");
        assert_eq!(card(0)["verify_exit_code"], 0);
        assert_eq!(card(0)["verify_timed_out"], true);
        assert_eq!(card(0)["verify_duration_ms"], 42);
        assert_eq!(card(0)["verify_output_truncated"], true);
        assert_eq!(card(1)["verify_output"], "");
        assert_eq!(card(1)["verify_timed_out"], false);
        assert_eq!(card(1)["verify_output_truncated"], false);
        assert!(card(2).get("verify_output").is_none());
        assert!(card(2).get("verify_timed_out").is_none());
        assert!(card(3).get("verify_output").is_none());
        assert_eq!(card(4)["verify_output"], "tests passed");
        assert!(card(4).get("verify_duration_ms").is_none());
        assert!(card(4).get("verify_timed_out").is_none());
        assert!(card(4).get("verify_output_truncated").is_none());
        assert_eq!(card(4)["can_decide"], true);
        let no_run = cards.iter().find(|c| c["title"] == "No run").unwrap();
        assert!(no_run.get("run_id").is_none());
        assert!(no_run.get("verify_timed_out").is_none());
        let wrong = send(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{other}/autonomy/sessions/{session}{suffix}"),
            actor.read_headers(),
            None,
        )
        .await;
        assert_eq!(wrong.status, StatusCode::NOT_FOUND);
    }
    let original: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runs WHERE id=ANY($1) AND verify_output='Unrelated later diagnostic'",
    )
    .bind(&runs)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(original, 4);
    db.cleanup().await.unwrap();
}

// Measure executions on one connection, including both custom and generic plans.
async fn executions(conn: &mut sqlx::PgConnection) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(custom_plans + generic_plans),0)::bigint FROM pg_prepared_statements",
    )
    .fetch_one(conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn autonomy_features_batch_decisions_with_per_run_history_limits() {
    let db = support::db::TestDatabase::create_migrated().await.unwrap();
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let email = "feature-history@example.test";
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "feature-history", "History", owner).await;
    let actor = login(&app, email).await;
    let start = "2026-03-28T10:05:00.000Z";
    create_once_schedule(&app, &actor, project, "History", start, 30, 0).await;
    autonomy::tick(&app.pool, dt(start)).await.unwrap();
    let session: Uuid = sqlx::query_scalar("SELECT id FROM autonomy_sessions WHERE project_id=$1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();

    // Reserve all but one connection so the HTTP handler and both probes use
    // the same PostgreSQL session, even when the pool has other idle clients.
    let mut reserved = Vec::new();
    for _ in 1..app.pool.options().get_max_connections() {
        reserved.push(app.pool.acquire().await.unwrap());
    }
    let path = format!("/api/v1/projects/{project}/autonomy/sessions/{session}/features");
    let mut single_cost = 0;
    for (index, count) in [49, 50].into_iter().enumerate() {
        let label = format!("History {count}");
        let (task, run) = insert_feature(&app.pool, project, session, &label, start).await;
        // The human is exactly 50th or 51st. Tied agent decisions use descending UUID.
        sqlx::query(
            "INSERT INTO review_decisions
             (id,run_id,task_id,source,actor_account_id,verdict,feedback,findings,policy_snapshot,created_at)
             SELECT lpad(($4::int + n)::text,32,'0')::uuid,$1,$2,
                    CASE WHEN n=0 THEN 'human' ELSE 'reviewer_agent' END,
                    CASE WHEN n=0 THEN $3::uuid END,'approve','feedback '||n,
                    jsonb_build_array(n),'{}', '2026-03-28 10:07Z'::timestamptz
                      + CASE WHEN n=0 THEN interval '0' ELSE interval '1 minute' END
             FROM generate_series(0,$5::int) n"
        ).bind(run).bind(task).bind(owner).bind(100 + i32::try_from(index).unwrap()*100)
            .bind(count).execute(&app.pool).await.unwrap();
        if index == 0 {
            sqlx::query(
                "INSERT INTO worker_commands (id,project_id,task_id,run_id,kind,status,idempotency_key,created_at)
                 SELECT lpad(n::text,32,'0')::uuid,$1,$2,$3,
                    CASE WHEN n=4 THEN 'run_task' ELSE 'merge_run' END,'failed','command:'||n,
                    CASE WHEN n=3 THEN '2026-03-28 10:07Z' ELSE '2026-03-28 10:08Z' END::timestamptz
                 FROM generate_series(1,4) n"
            ).bind(project).bind(task).bind(run).execute(&app.pool).await.unwrap();
            let before = executions(&mut app.pool.acquire().await.unwrap()).await;
            let response = send(&app, Method::GET, &path, actor.read_headers(), None).await;
            assert_eq!(response.status, StatusCode::OK, "{}", response.text);
            assert_eq!(response.body["items"].as_array().unwrap().len(), 1);
            single_cost = executions(&mut app.pool.acquire().await.unwrap()).await - before;
        }
    }
    sqlx::query(
        "WITH extra AS (
           INSERT INTO tasks (id, project_id, title, kind, status, autonomy_session_id, created_at)
           SELECT gen_random_uuid(), $1, 'Extra '||n, 'implementation', 'review', $2,
                  '2026-03-28 10:10Z'::timestamptz + n * interval '1 second'
           FROM generate_series(1,199) n RETURNING id
         )
         INSERT INTO runs (id, task_id, attempt_number, status)
         SELECT gen_random_uuid(), id, 1, 'waiting_for_approval' FROM extra",
    )
    .bind(project)
    .bind(session)
    .execute(&app.pool)
    .await
    .unwrap();
    let before = executions(&mut app.pool.acquire().await.unwrap()).await;
    let response = send(&app, Method::GET, &path, actor.read_headers(), None).await;
    let full_cost = executions(&mut app.pool.acquire().await.unwrap()).await - before;
    drop(reserved);
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert!(single_cost > 1);
    assert_eq!(full_cost, single_cost);
    let cards = response.body["items"].as_array().unwrap();
    assert_eq!(cards.len(), 200);
    assert_eq!(cards[199]["title"], "Extra 198");
    let card = |label: &str| cards.iter().find(|c| c["title"] == label).unwrap();
    let decided = card("History 49");
    assert_eq!(decided["reviewer_feedback"], "feedback 49");
    assert_eq!(decided["reviewer_findings"], json!([49]));
    assert_eq!(decided["decision"]["actor_account_id"], owner.to_string());
    assert_eq!(
        decided["decision"]["merge_command_id"],
        Uuid::from_u128(2).to_string()
    );
    assert_eq!(decided["decision"]["merged"], true);
    assert_eq!(decided["can_decide"], false);
    assert_eq!(decided["can_request_changes"], false);
    let hidden = card("History 50");
    assert_eq!(hidden["reviewer_feedback"], "feedback 50");
    assert!(hidden.get("decision").is_none());
    assert_eq!(hidden["can_decide"], false);
    assert_eq!(hidden["can_request_changes"], false);
    assert_eq!(card("Extra 1")["can_decide"], true);
    assert_eq!(card("Extra 1")["can_request_changes"], true);
    let task = hidden["task_id"].as_str().unwrap();
    let run = Uuid::parse_str(hidden["run_id"].as_str().unwrap()).unwrap();
    let url = format!("{path}/{task}/decision");
    for decision in ["approve", "reject", "approve"] {
        let response = send_json(
            &app,
            Method::POST,
            &url,
            actor.mutation_headers(),
            Some(&json!({"decision":decision, "run_id":run, "note":"Different note"})),
        )
        .await;
        if decision == "reject" {
            response.assert_error(StatusCode::CONFLICT, "conflict");
        } else {
            assert_eq!(response.status, StatusCode::OK);
            assert_eq!(response.body["replayed"], true);
            assert_eq!(response.body["note"], "feedback 0");
            assert_eq!(&response.body["feature"], hidden);
        }
    }
    let ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM review_decisions WHERE run_id=$1 AND source='human'")
            .bind(run)
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(ids, [Uuid::from_u128(0x200)]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn autonomy_feature_review_is_human_only_audited_and_enforces_decisions() {
    let Some(db) = migrated_test_db_or_skip("autonomy_feature_review_safeguards").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let owner = seed_account(&app.pool, "p906-review-owner@example.test", "owner").await;
    let manager = seed_account(&app.pool, "p906-review-manager@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p906-review-viewer@example.test", "member").await;
    let project = seed_project(&app.pool, "p906-review", "Review Project", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let session = login(&app, "p906-review-manager@example.test").await;
    let viewer_session = login(&app, "p906-review-viewer@example.test").await;

    create_once_schedule(
        &app,
        &session,
        project,
        "Feature window",
        "2026-03-28T10:05:00.000Z",
        30,
        0,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .expect("tick feature session start");
    let sessions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions?state=running"),
        session.read_headers(),
        None,
    )
    .await;
    let session_id = sessions.body["items"][0]["id"]
        .as_str()
        .expect("session id")
        .to_owned();
    let session_uuid = Uuid::parse_str(&session_id).unwrap();
    let pointer: Option<Uuid> = sqlx::query_scalar(
        "SELECT active_autonomy_session_id FROM project_loops WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(pointer, Some(session_uuid));

    let (reject_task, reject_run) = insert_feature(
        &app.pool,
        project,
        session_uuid,
        "Feature to reject",
        "2026-03-28T10:06:00Z",
    )
    .await;
    let (changes_task, changes_run) = insert_feature(
        &app.pool,
        project,
        session_uuid,
        "Feature needing changes",
        "2026-03-28T10:06:30Z",
    )
    .await;
    let (approve_task, approve_run) = insert_feature(
        &app.pool,
        project,
        session_uuid,
        "Feature to approve",
        "2026-03-28T10:07:00Z",
    )
    .await;
    app.set_now(dt("2026-03-28T10:10:00.000Z"));

    // Generic run review endpoint refuses autonomy-linked runs without persisting a decision.
    let generic = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{approve_run}/review"),
        session.mutation_headers(),
        Some(&json!({"decision": "approve"})),
    )
    .await;
    generic.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        generic.body["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("autonomy")
    );
    let human_decisions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM review_decisions WHERE run_id = $1 AND source = 'human'",
    )
    .bind(approve_run)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(human_decisions, 0);

    let decision_path = |task: Uuid| {
        format!(
            "/api/v1/projects/{project}/autonomy/sessions/{session_id}/features/{task}/decision"
        )
    };

    // Viewer lacks TaskReview and cannot decide.
    let denied = send_json(
        &app,
        Method::POST,
        &decision_path(approve_task),
        viewer_session.mutation_headers(),
        Some(&json!({
            "decision": "approve",
            "run_id": approve_run,
        })),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Stale run id and missing request-changes note are rejected without writes.
    let stale = send_json(
        &app,
        Method::POST,
        &decision_path(approve_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "approve",
            "run_id": Uuid::now_v7(),
        })),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "conflict");
    let missing_note = send_json(
        &app,
        Method::POST,
        &decision_path(changes_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "request_changes",
            "run_id": changes_run,
        })),
    )
    .await;
    missing_note.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // A logout while the final audit waits must roll back both decisions,
    // including the already written merge command.
    let short = login(&app, "p906-review-manager@example.test").await;
    let path = decision_path(approve_task);
    let body = json!({"decision":"approve","run_id":approve_run});
    let expired = support::db::during_write(
        &app.pool,
        "autonomy_decisions",
        send_json(
            &app,
            Method::POST,
            &path,
            short.mutation_headers(),
            Some(&body),
        ),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=$2 WHERE id=$1 RETURNING id")
                .bind(short.session_id)
                .bind(dt("2026-03-28T10:10:00.000Z"))
                .fetch_one(&app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    assert_eq!(expired.status, StatusCode::UNAUTHORIZED, "{}", expired.text);
    let waiting:bool=sqlx::query_scalar(
        "SELECT status='waiting_for_approval' AND NOT EXISTS(SELECT FROM review_decisions WHERE run_id=$1 AND source='human')
            AND NOT EXISTS(SELECT FROM worker_commands WHERE run_id=$1 AND kind='merge_run') FROM runs WHERE id=$1")
        .bind(approve_run).fetch_one(&app.pool).await.unwrap();
    assert!(waiting);

    // Request changes requeues the task and is idempotent for the same decision.
    let changes = send_json(
        &app,
        Method::POST,
        &decision_path(changes_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "request_changes",
            "note": "Add a regression test first.",
            "run_id": changes_run,
        })),
    )
    .await;
    assert_eq!(changes.status, StatusCode::OK, "{}", changes.text);
    assert_eq!(changes.body["decision"], "request_changes");
    assert_eq!(changes.body["task_status"], "ready");
    assert_eq!(changes.body["replayed"], false);
    assert!(changes.body["next_run_command_id"].as_str().is_some());
    let changes_again = send_json(
        &app,
        Method::POST,
        &decision_path(changes_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "request_changes",
            "note": "Add a regression test first.",
            "run_id": changes_run,
        })),
    )
    .await;
    assert_eq!(
        changes_again.status,
        StatusCode::OK,
        "{}",
        changes_again.text
    );
    assert_eq!(changes_again.body["replayed"], true);
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(changes_task)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        queued, 1,
        "replayed decision never enqueues a second command"
    );
    let changes_review: (String, String) = sqlx::query_as(
        "SELECT source, verdict FROM review_decisions WHERE run_id = $1 AND source = 'human'",
    )
    .bind(changes_run)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        changes_review,
        ("human".to_owned(), "request_changes".to_owned())
    );

    // Reject requires a note, blocks the task, fails the run, keeps the branch and audits.
    let reject_missing = send_json(
        &app,
        Method::POST,
        &decision_path(reject_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "reject",
            "run_id": reject_run,
        })),
    )
    .await;
    reject_missing.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let reject = send_json(
        &app,
        Method::POST,
        &decision_path(reject_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "reject",
            "note": "Does not satisfy the acceptance criteria.",
            "run_id": reject_run,
        })),
    )
    .await;
    assert_eq!(reject.status, StatusCode::OK, "{}", reject.text);
    assert_eq!(reject.body["task_status"], "blocked");
    assert_eq!(reject.body["run_status"], "failed");
    assert_eq!(reject.body["merged"], false);
    let rejected_task: (String, Option<String>) =
        sqlx::query_as("SELECT status, branch_name FROM tasks WHERE id = $1")
            .bind(reject_task)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(rejected_task.0, "blocked");
    assert!(
        rejected_task.1.is_some(),
        "branch kept for human inspection"
    );
    let rejected_run: (String, Option<String>) =
        sqlx::query_as("SELECT status, failure_reason FROM runs WHERE id = $1")
            .bind(reject_run)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        rejected_run,
        ("failed".to_owned(), Some("review_rejected".to_owned()))
    );
    let reject_conflict = send_json(
        &app,
        Method::POST,
        &decision_path(reject_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "request_changes",
            "note": "Try another path",
            "run_id": reject_run,
        })),
    )
    .await;
    reject_conflict.assert_error(StatusCode::CONFLICT, "conflict");

    // Approve delegates to the shared review service and enqueues a merge command.
    let approve = send_json(
        &app,
        Method::POST,
        &decision_path(approve_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "approve",
            "run_id": approve_run,
        })),
    )
    .await;
    assert_eq!(approve.status, StatusCode::OK, "{}", approve.text);
    assert_eq!(approve.body["decision"], "approve");
    assert_eq!(approve.body["task_status"], "review");
    assert_eq!(approve.body["run_status"], "running");
    assert_eq!(approve.body["merged"], true);
    let merge_command_id = approve.body["merge_command_id"]
        .as_str()
        .expect("merge command id")
        .to_owned();
    let merge_row: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(approve_run)
    .fetch_optional(&app.pool)
    .await
    .unwrap();
    assert_eq!(merge_row.map(|id| id.to_string()), Some(merge_command_id));

    // Autonomy decisions, audit and events recorded all three feature decisions.
    let decision_kinds: Vec<String> = sqlx::query_scalar(
        "SELECT kind FROM autonomy_decisions WHERE session_id = $1 AND kind LIKE 'feature.%' ORDER BY created_at",
    )
    .bind(session_uuid)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    for expected in [
        "feature.approved",
        "feature.changes_requested",
        "feature.rejected",
    ] {
        assert!(
            decision_kinds.iter().any(|kind| kind == expected),
            "missing autonomy decision {expected}"
        );
    }
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'autonomy.feature.decided'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 3, "one audit row per unique feature decision");
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'autonomy.feature_decided'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(event_count, 3);

    // Session detail and the features route expose persisted cards with decisions and no stale
    // decide buttons.
    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{session_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    let cards = detail.body["features"].as_array().expect("features array");
    assert_eq!(cards.len(), 3);
    for card in cards {
        assert_eq!(card["can_decide"], false);
        assert_eq!(card["can_request_changes"], false);
        assert!(card["decision"].is_object());
    }
    let features_route = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{session_id}/features"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        features_route.status,
        StatusCode::OK,
        "{}",
        features_route.text
    );
    assert_eq!(features_route.body["items"].as_array().unwrap().len(), 3);

    // Terminal session refuses request-changes (would requeue outside the session) but allows
    // approve/reject on features still waiting.
    autonomy::tick(&app.pool, dt("2026-03-28T10:35:00.000Z"))
        .await
        .expect("tick feature session end");
    let (late_task, late_run) = insert_feature(
        &app.pool,
        project,
        session_uuid,
        "Late feature in ended session",
        "2026-03-28T10:20:00Z",
    )
    .await;
    app.set_now(dt("2026-03-28T10:36:00.000Z"));
    let late_changes = send_json(
        &app,
        Method::POST,
        &decision_path(late_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "request_changes",
            "note": "Requeue after session end should fail",
            "run_id": late_run,
        })),
    )
    .await;
    late_changes.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        late_changes.body["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("session has ended")
    );
    let late_reject = send_json(
        &app,
        Method::POST,
        &decision_path(late_task),
        session.mutation_headers(),
        Some(&json!({
            "decision": "reject",
            "note": "Rejected after the session ended",
            "run_id": late_run,
        })),
    )
    .await;
    assert_eq!(late_reject.status, StatusCode::OK, "{}", late_reject.text);
    assert_eq!(late_reject.body["task_status"], "blocked");
}

#[tokio::test]
async fn autonomy_linked_run_never_auto_merges_under_full_autonomy() {
    let Some(db) = migrated_test_db_or_skip("autonomy_no_auto_merge").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let owner = seed_account(&app.pool, "p906-merge-owner@example.test", "owner").await;
    let manager = seed_account(&app.pool, "p906-merge-manager@example.test", "member").await;
    let project = seed_project(&app.pool, "p906-merge", "Merge Guard", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let session = login(&app, "p906-merge-manager@example.test").await;
    sqlx::query("UPDATE projects SET verify_command = 'verify.sh' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    create_once_schedule(
        &app,
        &session,
        project,
        "Merge guard window",
        "2026-03-28T10:05:00.000Z",
        30,
        0,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .expect("tick merge guard start");
    let session_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM autonomy_sessions WHERE project_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    // Even if the review mode changes to full autonomy, autonomy-linked work must never auto-merge.
    sqlx::query("UPDATE projects SET review_policy = 'full_autonomy' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let task = insert_task(
        &app.pool,
        project,
        "Autonomy linked task",
        "ready",
        Some("programmer"),
        Some(session_id),
        "2026-03-28T10:06:00Z",
    )
    .await;
    sqlx::query("UPDATE tasks SET branch_name = $2 WHERE id = $1")
        .bind(task)
        .bind(format!("atrium/task-{task}"))
        .execute(&app.pool)
        .await
        .unwrap();
    let worker = seed_worker(&app.pool, "p906-merge-worker").await;
    let queue = QueueService::new(app.pool.clone());
    let now = dt("2026-03-28T10:10:00.000Z");
    // Admission must reserve the implementation and independent review before claim.
    let queued = queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: None,
            priority: None,
            actor: QueueActor::User(manager),
            now,
        })
        .await
        .expect("queue linked task");
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now,
        })
        .await
        .expect("claim")
        .expect("claimed command");
    assert_eq!(claimed.command.id, queued.command.id);
    let run_id = claimed.run.as_ref().expect("run").id;
    let result = RunTaskResult {
        branch_name: Some(format!("atrium/task-{task}")),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: Vec::new(),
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
        agent: None,
        reviewer: Some(ReviewerOutcome {
            model: None,
            verdict: Some(WireVerdict::Approve),
            findings: Vec::new(),
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_p906".to_owned()),
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed task".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    };
    queue
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: worker,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(result).expect("result json")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: claimed.command.started_at,
                finished_at: Some(now),
                now,
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete run_task");
    let merge_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE run_id = $1 AND kind = 'merge_run'",
    )
    .bind(run_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        merge_commands, 0,
        "autonomy-linked runs never auto-enqueue merge"
    );
    let task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(task_status, "review");
    let run_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(run_status, "waiting_for_approval");
    let awaiting_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'review.awaiting_human' \
         AND metadata->>'autonomy_linked' = 'true'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(awaiting_audit >= 1);
}

#[tokio::test]
async fn autonomy_mid_session_cancellation_resets_both_failure_counts() {
    let Some(db) = migrated_test_db_or_skip("autonomy_cancellation_reset").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let email = "p906-cancel-owner@example.test";
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "p906-cancel", "Cancel Gate", owner).await;
    let session = login(&app, email).await;
    create_once_schedule(
        &app,
        &session,
        project,
        "Cancellation window",
        "2026-03-28T10:05:00.000Z",
        30,
        0,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .unwrap();
    let id: Uuid = sqlx::query_scalar("SELECT id FROM autonomy_sessions WHERE project_id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let task = insert_task(
        &app.pool,
        project,
        "Cancelled run",
        "blocked",
        Some("programmer"),
        None,
        "2026-03-28T10:05:30Z",
    )
    .await;
    let failure = ("failed", Some("task_attributable"), Some("verify_failed"));
    for (attempt, (status, class, reason)) in [
        (1, failure),
        (2, ("failed", Some("infrastructure"), Some("lease_expired"))),
        (3, ("cancelled", None, None)),
        (4, failure),
        (5, failure),
    ] {
        insert_run(
            &app.pool,
            task,
            attempt,
            status,
            class,
            reason,
            None,
            &format!("2026-03-28T10:06:0{attempt}Z"),
        )
        .await;
    }
    autonomy::tick(&app.pool, dt("2026-03-28T10:07:00.000Z"))
        .await
        .unwrap();
    let state: String = sqlx::query_scalar("SELECT state FROM autonomy_sessions WHERE id = $1")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(state, "running", "only two failures since cancellation");
    autonomy::tick(&app.pool, dt("2026-03-28T10:36:00.000Z"))
        .await
        .unwrap();
    let report = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{id}/report"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.text);
    let streak = &report.body["report"]["failure_streak"];
    assert_eq!(streak["task_attributable_failures"], 2);
    assert_eq!(streak["excluded_infrastructure_failures"], 0);
    assert_eq!(streak["tripped"], false);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn autonomy_mid_session_failure_streak_and_review_mode_stop() {
    let Some(db) = migrated_test_db_or_skip("autonomy_mid_session_gates").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let owner = seed_account(&app.pool, "p906-gate-owner@example.test", "owner").await;
    let manager = seed_account(&app.pool, "p906-gate-manager@example.test", "member").await;

    // Repeated task-attributable failure streak stops the session; infrastructure failures are
    // excluded and never advance or reset the streak.
    let fail_project = seed_project(&app.pool, "p906-gate-fail", "Failure Gate", owner).await;
    add_membership(&app.pool, fail_project, manager, "manager", owner).await;
    let session = login(&app, "p906-gate-manager@example.test").await;
    create_once_schedule(
        &app,
        &session,
        fail_project,
        "Failure window",
        "2026-03-28T10:05:00.000Z",
        30,
        0,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .expect("tick failure start");
    let fail_session: Uuid = sqlx::query_scalar(
        "SELECT id FROM autonomy_sessions WHERE project_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(fail_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let fail_task = insert_task(
        &app.pool,
        fail_project,
        "Failing task",
        "blocked",
        Some("programmer"),
        None,
        "2026-03-28T10:05:30Z",
    )
    .await;
    insert_run(
        &app.pool,
        fail_task,
        1,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("assertion failed"),
        "2026-03-28T10:06:00Z",
    )
    .await;
    insert_run(
        &app.pool,
        fail_task,
        2,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("assertion failed again"),
        "2026-03-28T10:07:00Z",
    )
    .await;
    insert_run(
        &app.pool,
        fail_task,
        3,
        "failed",
        Some("infrastructure"),
        Some("lease_expired"),
        None,
        "2026-03-28T10:08:00Z",
    )
    .await;
    insert_run(
        &app.pool,
        fail_task,
        4,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("error MSB3026: could not copy file"),
        "2026-03-28T10:09:00Z",
    )
    .await;
    // A long gap of infrastructure failures must not hide either earlier task failure.
    // Equal timestamps exercise the run-id tiebreaker across query pages.
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
         started_at, finished_at, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, n, 'failed', 'infrastructure', 'lease_expired', \
         $2, $2, $2, $2 FROM generate_series(5, 204) AS n",
    )
    .bind(fail_task)
    .bind(dt("2026-03-28T10:09:30.000Z"))
    .execute(&app.pool)
    .await
    .unwrap();
    autonomy::tick(&app.pool, dt("2026-03-28T10:10:00.000Z"))
        .await
        .expect("tick after two failures + infra");
    let still_running: String =
        sqlx::query_scalar("SELECT state FROM autonomy_sessions WHERE id = $1")
            .bind(fail_session)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        still_running, "running",
        "infrastructure failures are excluded"
    );
    insert_run(
        &app.pool,
        fail_task,
        205,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("third real failure"),
        "2026-03-28T10:11:00Z",
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:12:00.000Z"))
        .await
        .expect("tick third failure");
    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{fail_project}/autonomy/sessions/{fail_session}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["state"], "stopped");
    assert_eq!(detail.body["stop_reason"], "repeated_failure");
    assert!(
        detail.body["stop_detail"]
            .as_str()
            .unwrap_or("")
            .contains("task-attributable")
    );
    assert_eq!(detail.body["report_version"], 1);
    let report = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{fail_project}/autonomy/sessions/{fail_session}/report"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.text);
    assert_eq!(report.body["trigger"], "stop");
    let streak = &report.body["report"]["failure_streak"];
    assert_eq!(streak["task_attributable_failures"], 3);
    assert_eq!(streak["excluded_infrastructure_failures"], 202);
    assert_eq!(streak["tripped"], true);
    let pointer: Option<Uuid> = sqlx::query_scalar(
        "SELECT active_autonomy_session_id FROM project_loops WHERE project_id = $1",
    )
    .bind(fail_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(pointer.is_none(), "failed session clears the loop pointer");
    let stop_decision: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'reason' FROM autonomy_decisions \
         WHERE session_id = $1 AND kind = 'session.stopped' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(fail_session)
    .fetch_optional(&app.pool)
    .await
    .unwrap();
    assert_eq!(stop_decision.as_deref(), Some("repeated_failure"));

    // A succeeded run resets the session failure streak.
    let reset_project = seed_project(&app.pool, "p906-gate-reset", "Reset Gate", owner).await;
    add_membership(&app.pool, reset_project, manager, "manager", owner).await;
    create_once_schedule(
        &app,
        &session,
        reset_project,
        "Reset window",
        "2026-03-28T10:05:00.000Z",
        30,
        0,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .expect("tick reset start");
    let reset_session: Uuid = sqlx::query_scalar(
        "SELECT id FROM autonomy_sessions WHERE project_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(reset_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let reset_task = insert_task(
        &app.pool,
        reset_project,
        "Reset task",
        "blocked",
        Some("programmer"),
        None,
        "2026-03-28T10:05:30Z",
    )
    .await;
    insert_run(
        &app.pool,
        reset_task,
        1,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("failure one"),
        "2026-03-28T10:06:00Z",
    )
    .await;
    insert_run(
        &app.pool,
        reset_task,
        2,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("failure two"),
        "2026-03-28T10:07:00Z",
    )
    .await;
    insert_run(
        &app.pool,
        reset_task,
        3,
        "succeeded",
        None,
        None,
        None,
        "2026-03-28T10:08:00Z",
    )
    .await;
    insert_run(
        &app.pool,
        reset_task,
        4,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("failure after success"),
        "2026-03-28T10:09:00Z",
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:10:00.000Z"))
        .await
        .expect("tick reset eval");
    let reset_state: String =
        sqlx::query_scalar("SELECT state FROM autonomy_sessions WHERE id = $1")
            .bind(reset_session)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(reset_state, "running", "succeeded run resets the streak");

    // Review-mode change mid-session stops the session with the normative message and report.
    let mode_project = seed_project(&app.pool, "p906-gate-mode", "Mode Gate", owner).await;
    add_membership(&app.pool, mode_project, manager, "manager", owner).await;
    create_once_schedule(
        &app,
        &session,
        mode_project,
        "Mode window",
        "2026-03-28T10:05:00.000Z",
        30,
        0,
    )
    .await;
    autonomy::tick(&app.pool, dt("2026-03-28T10:05:00.000Z"))
        .await
        .expect("tick mode start");
    let mode_session: Uuid = sqlx::query_scalar(
        "SELECT id FROM autonomy_sessions WHERE project_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(mode_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE projects SET review_policy = 'full_autonomy' WHERE id = $1")
        .bind(mode_project)
        .execute(&app.pool)
        .await
        .unwrap();
    autonomy::tick(&app.pool, dt("2026-03-28T10:10:00.000Z"))
        .await
        .expect("tick mode stop");
    let mode_detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{mode_project}/autonomy/sessions/{mode_session}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(mode_detail.status, StatusCode::OK, "{}", mode_detail.text);
    assert_eq!(mode_detail.body["state"], "stopped");
    assert_eq!(mode_detail.body["stop_reason"], "review_mode_autonomous");
    assert_eq!(
        mode_detail.body["stop_detail"],
        human_review_required_message()
    );
    assert_eq!(mode_detail.body["report_version"], 1);
    let mode_report = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{mode_project}/autonomy/sessions/{mode_session}/report"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(mode_report.status, StatusCode::OK, "{}", mode_report.text);
    assert_eq!(mode_report.body["report"]["state"], "stopped");
    assert_eq!(
        mode_report.body["report"]["stop_reason"],
        "review_mode_autonomous"
    );
    let mode_pointer: Option<Uuid> = sqlx::query_scalar(
        "SELECT active_autonomy_session_id FROM project_loops WHERE project_id = $1",
    )
    .bind(mode_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(mode_pointer.is_none());
    let mode_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'autonomy.session.stopped'",
    )
    .bind(mode_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(mode_audit >= 1);
    let mode_event: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'autonomy.session_stopped' \
         AND payload->>'stop_reason' = 'review_mode_autonomous'",
    )
    .bind(mode_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(mode_event >= 1);
}

#[tokio::test]
async fn stopped_loop_preserves_no_progress_and_only_attributes_explicit_human_stops() {
    let Some(db) = migrated_test_db_or_skip("autonomy_loop_stop_reason").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let email = "p906-loop-owner@example.test";
    let owner = seed_account(&app.pool, email, "owner").await;
    let session = login(&app, email).await;
    let start = "2026-03-28T10:05:00.000Z";
    for (slug, loop_reason, reason, detail) in [
        (
            "stall",
            Some("no_progress"),
            "no_progress",
            "The project loop stopped because it made no progress.",
        ),
        (
            "manual",
            Some("stopped_by_human"),
            "supervisor_stopped",
            "Project supervisor was stopped by a human.",
        ),
        (
            "legacy",
            None,
            "supervisor_stopped",
            "Project supervisor stopped.",
        ),
        (
            "other",
            Some("unexpected_error"),
            "supervisor_stopped",
            "Project supervisor stopped.",
        ),
    ] {
        let project = seed_project(&app.pool, slug, "Loop stop", owner).await;
        create_once_schedule(&app, &session, project, "Loop window", start, 30, 0).await;
        autonomy::tick(&app.pool, dt(start)).await.unwrap();
        let id: Uuid = sqlx::query_scalar(
            "UPDATE project_loops SET state = 'stopped', stop_reason = $2, \
             stopped_at = '2026-03-28T10:09:00Z' WHERE project_id = $1 \
             RETURNING active_autonomy_session_id",
        )
        .bind(project)
        .bind(loop_reason)
        .fetch_one(&app.pool)
        .await
        .unwrap();
        let url = format!("/api/v1/projects/{project}/autonomy/sessions/{id}");
        for time in ["2026-03-28T10:10:00.000Z", "2026-03-28T10:11:00.000Z"] {
            autonomy::tick(&app.pool, dt(time)).await.unwrap();
            let result = send(&app, Method::GET, &url, session.read_headers(), None).await;
            assert_eq!(result.status, StatusCode::OK, "{}", result.text);
            assert_eq!(result.body["state"], "stopped");
            assert_eq!(result.body["stop_reason"], reason, "{slug}");
            assert_eq!(result.body["stop_detail"], detail, "{slug}");
            assert_eq!(result.body["report_version"], 1);
            let report = send(
                &app,
                Method::GET,
                &format!("{url}/report"),
                session.read_headers(),
                None,
            )
            .await;
            assert_eq!(report.status, StatusCode::OK, "{}", report.text);
            assert_eq!(report.body["report"]["state"], "stopped");
            assert_eq!(report.body["report"]["stop_reason"], reason);

            let decisions: Vec<(String, String)> = sqlx::query_as(
                "SELECT payload->>'reason', feedback FROM autonomy_decisions \
                 WHERE session_id = $1 AND kind = 'session.stopped'",
            )
            .bind(id)
            .fetch_all(&app.pool)
            .await
            .unwrap();
            assert_eq!(decisions, [(reason.to_owned(), detail.to_owned())]);
            let audits: Vec<String> = sqlx::query_scalar(
                "SELECT metadata->>'reason' FROM audit_events \
                 WHERE project_id = $1 AND action = 'autonomy.session.stopped'",
            )
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .unwrap();
            assert_eq!(audits, [reason]);
            let events: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT (payload->>'session_id')::uuid, payload->>'stop_reason' FROM events \
                 WHERE project_id = $1 AND type = 'autonomy.session_stopped'",
            )
            .bind(project)
            .fetch_all(&app.pool)
            .await
            .unwrap();
            assert_eq!(events, [(id, reason.to_owned())]);
        }
    }
    db.cleanup().await.unwrap();
}
