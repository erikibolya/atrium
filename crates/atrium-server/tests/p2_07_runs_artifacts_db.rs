//! P2-07 real-Postgres run read models/evidence/events/cancel/review-gate and artifact
//! upload/download safety, limits, authz, audit/event and readiness tests.

#![allow(
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::format_collect,
    clippy::useless_vec
)]
#![allow(clippy::too_many_lines)]

mod p2_07_support;
mod support;

use std::fmt::Write as _;
use std::sync::Arc;

use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, PasswordHasher, SystemClock};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::queue::{
    AppendWorkerEventsRequest, ClaimContext, CommandKind, InsertReviewDecisionInput, QueueActor,
    QueueService, RunTransitionInput, UpdateRunInput, WorkerEventInput,
};
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, file_part, login, png_bytes, seed_account,
    seed_project, seed_worker, send, send_json, text_part, upload_artifact,
};
use support::db::migrated_test_db_or_skip;

async fn setup_run(
    app: &TestApp,
    project: Uuid,
    owner_email: &str,
) -> (Uuid, Uuid, atrium_server::queue::ClaimedCommand) {
    let owner_session = login(app, owner_email).await;
    let created = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        owner_session.mutation_headers(),
        Some(&json!({"title": "Run task", "priority": 3})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let task_id = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let queued = send_json(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/queue"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    let worker = seed_worker(&app.pool, &format!("worker-{}", Uuid::now_v7().simple())).await;
    let service = QueueService::new(app.pool.clone());
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("claim")
        .expect("command");
    let run = claimed.run.clone().expect("run");
    (task_id, run.id, claimed)
}

#[tokio::test]
async fn stopping_a_run_leaves_no_stranded_task_and_requires_an_explicit_retry() {
    let Some(db) = migrated_test_db_or_skip("stop-run-recovery").await else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "stop-run@example.test", "owner").await;
    let project = seed_project(&app.pool, "stop-run", owner).await;
    let session = login(&app, "stop-run@example.test").await;
    let (task, run, claimed) = setup_run(&app, project, "stop-run@example.test").await;
    let url = format!("/api/v1/runs/{run}/cancel");
    let stop = || async {
        let response = send_json(
            &app,
            Method::POST,
            &url,
            session.mutation_headers(),
            Some(&json!({"reason":"Operator stop password=TEST_StopSecret"})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["run"]["status"], "cancelled");
    };
    let persisted = || async {
        sqlx::query_as::<_,(String,Option<String>,i32,i32,i64,i64)>(
            "SELECT status,needs_attention_reason,attempts_used,infra_attempts,revision,
                (SELECT count(*) FROM worker_commands WHERE task_id=$1 AND status IN ('queued','claimed','running'))
                FROM tasks WHERE id=$1"
        ).bind(task).fetch_one(&app.pool).await.unwrap()
    };
    let before = persisted().await;
    assert_eq!(before.0, "running");
    assert_eq!(before.2, 1);
    let mut stale = session.mutation_headers();
    stale.insert(header::IF_MATCH, "W/\"999999\"".parse().unwrap());
    send_json(&app, Method::POST, &url, stale, Some(&json!({})))
        .await
        .assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(persisted().await, before);
    stop().await;
    let stopped = persisted().await;
    assert_eq!(
        stopped,
        (
            "blocked".into(),
            Some("run_stopped".into()),
            0,
            0,
            before.4 + 1,
            0
        )
    );
    stop().await;
    assert_eq!(persisted().await, stopped);
    let retry = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/queue"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":stopped.4})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    let queued = persisted().await;
    assert_eq!(queued, ("ready".into(), None, 0, 0, stopped.4 + 1, 1));
    stop().await;
    assert_eq!(persisted().await, queued);
    let next = QueueService::new(app.pool.clone())
        .claim_next(&ClaimContext {
            worker_id: claimed.command.worker_id.unwrap(),
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .unwrap()
        .expect("explicit retry");
    let second = next.run.unwrap();
    assert_ne!(second.id, run);
    assert_eq!(second.attempt_number, 2);
    stop().await;
    assert_eq!(
        persisted().await,
        ("running".into(), None, 1, 0, queued.4 + 1, 1)
    );
    let audit: Vec<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE action='run.stopped' AND target_id=$1",
    )
    .bind(run)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["reason"], "Operator stop password=[REDACTED]");
    assert_eq!(audit[0]["task_blocked"], true);
    let reservations:Vec<(Uuid,String,Option<String>)>=sqlx::query_as(
        "SELECT run_id,status,released_reason FROM budget_reservations WHERE task_id=$1 ORDER BY created_at,id"
    ).bind(task).fetch_all(&app.pool).await.unwrap();
    assert_eq!(
        reservations,
        vec![
            (run, "released".into(), Some("cancelled".into())),
            (second.id, "active".into(), None)
        ]
    );
}

