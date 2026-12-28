//! P5-07 STOP semantics: typed reason, core/queue cancel transitions, active run/queued command
//! cancellation, idempotent replay, late worker result rejection, evidence preservation, audit/
//! event redaction, role/PAT/CSRF/agent/archived auth matrix.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p2_07_support/mod.rs"]
mod p2_07_support;
#[path = "p5_02_support/mod.rs"]
mod p5_support;
#[path = "support/mod.rs"]
mod support;

use atrium_server::queue::{QueueActor, QueueError, QueueService, TaskTransitionInput};
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::json;
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{
    add_membership, bearer_headers, create_pat, login, seed_account, seed_project, send_json,
};
use p5_support::*;
use support::db::migrated_test_db_or_skip;

async fn stop_request(
    app: &P5App,
    task_id: Uuid,
    headers: HeaderMap,
    body: &serde_json::Value,
) -> p2_07_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/stop"),
        headers,
        Some(body),
    )
    .await
}

#[tokio::test]
async fn stop_respects_both_revision_preconditions_even_on_replay() {
    let Some(db) = migrated_test_db_or_skip("stop_revision").await else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "stop-revision", owner).await;
    let session = login(&app, "owner@example.test").await;
    let task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Stop once",
    )
    .await;
    let revision = async || {
        sqlx::query_scalar::<_, i64>("SELECT revision FROM tasks WHERE id=$1")
            .bind(task)
            .fetch_one(&app.pool)
            .await
            .unwrap()
    };
    for replay in [false, true] {
        let current = revision().await;
        let mut stale = session.mutation_headers();
        stale.insert(
            "if-match",
            format!("W/\"{}\"", current + 1).parse().unwrap(),
        );
        let body = json!({"expected_revision":current,"reason":"Check the inputs"});
        let response = stop_request(&app, task, stale, &body).await;
        response.assert_error(StatusCode::CONFLICT, "revision_conflict");
        assert_eq!(revision().await, current);
        let response = stop_request(&app, task, session.mutation_headers(), &body).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(response.body["replayed"], replay);
        assert_eq!(response.body["task"]["status"], "cancelled");
    }
    assert_eq!(
        event_payloads(&app.pool, project, "task.stop_requested")
            .await
            .len(),
        1
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stop_cancels_active_run_via_core_and_is_idempotent() {
    let Some(db) =
        migrated_test_db_or_skip("stop_cancels_active_run_via_core_and_is_idempotent").await
    else {
        return;
    };
    let app = default_app(&db);
    let owner = seed_account(&app.pool, "stop-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p5-stop", owner).await;
    let manager = seed_account(&app.pool, "stop-manager@example.test", "member").await;
    let member = seed_account(&app.pool, "stop-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "stop-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "stop-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "stop-outsider@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let owner_session = login(&app, "stop-owner@example.test").await;
    let manager_session = login(&app, "stop-manager@example.test").await;
    let member_session = login(&app, "stop-member@example.test").await;
    let viewer_session = login(&app, "stop-viewer@example.test").await;
    let tester_session = login(&app, "stop-tester@example.test").await;
    let outsider_session = login(&app, "stop-outsider@example.test").await;
    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";

    let task_id = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Running task to stop",
    )
    .await;
    queue_task(&app.pool, task_id, owner).await;
    let worker = seed_worker(&app.pool, "stop-worker").await;
    let claimed = claim_task(&app.pool, project, worker).await;
    let run_id = claimed.run.as_ref().expect("run").id;

    // Attach evidence that STOP must preserve.
    let shot = png_bytes(320, 200, 0);
    let mut meta = screenshot_metadata(
        320,
        200,
        vec![annotation_rect(0.1, 0.1, 0.2, 0.2, Some("evidence note"))],
    );
    meta["task_id"] = json!(task_id.to_string());
    let capture = upload_capture(
        &app,
        project,
        &owner_session.mutation_headers(),
        &meta,
        Some(&shot),
        None,
        None,
        "stop-evidence.png",
        Some("image/png"),
    )
    .await;
    assert_eq!(capture.status, StatusCode::OK, "{}", capture.text);
    let capture_count_before = count_rows(&app.pool, "visual_captures").await;

    // Viewer/tester cannot STOP; outsider gets 404; missing/blank reason 422; missing CSRF 403.
    for session in [&viewer_session, &tester_session] {
        let response = stop_request(
            &app,
            task_id,
            session.mutation_headers(),
            &json!({"reason": "not allowed"}),
        )
        .await;
        response.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let response = stop_request(
        &app,
        task_id,
        outsider_session.mutation_headers(),
        &json!({"reason": "outsider"}),
    )
    .await;
    response.assert_error(StatusCode::NOT_FOUND, "not_found");
    let response = stop_request(&app, task_id, member_session.mutation_headers(), &json!({})).await;
    response.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let response = stop_request(
        &app,
        task_id,
        member_session.mutation_headers(),
        &json!({"reason": "   "}),
    )
    .await;
    response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let response = stop_request(
        &app,
        task_id,
        member_session.read_headers(),
        &json!({"reason": "missing csrf"}),
    )
    .await;
    response.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Member stops the active run with a redacted typed reason.
    let reason = format!("Human stop requested token={secret}");
    let response = stop_request(
        &app,
        task_id,
        member_session.mutation_headers(),
        &json!({"reason": reason}),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["task"]["status"], "cancelled");
    assert_eq!(response.body["cancelled_command_count"], 1);
    assert_eq!(response.body["cancelled_run_count"], 1);
    assert_eq!(response.body["replayed"], false);
    let task_row = sqlx::query("SELECT status, needs_attention_reason FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        task_row.try_get::<String, _>("status").unwrap(),
        "cancelled"
    );
    let command_row =
        sqlx::query("SELECT status, lease_token_hash FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(
        command_row.try_get::<String, _>("status").unwrap(),
        "cancelled"
    );
    // STOP revokes execution. Only the original lease can settle late usage.
    let retained = command_row
        .try_get::<String, _>("lease_token_hash")
        .unwrap();
    assert!(atrium_server::auth::verify_hashed_secret(
        &claimed.lease_token,
        &retained
    ));
    let run_row = sqlx::query("SELECT status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(run_row.try_get::<String, _>("status").unwrap(), "cancelled");

    // Evidence preserved; no deletion of captures/annotations/artifacts.
    assert_eq!(
        count_rows(&app.pool, "visual_captures").await,
        capture_count_before
    );
    assert_eq!(count_rows(&app.pool, "visual_annotations").await, 1);
    assert!(count_rows(&app.pool, "artifacts").await >= 1);

    // Events/audit emitted by core cancel + stop reason, redacted.
    let status_events = event_payloads(&app.pool, project, "task.status_changed").await;
    assert!(
        status_events
            .iter()
            .any(|payload| payload["to_status"] == "cancelled")
    );
    let stop_events = event_payloads(&app.pool, project, "task.stop_requested").await;
    assert_eq!(stop_events.len(), 1);
    assert_eq!(stop_events[0]["task_id"], task_id.to_string());
    assert_eq!(stop_events[0]["cancelled_command_count"], 1);
    let event_texts = event_texts_for_project(&app.pool, project).await;
    assert_no_secret_in_texts(&event_texts, secret);
    let audit_texts = audit_metadata_texts(&app.pool, project).await;
    assert_no_secret_in_texts(&audit_texts, secret);
    let actions = audit_actions(&app.pool, project).await;
    assert!(actions.iter().any(|action| action == "task.cancelled"));
    assert!(actions.iter().any(|action| action == "task.stop_requested"));
    let stop_audit = sqlx::query_scalar::<_, String>(
        "SELECT metadata::text FROM audit_events WHERE project_id = $1 AND action = 'task.stop_requested' LIMIT 1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(stop_audit.contains("[REDACTED]"));
    assert!(!stop_audit.contains(secret));

    // Late worker result is rejected by lease rules; no state mutation.
    let late = complete_cancelled_attempt(&app.pool, &claimed).await;
    assert!(matches!(late, Err(QueueError::LeaseLost)), "{late:?}");
    let task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(task_status, "cancelled");

    // Idempotent replay: no duplicate events/audit or state changes.
    let replay = stop_request(
        &app,
        task_id,
        member_session.mutation_headers(),
        &json!({"reason": "second stop"}),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.body["task"]["status"], "cancelled");
    assert_eq!(replay.body["cancelled_command_count"], 0);
    assert_eq!(
        event_payloads(&app.pool, project, "task.stop_requested")
            .await
            .len(),
        1
    );
    let stop_audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'task.stop_requested'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(stop_audit_count, 1);

    // STOP from Backlog with no active run still uses core Backlog -> Cancelled transition.
    let backlog_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Backlog stop task",
    )
    .await;
    let backlog_stop = stop_request(
        &app,
        backlog_task,
        manager_session.mutation_headers(),
        &json!({"reason": "Cancel before queueing"}),
    )
    .await;
    assert_eq!(backlog_stop.status, StatusCode::OK, "{}", backlog_stop.text);
    assert_eq!(backlog_stop.body["task"]["status"], "cancelled");
    assert_eq!(backlog_stop.body["cancelled_command_count"], 0);
    assert_eq!(backlog_stop.body["cancelled_run_count"], 0);

    // Done task cannot be stopped -> 409 conflict.
    let done_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Done task",
    )
    .await;
    let service = QueueService::new(app.pool.clone());
    for to in [
        atrium_core::TaskStatus::Ready,
        atrium_core::TaskStatus::Running,
        atrium_core::TaskStatus::Review,
        atrium_core::TaskStatus::Done,
    ] {
        service
            .transition_task(&TaskTransitionInput {
                task_id: done_task,
                expected_status: None,
                expected_revision: None,
                to,
                reason: None,
                attempt_budget: None,
                actor: QueueActor::User(owner),
                now: OffsetDateTime::now_utc(),
            })
            .await
            .unwrap();
    }
    let done_stop = stop_request(
        &app,
        done_task,
        manager_session.mutation_headers(),
        &json!({"reason": "Too late"}),
    )
    .await;
    done_stop.assert_error(StatusCode::CONFLICT, "conflict");

    // PAT scopes/read-only/allowlist and agent-token denial.
    let stop_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read", "task:write"],
        false,
        "stop PAT",
    )
    .await;
    let pat_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "PAT stop task",
    )
    .await;
    let pat_stop = stop_request(
        &app,
        pat_task,
        bearer_headers(&stop_pat),
        &json!({"reason": "PAT stop"}),
    )
    .await;
    assert_eq!(pat_stop.status, StatusCode::OK, "{}", pat_stop.text);
    assert_eq!(pat_stop.body["task"]["status"], "cancelled");
    let readonly_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["task:read", "task:write"],
        true,
        "stop read-only PAT",
    )
    .await;
    let ro_task = create_task(
        &app.pool,
        project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "RO stop task",
    )
    .await;
    let ro_stop = stop_request(
        &app,
        ro_task,
        bearer_headers(&readonly_pat),
        &json!({"reason": "RO stop"}),
    )
    .await;
    ro_stop.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let wrong_scope_pat = create_pat(
        &app.pool,
        member,
        &[project],
        &["capture:read"],
        false,
        "stop wrong scope PAT",
    )
    .await;
    let ws_stop = stop_request(
        &app,
        ro_task,
        bearer_headers(&wrong_scope_pat),
        &json!({"reason": "Wrong scope stop"}),
    )
    .await;
    ws_stop.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let other_project = seed_project(&app.pool, "p5-stop-other", owner).await;
    let other_pat = create_pat(
        &app.pool,
        member,
        &[other_project],
        &["task:write"],
        false,
        "stop other project PAT",
    )
    .await;
    let other_stop = stop_request(
        &app,
        ro_task,
        bearer_headers(&other_pat),
        &json!({"reason": "Other project stop"}),
    )
    .await;
    other_stop.assert_error(StatusCode::NOT_FOUND, "not_found");
    let worker_token = create_agent_token(&app.pool, owner, &[project]).await;
    let agent_stop = stop_request(
        &app,
        ro_task,
        bearer_headers(&worker_token),
        &json!({"reason": "Agent stop"}),
    )
    .await;
    agent_stop.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Archived project STOP -> 409 conflict.
    let archived_project = seed_project(&app.pool, "p5-stop-archived", owner).await;
    add_membership(&app.pool, archived_project, member, "member", owner).await;
    let archived_task = create_task(
        &app.pool,
        archived_project,
        owner,
        atrium_core::TaskKind::VisualTask,
        "Archived stop task",
    )
    .await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived_project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived_stop = stop_request(
        &app,
        archived_task,
        member_session.mutation_headers(),
        &json!({"reason": "Archived stop"}),
    )
    .await;
    archived_stop.assert_error(StatusCode::CONFLICT, "conflict");
    db.cleanup().await.expect("cleanup");
}