#[tokio::test]
async fn runs_detail_evidence_events_cancel_and_review_gate() {
    let Some(db) =
        migrated_test_db_or_skip("runs_detail_evidence_events_cancel_and_review_gate").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "run-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "run-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "run-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "run-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "run-outsider@example.test", "member").await;
    let project = seed_project(&app.pool, "run-project", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let _owner_session = login(&app, "run-owner@example.test").await;
    let member_session = login(&app, "run-member@example.test").await;
    let viewer_session = login(&app, "run-viewer@example.test").await;
    let tester_session = login(&app, "run-tester@example.test").await;
    let outsider_session = login(&app, "run-outsider@example.test").await;

    let (task_id, run_id, claimed) = setup_run(&app, project, "run-owner@example.test").await;
    let worker_id = claimed.command.worker_id.expect("worker id");
    let service = QueueService::new(app.pool.clone());
    let now = OffsetDateTime::now_utc();
    let starting = claimed.run.clone().expect("run");
    let running = service
        .transition_run(&RunTransitionInput {
            run_id,
            expected_status: Some(atrium_core::RunStatus::Starting),
            expected_revision: Some(starting.revision),
            to: atrium_core::RunStatus::Running,
            failure_reason: None,
            failure_feedback: None,
            failure_message: None,
            actor: QueueActor::Worker(worker_id),
            now,
        })
        .await
        .expect("transition run running");
    let updated = service
        .update_run(&UpdateRunInput {
            run_id,
            expected_revision: Some(running.revision),
            branch_name: Some(Some("atrium/task-run".to_owned())),
            base_branch: Some(Some("dev".to_owned())),
            base_commit: Some(Some("base123".to_owned())),
            head_commit: Some(Some("head456".to_owned())),
            merge_commit: None,
            verify_command: Some(Some("cargo test --locked".to_owned())),
            verify_exit_code: Some(Some(0)),
            verify_output: Some(Some("ok password=TEST_RunSecret".to_owned())),
            tokens_in: Some(1200),
            tokens_out: Some(300),
            cost_usd: Some(0.25),
            started_at: Some(now),
            finished_at: None,
            actor: QueueActor::Worker(worker_id),
            now,
        })
        .await
        .expect("update run evidence");
    assert_eq!(
        updated.verify_output.as_deref(),
        Some("ok password=[REDACTED]")
    );

    let _reviewer_decision = service
        .insert_review_decision(&InsertReviewDecisionInput {
            run_id,
            task_id,
            source: atrium_server::queue::ReviewDecisionSource::ReviewerAgent,
            actor_account_id: None,
            verdict: atrium_server::queue::ReviewDecisionVerdict::RequestChanges,
            feedback: Some("fix X password=TEST_ReviewSecret".to_owned()),
            feedback_signature: Some("sig123".to_owned()),
            findings: json!([{"file": "src/lib.rs", "line": 4, "severity": "major", "message": "fix X"}]),
            policy_snapshot: json!({"review_policy": "human_approval"}),
            actor: QueueActor::Agent(Uuid::now_v7()),
            now,
        })
        .await
        .expect("insert reviewer decision");
    let decisions_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE run_id = $1")
            .bind(run_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(decisions_before, 1);

    let ack = service
        .append_worker_events(&AppendWorkerEventsRequest {
            command_id: claimed.command.id,
            worker_id,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            events: vec![
                WorkerEventInput {
                    worker_seq: 1,
                    event_type: "run.log".to_owned(),
                    occurred_at: now,
                    payload: json!({"line": "hello", "password": "TEST_WorkerSecret"}),
                },
                WorkerEventInput {
                    worker_seq: 2,
                    event_type: "run.progress".to_owned(),
                    occurred_at: now,
                    payload: json!({"percent": 50}),
                },
            ],
            now,
        })
        .await
        .expect("append worker events");
    assert_eq!(ack.accepted_up_to, 2);

    // Run detail + evidence as member.
    let detail = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["run"]["id"], run_id.to_string());
    assert_eq!(detail.body["run"]["task_id"], task_id.to_string());
    assert_eq!(detail.body["run"]["project_id"], project.to_string());
    assert_eq!(detail.body["run"]["status"], "running");
    assert_eq!(detail.body["run"]["branch_name"], "atrium/task-run");
    assert_eq!(detail.body["run"]["verify_exit_code"], 0);
    assert_eq!(
        detail.body["run"]["verify_output"],
        "ok password=[REDACTED]"
    );
    assert_eq!(detail.body["run"]["usage"]["input_tokens"], 1200);
    assert_eq!(detail.body["run"]["usage"]["output_tokens"], 300);
    assert_eq!(detail.body["run"]["usage"]["cost_micros"], 250000);
    let evidence = &detail.body["evidence"];
    assert_eq!(evidence["run_id"], run_id.to_string());
    assert_eq!(evidence["task_id"], task_id.to_string());
    assert_eq!(evidence["project_id"], project.to_string());
    assert_eq!(evidence["base_commit"], "base123");
    assert_eq!(evidence["head_commit"], "head456");
    assert_eq!(evidence["verify"]["passed"], true);
    assert_eq!(evidence["verify"]["exit_code"], 0);
    assert_eq!(evidence["verify"]["command"], "cargo test --locked");
    assert_eq!(evidence["verify"]["output"], "ok password=[REDACTED]");
    assert_eq!(evidence["usage"]["cost_micros"], 250000);
    assert_eq!(evidence["review"]["awaiting_human"], false);
    assert_eq!(evidence["review"]["reviewer_verdict"], "reject");
    assert_eq!(
        evidence["review"]["latest_decision"]["verdict"],
        "request_changes"
    );
    assert_eq!(
        evidence["review"]["latest_decision"]["source"],
        "reviewer_agent"
    );
    assert_eq!(
        evidence["review"]["latest_decision"]["feedback"],
        "fix X password=[REDACTED]"
    );
    assert_eq!(evidence["review"]["feedback_signature"], "sig123");
    assert_eq!(
        evidence["review"]["reviewer_findings"][0]["file"],
        "src/lib.rs"
    );
    assert!(detail.body.get("failure").is_none());
    assert!(!detail.text.contains("TEST_RunSecret"));
    assert!(!detail.text.contains("TEST_ReviewSecret"));
    assert!(detail.header("etag").is_some());

    let evidence_only = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/evidence"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        evidence_only.status,
        StatusCode::OK,
        "{}",
        evidence_only.text
    );
    assert_eq!(evidence_only.body["run_id"], run_id.to_string());
    assert_eq!(evidence_only.body["verify"]["passed"], true);

    let task_runs = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_id}/runs"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_runs.status, StatusCode::OK, "{}", task_runs.text);
    assert_eq!(task_runs.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(task_runs.body["items"][0]["id"], run_id.to_string());
    assert_eq!(
        task_runs.body["items"][0]["project_id"],
        project.to_string()
    );

    let outsider = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Run event history paging/cursor and redaction.
    let events_page1 = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/events?limit=2"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(events_page1.status, StatusCode::OK, "{}", events_page1.text);
    assert_eq!(events_page1.body["items"].as_array().unwrap().len(), 2);
    assert_eq!(events_page1.body["has_more"], true);
    let cursor = events_page1.body["next_cursor"]
        .as_str()
        .unwrap()
        .to_owned();
    let events_page2 = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/events?limit=2&cursor={cursor}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(events_page2.status, StatusCode::OK, "{}", events_page2.text);
    let all_seq: Vec<u64> = events_page1.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .chain(events_page2.body["items"].as_array().unwrap())
        .map(|item| item["seq"].as_u64().unwrap())
        .collect();
    assert!(all_seq.windows(2).all(|pair| pair[0] < pair[1]));
    let events_all = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/events"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(events_all.status, StatusCode::OK, "{}", events_all.text);
    let items = events_all.body["items"].as_array().unwrap();
    assert!(items.iter().any(|item| item["type"] == "run.created"));
    assert!(
        items
            .iter()
            .any(|item| item["type"] == "run.log" && item["payload"]["password"] == "[REDACTED]")
    );
    assert!(!events_all.text.contains("TEST_WorkerSecret"));
    let earliest_seq = items[0]["seq"].as_u64().unwrap();
    let after = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/events?after_seq={earliest_seq}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(after.status, StatusCode::OK, "{}", after.text);
    assert!(
        after.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["seq"].as_u64().unwrap() > earliest_seq)
    );
    let bad_cursor = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/events?cursor=not-a-cursor"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    bad_cursor.assert_error(StatusCode::BAD_REQUEST, "invalid_cursor");
    let bad_query = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}/events?bogus=1"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    bad_query.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // PAT run:read scope enforcement on top-level run route.
    let pat_task_read = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read"],
        false,
        "run-task-read-only",
    )
    .await;
    let pat_run_denied = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}"),
        bearer_headers(&pat_task_read),
        None,
    )
    .await;
    pat_run_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Review endpoint enforces authz/validation first, then the P2-06 review service rejects
    // decisions when the run is not awaiting review.
    let review_url = format!("/api/v1/runs/{run_id}/review");
    let review_body = json!({"decision": "reject", "feedback": "please fix"});
    let viewer_review = send_json(
        &app,
        Method::POST,
        &review_url,
        viewer_session.mutation_headers(),
        Some(&review_body),
    )
    .await;
    viewer_review.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let tester_review = send_json(
        &app,
        Method::POST,
        &review_url,
        tester_session.mutation_headers(),
        Some(&review_body),
    )
    .await;
    tester_review.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let outsider_review = send_json(
        &app,
        Method::POST,
        &review_url,
        outsider_session.mutation_headers(),
        Some(&review_body),
    )
    .await;
    outsider_review.assert_error(StatusCode::NOT_FOUND, "not_found");
    let no_csrf_review = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.read_headers(),
        Some(&review_body),
    )
    .await;
    no_csrf_review.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let invalid_review = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.mutation_headers(),
        Some(&json!({"decision": "reject"})),
    )
    .await;
    invalid_review.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let not_awaiting = send_json(
        &app,
        Method::POST,
        &review_url,
        member_session.mutation_headers(),
        Some(&review_body),
    )
    .await;
    not_awaiting.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        not_awaiting.body["error"]["message"],
        "Run is not awaiting review."
    );
    let decisions_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM review_decisions WHERE run_id = $1")
            .bind(run_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        decisions_after, 1,
        "rejected review decision writes no decisions"
    );

    let pat_review_denied = send_json(
        &app,
        Method::POST,
        &review_url,
        bearer_headers(&pat_task_read),
        Some(&review_body),
    )
    .await;
    pat_review_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_review = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:review"],
        false,
        "review-pat",
    )
    .await;
    let pat_review_rejected = send_json(
        &app,
        Method::POST,
        &review_url,
        bearer_headers(&pat_review),
        Some(&review_body),
    )
    .await;
    pat_review_rejected.assert_error(StatusCode::CONFLICT, "conflict");
    let pat_review_ro = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:review"],
        true,
        "review-read-only-pat",
    )
    .await;
    let pat_review_ro_denied = send_json(
        &app,
        Method::POST,
        &review_url,
        bearer_headers(&pat_review_ro),
        Some(&review_body),
    )
    .await;
    pat_review_ro_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Run cancel authorization, idempotency and terminal conflict.
    let cancel_url = format!("/api/v1/runs/{run_id}/cancel");
    let viewer_cancel = send_json(
        &app,
        Method::POST,
        &cancel_url,
        viewer_session.mutation_headers(),
        Some(&json!({"reason": "no"})),
    )
    .await;
    viewer_cancel.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let no_csrf_cancel = send_json(
        &app,
        Method::POST,
        &cancel_url,
        member_session.read_headers(),
        Some(&json!({})),
    )
    .await;
    no_csrf_cancel.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let cancelled = send_json(
        &app,
        Method::POST,
        &cancel_url,
        member_session.mutation_headers(),
        Some(&json!({"reason": "cancel test"})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["run"]["status"], "cancelled");
    let stored_run: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(stored_run, "cancelled");
    let stored_cmd: String = sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
        .bind(claimed.command.id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(stored_cmd, "cancelled");
    let cancelled_again = send_json(
        &app,
        Method::POST,
        &cancel_url,
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        cancelled_again.status,
        StatusCode::OK,
        "{}",
        cancelled_again.text
    );
    assert_eq!(cancelled_again.body["run"]["status"], "cancelled");
    let pat_run_read = create_pat(
        &app.pool,
        member,
        &[project],
        &["run:read"],
        false,
        "run-read-pat",
    )
    .await;
    let pat_no_cancel_scope = send_json(
        &app,
        Method::POST,
        &cancel_url,
        bearer_headers(&pat_run_read),
        Some(&json!({})),
    )
    .await;
    pat_no_cancel_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let (task2, run2, _claimed2) = setup_run(&app, project, "run-owner@example.test").await;
    let runner2 = service
        .transition_run(&RunTransitionInput {
            run_id: run2,
            expected_status: Some(atrium_core::RunStatus::Starting),
            expected_revision: None,
            to: atrium_core::RunStatus::Running,
            failure_reason: None,
            failure_feedback: None,
            failure_message: None,
            actor: QueueActor::System,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("run2 running");
    service
        .transition_run(&RunTransitionInput {
            run_id: run2,
            expected_status: Some(atrium_core::RunStatus::Running),
            expected_revision: Some(runner2.revision),
            to: atrium_core::RunStatus::Succeeded,
            failure_reason: None,
            failure_feedback: None,
            failure_message: None,
            actor: QueueActor::System,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("run2 succeeded");
    let terminal_cancel = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{run2}/cancel"),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    terminal_cancel.assert_error(StatusCode::CONFLICT, "conflict");
    let _ = task2;

    let pat_cancel = create_pat(
        &app.pool,
        member,
        &[project],
        &["run:read", "run:cancel"],
        false,
        "run-cancel-pat",
    )
    .await;
    let (_task3, run3, _claimed3) = setup_run(&app, project, "run-owner@example.test").await;
    let pat_cancelled = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{run3}/cancel"),
        bearer_headers(&pat_cancel),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        pat_cancelled.status,
        StatusCode::OK,
        "{}",
        pat_cancelled.text
    );
    assert_eq!(pat_cancelled.body["run"]["status"], "cancelled");

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifacts_upload_download_safety_limits_and_audit() {
    let Some(db) =
        migrated_test_db_or_skip("artifacts_upload_download_safety_limits_and_audit").await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024);
    let owner = seed_account(&app.pool, "art-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "art-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "art-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "art-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "art-outsider@example.test", "member").await;
    let project = seed_project(&app.pool, "art-project", owner).await;
    let other_project = seed_project(&app.pool, "art-other", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let member_session = login(&app, "art-member@example.test").await;
    let viewer_session = login(&app, "art-viewer@example.test").await;
    let tester_session = login(&app, "art-tester@example.test").await;
    let outsider_session = login(&app, "art-outsider@example.test").await;

    let (_task_id, run_id, _claimed) = setup_run(&app, project, "art-owner@example.test").await;
    let run_id_string = run_id.to_string();
    let png = png_bytes();
    let expected_hash = {
        let digest = Sha256::digest(&png);
        let mut hex = String::with_capacity(64);
        for byte in digest {
            let _ = write!(&mut hex, "{byte:02x}");
        }
        hex
    };

    // Member uploads a sniffed PNG with a safe filename and kind.
    let uploaded = upload_artifact(
        &app,
        &run_id_string,
        &member_session.mutation_headers(),
        &[
            text_part("kind", "screenshot"),
            file_part("file", Some("screenshot.png"), Some("text/plain"), &png),
        ],
    )
    .await;
    assert_eq!(uploaded.status, StatusCode::OK, "{}", uploaded.text);
    let artifact_id = uploaded.body["id"]
        .as_str()
        .expect("artifact id")
        .to_owned();
    assert_eq!(uploaded.body["project_id"], project.to_string());
    assert_eq!(uploaded.body["run_id"], run_id_string);
    assert_eq!(uploaded.body["filename"], "screenshot.png");
    assert_eq!(
        uploaded.body["mime"], "image/png",
        "MIME sniffed, not client"
    );
    assert_eq!(uploaded.body["size_bytes"], png.len());
    assert_eq!(uploaded.body["sha256"], format!("sha256:{expected_hash}"));
    assert_eq!(uploaded.body["kind"], "screenshot");
    assert_eq!(uploaded.body["uploaded_by"], member.to_string());

    let row: (String, String, i64) =
        sqlx::query_as("SELECT storage_key, mime, size_bytes FROM artifacts WHERE id = $1")
            .bind(Uuid::parse_str(&artifact_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("artifact row");
    assert_eq!(
        row.0,
        format!(
            "sha256/{}/{}/{}",
            &expected_hash[0..2],
            &expected_hash[2..4],
            expected_hash
        )
    );
    assert_eq!(row.1, "image/png");
    assert_eq!(row.2, i64::try_from(png.len()).unwrap());
    let stored_path = app.artifact_root.join(&row.0);
    assert_eq!(std::fs::read(&stored_path).expect("blob stored"), png);
    assert!(!app.artifact_root.join("screenshot.png").exists());
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'artifact.created' AND payload->>'artifact_id' = $1",
    )
    .bind(&artifact_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(event_count, 1);
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'artifact.created' AND target_id = $1",
    )
    .bind(Uuid::parse_str(&artifact_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 1);

    // Download with headers and project isolation.
    let download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(download.status, StatusCode::OK, "{}", download.text);
    assert_eq!(download.bytes, png);
    assert_eq!(download.header("content-type"), Some("image/png"));
    let disposition = download.header("content-disposition").expect("disposition");
    assert!(disposition.starts_with("attachment;"));
    assert!(disposition.contains("filename=\"screenshot.png\""));
    assert!(disposition.contains("filename*=UTF-8''screenshot.png"));
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        download.header("cross-origin-resource-policy"),
        Some("same-origin")
    );
    let outsider_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_download.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Viewer/tester cannot upload; outsider 404; CSRF required.
    for session in [&viewer_session, &tester_session] {
        let denied = upload_artifact(
            &app,
            &run_id_string,
            &session.mutation_headers(),
            &[file_part("file", Some("x.txt"), None, b"hello")],
        )
        .await;
        denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let outsider_upload = upload_artifact(
        &app,
        &run_id_string,
        &outsider_session.mutation_headers(),
        &[file_part("file", Some("x.txt"), None, b"hello")],
    )
    .await;
    outsider_upload.assert_error(StatusCode::NOT_FOUND, "not_found");
    let no_csrf = upload_artifact(
        &app,
        &run_id_string,
        &member_session.read_headers(),
        &[file_part("file", Some("x.txt"), None, b"hello")],
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // PAT scopes/read-only/allowlist on artifact routes.
    let pat_read = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:read"],
        false,
        "artifact-read-pat",
    )
    .await;
    let pat_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        bearer_headers(&pat_read),
        None,
    )
    .await;
    assert_eq!(pat_download.status, StatusCode::OK);
    assert_eq!(pat_download.bytes, png);
    let pat_read_upload = send(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{run_id}/artifacts"),
        bearer_headers(&pat_read),
        Some(b"not multipart".to_vec()),
    )
    .await;
    pat_read_upload.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_other = create_pat(
        &app.pool,
        owner,
        &[other_project],
        &["artifact:read"],
        false,
        "artifact-other-pat",
    )
    .await;
    let pat_other_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        bearer_headers(&pat_other),
        None,
    )
    .await;
    pat_other_download.assert_error(StatusCode::NOT_FOUND, "not_found");
    let pat_rw = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:read", "artifact:write"],
        false,
        "artifact-rw-pat",
    )
    .await;
    let pat_json_upload = upload_artifact(
        &app,
        &run_id_string,
        &bearer_headers(&pat_rw),
        &[file_part("file", Some("data.json"), None, br#"{"a":1}"#)],
    )
    .await;
    assert_eq!(
        pat_json_upload.status,
        StatusCode::OK,
        "{}",
        pat_json_upload.text
    );
    assert_eq!(pat_json_upload.body["mime"], "application/json");
    let pat_ro = create_pat(
        &app.pool,
        member,
        &[project],
        &["artifact:write"],
        true,
        "artifact-ro-pat",
    )
    .await;
    let pat_ro_upload = upload_artifact(
        &app,
        &run_id_string,
        &bearer_headers(&pat_ro),
        &[file_part("file", Some("ro.txt"), None, b"ro")],
    )
    .await;
    pat_ro_upload.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Text/plain upload and safe filename validation rejections.
    let text_upload = upload_artifact(
        &app,
        &run_id_string,
        &member_session.mutation_headers(),
        &[file_part("file", Some("notes.txt"), None, b"hello world")],
    )
    .await;
    assert_eq!(text_upload.status, StatusCode::OK, "{}", text_upload.text);
    assert_eq!(text_upload.body["mime"], "text/plain");
    let count_before_invalid: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    for bad_name in [
        "../evil.png",
        "sub/evil.png",
        "CON.txt",
        ".env",
        "a:b.png",
        "bad\\name.png",
    ] {
        let rejected = upload_artifact(
            &app,
            &run_id_string,
            &member_session.mutation_headers(),
            &[file_part("file", Some(bad_name), None, &png)],
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(
            rejected.body["error"]["details"]["issues"][0]["path"],
            "/file"
        );
    }
    let count_after_invalid: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count_after_invalid, count_before_invalid);

    // Unsupported MIME is rejected with 415; dangerous bytes are not stored.
    let unsupported = upload_artifact(
        &app,
        &run_id_string,
        &member_session.mutation_headers(),
        &[file_part("file", Some("evil.bin"), None, &[0_u8, 1, 2, 3])],
    )
    .await;
    unsupported.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
    let wrong_ct = send(
        &app,
        Method::POST,
        &format!("/api/v1/runs/{run_id}/artifacts"),
        {
            let mut h = member_session.mutation_headers();
            h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
            h
        },
        Some(b"{}".to_vec()),
    )
    .await;
    wrong_ct.assert_error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    // Size cap 413 without metadata row.
    let small_app = TestApp::new(&db, 64);
    let small_session = login(&small_app, "art-member@example.test").await;
    let count_before_cap: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let too_big = upload_artifact(
        &small_app,
        &run_id_string,
        &small_session.mutation_headers(),
        &[file_part("file", Some("big.txt"), None, &[b'a'; 65])],
    )
    .await;
    too_big.assert_error(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert_eq!(too_big.body["error"]["details"]["max_bytes"], 64);
    let at_limit = upload_artifact(
        &small_app,
        &run_id_string,
        &small_session.mutation_headers(),
        &[file_part("file", Some("limit.txt"), None, &[b'a'; 64])],
    )
    .await;
    assert_eq!(at_limit.status, StatusCode::OK, "{}", at_limit.text);
    let count_after_cap: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(count_after_cap, count_before_cap + 1);

    // Archived project rejects uploads but allows download.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived_upload = upload_artifact(
        &app,
        &run_id_string,
        &member_session.mutation_headers(),
        &[file_part("file", Some("arch.txt"), None, b"archived")],
    )
    .await;
    archived_upload.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_download = send(
        &app,
        Method::GET,
        &format!("/api/v1/artifacts/{artifact_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived_download.status, StatusCode::OK);

    // Storage containment rejects invalid keys and traversal.
    let store = app.state.artifact_store();
    assert!(store.read_blob("sha256/../../outside").is_err());
    assert!(store.read_blob("sha256/zz/aa/").is_err());
    assert!(store.store_blob("../bad", b"x").is_err());
    assert!(store.store_blob(&"A".repeat(64), b"x").is_err());
    let key = store
        .store_blob(&"b".repeat(64), b"unit-payload")
        .expect("store valid blob");
    assert!(key.starts_with("sha256/bb/bb/"));
    assert_eq!(
        store.read_blob(&key).expect("read valid blob"),
        b"unit-payload"
    );

    drop(small_app);
    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn run_evidence_exposes_structured_provider_auth_diagnostics_only() {
    let Some(db) =
        migrated_test_db_or_skip("run_evidence_exposes_structured_provider_auth_diagnostics_only")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let owner = seed_account(&app.pool, "provider-auth-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "provider-auth-project", owner).await;
    let session = login(&app, "provider-auth-owner@example.test").await;
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, description, status, created_by) \
         VALUES ($1, $2, 'Provider auth evidence', '', 'blocked', $3)",
    )
    .bind(task_id)
    .bind(project)
    .bind(owner)
    .execute(&app.pool)
    .await
    .expect("insert task");

    let expired_text =
        "OpenCode agent failed: This ChatGPT sign-in has expired or was revoked. Connect again.";
    for (attempt, diagnostics, message, expected_auth) in [
        (
            1_i32,
            json!({"opencode_error_code": "provider.auth"}),
            "OpenCode agent failed: upstream request failed",
            true,
        ),
        (2_i32, json!({}), expired_text, false),
    ] {
        let run_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
             started_at, finished_at, created_at, updated_at) \
             VALUES ($1, $2, $3, 'failed', 'configuration', 'configuration_failed', now(), now(), now(), now())",
        )
        .bind(run_id)
        .bind(task_id)
        .bind(attempt)
        .execute(&app.pool)
        .await
        .expect("insert run");
        let result = json!({
            "status": "failed",
            "result": {
                "failure": {
                    "reason": "configuration_failed",
                    "message": message,
                    "diagnostics": diagnostics,
                }
            },
            "error": {
                "code": "opencode_config_invalid",
                "message": message,
                "details": diagnostics,
            }
        });
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, \
             idempotency_key, payload, result, priority, attempt, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'run_task', 'completed', $5, '{}'::jsonb, $6, 0, 1, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .bind(task_id)
        .bind(run_id)
        .bind(format!("provider-auth-result-{run_id}"))
        .bind(Json(result))
        .execute(&app.pool)
        .await
        .expect("insert worker result");
        let detail = send_json(
            &app,
            Method::GET,
            &format!("/api/v1/runs/{run_id}"),
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
        assert_eq!(
            detail.body["evidence"]["failure"]["provider_auth_required"],
            json!(expected_auth),
            "attempt {attempt}"
        );
        assert_eq!(
            detail.body["evidence"]["failure"]["message"],
            json!(message),
            "attempt {attempt}"
        );
    }

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn health_ready_checks_artifact_root_and_keeps_bodies_compatible() {
    let Some(db) =
        migrated_test_db_or_skip("health_ready_checks_artifact_root_and_keeps_bodies_compatible")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024);
    let live = send(
        &app,
        Method::GET,
        "/health/live",
        HeaderMap::default(),
        None,
    )
    .await;
    assert_eq!(live.status, StatusCode::OK);
    assert_eq!(live.body, json!({"status": "ok"}));
    let ready = send(
        &app,
        Method::GET,
        "/health/ready",
        HeaderMap::default(),
        None,
    )
    .await;
    assert_eq!(ready.status, StatusCode::OK);
    assert_eq!(ready.body, json!({"status": "ready"}));

    // Point the artifact root at an existing regular file so it cannot be created/written.
    let blocker = std::env::temp_dir().join(format!("atrium-p207-blocker-{}", Uuid::now_v7()));
    std::fs::write(&blocker, b"not a directory").expect("blocker file");
    let config =
        ServerConfig::from_lookup(|name| (name == DATABASE_URL_ENV).then(|| db.url().to_owned()))
            .expect("server config");
    let auth_config =
        AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
    let bad_state =
        AppState::with_auth(app.pool.clone(), config, auth_config, Arc::new(SystemClock))
            .with_artifact_store(ArtifactStore::new(ArtifactConfig::new(
                blocker.clone(),
                1024,
            )));
    let bad_router = build_router(bad_state);
    let request = Request::builder()
        .uri("/health/ready")
        .body(Body::empty())
        .unwrap();
    let response = bad_router.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "dependency_unavailable");
    assert_eq!(body["error"]["message"], "Service temporarily unavailable.");
    assert_eq!(body["error"]["details"]["retry_after_ms"], 1000);
    assert!(!text.contains("atrium-p207-blocker"));
    assert!(!text.contains(blocker.to_string_lossy().as_ref()));
    let live_request = Request::builder()
        .uri("/health/live")
        .body(Body::empty())
        .unwrap();
    let live_response = bad_router.oneshot(live_request).await.unwrap();
    assert_eq!(live_response.status(), StatusCode::OK);
    let bytes = to_bytes(live_response.into_body(), 1024).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"status": "ok"})
    );

    let _ = std::fs::remove_file(&blocker);
    drop(app);
    db.cleanup().await.expect("cleanup");
}
