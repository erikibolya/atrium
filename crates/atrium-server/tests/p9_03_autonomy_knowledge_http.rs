//! P9 parity slice tests: scheduled autonomy lifecycle/DST/reports/proposals and extended
//! knowledge curation (edit/lifecycle/pin/supersede/compare/search/approval/isolation).

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_server::autonomy;
use axum::http::{Method, StatusCode};
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, add_membership, login, seed_account, seed_project, send, send_json};
use support::db::migrated_test_db_or_skip;

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

async fn insert_blocked_task(app: &TestApp, project: Uuid, title: &str, created: &str) {
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, description, kind, status, priority, \
         needs_attention_reason, created_at, updated_at) \
         VALUES ($1, $2, $3, 'blocked in autonomy window', 'implementation', 'blocked', 0, \
         'verification failed', $4::timestamptz, $4::timestamptz)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(title)
    .bind(created)
    .execute(&app.pool)
    .await
    .expect("insert blocked task");
}

#[tokio::test]
async fn autonomy_schedule_validation_actions_and_human_review_guard() {
    let Some(db) = migrated_test_db_or_skip("autonomy_schedule_validation").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let owner = seed_account(&app.pool, "p903-auto-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p903-auto", "Autonomy Project", owner).await;
    let manager = seed_account(&app.pool, "p903-auto-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let session = login(&app, "p903-auto-manager@example.test").await;

    let once_with_local = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Bad once",
            "cadence": "once",
            "timezone": "Europe/Prague",
            "starts_at": "2026-03-28T10:05:00.000Z",
            "local_time": "10:00",
            "duration_minutes": 30,
            "budget_cap_micros": 1000000
        })),
    )
    .await;
    once_with_local.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let interval_missing = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Bad interval",
            "cadence": "interval",
            "timezone": "Europe/Prague",
            "starts_at": "2026-03-28T10:05:00.000Z",
            "duration_minutes": 30,
            "budget_cap_micros": 1000000
        })),
    )
    .await;
    interval_missing.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let bad_tz = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Bad tz",
            "cadence": "once",
            "timezone": "Nowhere/Invalid",
            "starts_at": "2026-03-28T10:05:00.000Z",
            "duration_minutes": 30,
            "budget_cap_micros": 1000000
        })),
    )
    .await;
    bad_tz.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let bad_duration = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Too short",
            "cadence": "once",
            "timezone": "UTC",
            "starts_at": "2026-03-28T10:05:00.000Z",
            "duration_minutes": 1,
            "budget_cap_micros": 1000000
        })),
    )
    .await;
    bad_duration.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Morning review",
            "cadence": "once",
            "timezone": "Europe/Prague",
            "starts_at": "2026-03-28T10:05:00.000Z",
            "duration_minutes": 30,
            "budget_cap_micros": 1000000,
            "max_proposals": 2,
            "enabled": true
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["state"], "enabled");
    assert_eq!(
        created.body["next_occurrence_at"],
        "2026-03-28T10:05:00.000Z"
    );
    assert_eq!(created.body["revision"], 1);
    let schedule_id = created.body["id"].as_str().unwrap().to_owned();

    let patched = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/autonomy/schedules/{schedule_id}"),
        session.mutation_headers(),
        Some(&json!({"name": "Renamed review", "expected_revision": 1})),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(patched.body["name"], "Renamed review");
    assert_eq!(patched.body["revision"], 2);

    let stale = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/autonomy/schedules/{schedule_id}"),
        session.mutation_headers(),
        Some(&json!({"name": "Stale", "expected_revision": 1})),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");

    let paused = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules/{schedule_id}/pause"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(paused.status, StatusCode::OK, "{}", paused.text);
    assert_eq!(paused.body["state"], "paused");
    assert!(paused.body.get("next_occurrence_at").is_none());

    // Full autonomy mode refuses create/edit-enable/resume with the human-review requirement.
    sqlx::query("UPDATE projects SET review_policy = 'full_autonomy' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let resume_full_autonomy = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules/{schedule_id}/resume"),
        session.mutation_headers(),
        None,
    )
    .await;
    resume_full_autonomy.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        resume_full_autonomy.body["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("human_approval")
    );
    let create_full_autonomy = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Blocked by autonomy mode",
            "cadence": "once",
            "timezone": "UTC",
            "starts_at": "2026-03-28T11:00:00.000Z",
            "duration_minutes": 30,
            "budget_cap_micros": 1000,
            "enabled": true
        })),
    )
    .await;
    create_full_autonomy.assert_error(StatusCode::CONFLICT, "conflict");

    sqlx::query("UPDATE projects SET review_policy = 'human_approval' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let resumed = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules/{schedule_id}/resume"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    assert_eq!(resumed.body["state"], "enabled");

    let cancelled = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules/{schedule_id}/cancel"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["state"], "cancelled");
    let edit_cancelled = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/autonomy/schedules/{schedule_id}"),
        session.mutation_headers(),
        Some(&json!({"name": "No edit"})),
    )
    .await;
    edit_cancelled.assert_error(StatusCode::CONFLICT, "conflict");

    let listed = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    assert_eq!(listed.body["items"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn autonomy_session_lifecycle_dst_reports_proposals_and_review() {
    let Some(db) = migrated_test_db_or_skip("autonomy_session_lifecycle").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let owner = seed_account(&app.pool, "p903-life-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p903-life", "Lifecycle Project", owner).await;
    let manager = seed_account(&app.pool, "p903-life-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let session = login(&app, "p903-life-manager@example.test").await;

    insert_blocked_task(&app, project, "Blocked task A", "2026-03-28T10:06:00Z").await;
    insert_blocked_task(&app, project, "Blocked task B", "2026-03-28T10:07:00Z").await;

    // Human-paused loop: the due autonomy session starts it and records loop_started_by_session.
    sqlx::query(
        "UPDATE project_loops SET state = 'paused', paused_by_schedule = false, revision = revision + 1 \
         WHERE project_id = $1",
    )
    .bind(project)
    .execute(&app.pool)
    .await
    .unwrap();

    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Window 1",
            "cadence": "once",
            "timezone": "UTC",
            "starts_at": "2026-03-28T10:05:00.000Z",
            "duration_minutes": 30,
            "budget_cap_micros": 1000000,
            "max_proposals": 2,
            "enabled": true
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);

    let tick_start = dt("2026-03-28T10:05:00.000Z");
    autonomy::tick(&app.pool, tick_start)
        .await
        .expect("tick start");
    autonomy::tick(&app.pool, tick_start)
        .await
        .expect("tick idempotent");
    let sessions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(sessions.status, StatusCode::OK, "{}", sessions.text);
    let items = sessions.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "one session per occurrence");
    let session_id = items[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(items[0]["state"], "running");
    assert_eq!(items[0]["loop_started_by_session"], true);
    assert_eq!(items[0]["ends_at"], "2026-03-28T10:35:00.000Z");
    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(loop_state, "active", "autonomy session started the loop");

    // Window end finalizes the session, writes an immutable report, proposals and pauses the
    // session-started loop again.
    autonomy::tick(&app.pool, dt("2026-03-28T10:35:00.000Z"))
        .await
        .expect("tick end");
    let detail = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{session_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    assert_eq!(detail.body["state"], "completed");
    assert_eq!(detail.body["stop_reason"], "window_end");
    assert_eq!(detail.body["report_version"], 1);
    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(loop_state, "paused");

    let report = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{session_id}/report"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.text);
    assert_eq!(report.body["schema_version"], "autonomy-report/v1");
    assert_eq!(report.body["version"], 1);
    assert_eq!(report.body["trigger"], "window_end");
    assert_eq!(report.body["report"]["schema"], "autonomy-report/v1");
    assert_eq!(report.body["report"]["summary"]["tasks_in_window"], 2);
    assert_eq!(report.body["report"]["summary"]["proposals_count"], 2);
    assert!(
        report.body["content_hash"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );

    // Immutable report content cannot be mutated directly.
    let report_id = Uuid::parse_str(report.body["id"].as_str().unwrap()).unwrap();
    let tamper = sqlx::query("UPDATE autonomy_reports SET report = '{}'::jsonb WHERE id = $1")
        .bind(report_id)
        .execute(&app.pool)
        .await;
    assert!(tamper.is_err(), "report content must be immutable");

    let proposals = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/proposals?session_id={session_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(proposals.status, StatusCode::OK, "{}", proposals.text);
    let proposal_items = proposals.body["items"].as_array().unwrap();
    assert_eq!(proposal_items.len(), 2);
    let proposal_one = proposal_items[0]["id"].as_str().unwrap().to_owned();
    let proposal_two = proposal_items[1]["id"].as_str().unwrap().to_owned();
    assert_eq!(proposal_items[0]["state"], "proposed");

    // Approve creates a real Backlog task and is idempotent.
    let approved = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/proposals/{proposal_one}/approve"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["state"], "promoted");
    let task_id = approved.body["task_id"].as_str().unwrap().to_owned();
    let task_row: (String, String) =
        sqlx::query_as("SELECT status, title FROM tasks WHERE id = $1")
            .bind(Uuid::parse_str(&task_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(task_row.0, "backlog");
    let approved_again = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/proposals/{proposal_one}/approve"),
        session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        approved_again.status,
        StatusCode::OK,
        "{}",
        approved_again.text
    );
    assert_eq!(approved_again.body["task_id"], task_id);
    let task_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1 AND title = $2")
            .bind(project)
            .bind(&task_row.1)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(task_count, 1, "approval is idempotent");

    // Reject requires feedback and rejects only proposed proposals.
    let reject_blank = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/proposals/{proposal_two}/reject"),
        session.mutation_headers(),
        Some(&json!({"feedback": "   "})),
    )
    .await;
    reject_blank.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let rejected = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/proposals/{proposal_two}/reject"),
        session.mutation_headers(),
        Some(&json!({"feedback": "Duplicate of existing work"})),
    )
    .await;
    assert_eq!(rejected.status, StatusCode::OK, "{}", rejected.text);
    assert_eq!(rejected.body["state"], "rejected");
    assert_eq!(rejected.body["feedback"], "Duplicate of existing work");
    let reject_after_approve = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/proposals/{proposal_one}/reject"),
        session.mutation_headers(),
        Some(&json!({"feedback": "Too late"})),
    )
    .await;
    reject_after_approve.assert_error(StatusCode::CONFLICT, "conflict");

    // Mark report reviewed (idempotent) and inspect decisions.
    let reviewed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{session_id}/report/reviewed"),
        session.mutation_headers(),
        Some(&json!({"note": "Looks good"})),
    )
    .await;
    assert_eq!(reviewed.status, StatusCode::OK, "{}", reviewed.text);
    assert!(reviewed.body.get("reviewed_at").is_some());
    assert_eq!(reviewed.body["reviewed_by"], session.account_id.to_string());
    assert_eq!(reviewed.body["review_note"], "Looks good");
    let reviewed_again = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{session_id}/report/reviewed"),
        session.mutation_headers(),
        Some(&json!({"note": "Changed"})),
    )
    .await;
    assert_eq!(reviewed_again.body["review_note"], "Looks good");
    let decisions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/decisions"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(decisions.status, StatusCode::OK, "{}", decisions.text);
    let kinds: Vec<&str> = decisions.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["kind"].as_str())
        .collect();
    for expected in [
        "session.started",
        "session.reported",
        "proposal.approved",
        "proposal.rejected",
        "report.reviewed",
    ] {
        assert!(kinds.contains(&expected), "missing decision {expected}");
    }

    // Human stop of an active session finalizes a stopped report.
    let second = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Window 2",
            "cadence": "once",
            "timezone": "UTC",
            "starts_at": "2026-03-28T10:36:00.000Z",
            "duration_minutes": 20,
            "budget_cap_micros": 1000000,
            "max_proposals": 1,
            "enabled": true
        })),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    autonomy::tick(&app.pool, dt("2026-03-28T10:36:00.000Z"))
        .await
        .expect("tick second start");
    let sessions_two = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/autonomy/sessions?state=running"),
        session.read_headers(),
        None,
    )
    .await;
    let running_items = sessions_two.body["items"].as_array().unwrap();
    assert_eq!(running_items.len(), 1);
    let second_session = running_items[0]["id"].as_str().unwrap().to_owned();
    app.set_now(dt("2026-03-28T10:37:00.000Z"));
    let stopped = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/autonomy/sessions/{second_session}/stop"),
        session.mutation_headers(),
        Some(&json!({"detail": "operator stop"})),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
    assert_eq!(stopped.body["state"], "stopped");
    assert_eq!(stopped.body["stop_reason"], "human_stopped");
    assert_eq!(stopped.body["stop_detail"], "operator stop");
    assert_eq!(stopped.body["report_version"], 1);

    // DST: daily 02:30 Europe/Prague on 2026-03-29 (spring forward) resolves via gap shift.
    let dst_project = seed_project(&app.pool, "p903-dst", "DST Project", owner).await;
    add_membership(&app.pool, dst_project, manager, "manager", owner).await;
    let dst_schedule = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{dst_project}/autonomy/schedules"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Nightly 02:30",
            "cadence": "daily",
            "timezone": "Europe/Prague",
            "starts_at": "2026-03-28T12:00:00.000Z",
            "local_time": "02:30",
            "duration_minutes": 30,
            "budget_cap_micros": 1000000,
            "max_proposals": 0,
            "enabled": true
        })),
    )
    .await;
    assert_eq!(dst_schedule.status, StatusCode::OK, "{}", dst_schedule.text);
    assert_eq!(
        dst_schedule.body["next_occurrence_at"], "2026-03-29T01:30:00.000Z",
        "02:30 gap shifts forward to 03:30 CEST = 01:30Z"
    );
    let dst_occurrence = dt("2026-03-29T01:30:00.000Z");
    autonomy::tick(&app.pool, dst_occurrence)
        .await
        .expect("dst tick");
    let dst_sessions = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{dst_project}/autonomy/sessions"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(dst_sessions.status, StatusCode::OK, "{}", dst_sessions.text);
    let dst_item = &dst_sessions.body["items"][0];
    assert_eq!(dst_item["occurrence_at"], "2026-03-29T01:30:00.000Z");
    assert_eq!(dst_item["dst_adjustment"], "gap_shift_forward");
    assert_eq!(dst_item["occurrence_at_local"], "2026-03-29T03:30:00+02:00");
    assert_eq!(dst_item["state"], "running");
    autonomy::tick(&app.pool, dt("2026-03-29T02:00:00.000Z"))
        .await
        .expect("dst finalize");
    let dst_schedule_after: String = sqlx::query_scalar(
        "SELECT to_char(next_occurrence_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
         FROM autonomy_schedules WHERE project_id = $1",
    )
    .bind(dst_project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(dst_schedule_after, "2026-03-30T00:30:00Z");

    // Fall-back overlap chooses the earliest UTC instant and reports overlap_first.
    let overlap: (String, String) = sqlx::query_as(
        "SELECT to_char(utc_instant AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), adjustment \
         FROM atrium_resolve_local('Europe/Prague', '2026-10-25 02:30:00'::timestamp)",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(overlap.0, "2026-10-25T00:30:00Z");
    assert_eq!(overlap.1, "overlap_first");
}

#[tokio::test]
async fn knowledge_curation_edit_lifecycle_pin_supersede_compare_search_and_isolation() {
    let Some(db) = migrated_test_db_or_skip("knowledge_curation_extended").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-03-28T09:50:00.000Z"));
    let owner = seed_account(&app.pool, "p903-know-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p903-know", "Knowledge Project", owner).await;
    let manager = seed_account(&app.pool, "p903-know-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let manager_session = login(&app, "p903-know-manager@example.test").await;

    let other_project = seed_project(&app.pool, "p903-know-other", "Other Project", owner).await;
    let other_manager = seed_account(&app.pool, "p903-know-other@example.test", "member").await;
    add_membership(&app.pool, other_project, other_manager, "manager", owner).await;
    let other_session = login(&app, "p903-know-other@example.test").await;

    let proposed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge"),
        manager_session.mutation_headers(),
        Some(&json!({
            "title": "Code review checklist",
            "summary": "Initial summary",
            "body": "Original review body",
            "scope": "project",
            "stable_key": "code-review",
            "citations": []
        })),
    )
    .await;
    assert_eq!(proposed.status, StatusCode::OK, "{}", proposed.text);
    assert_eq!(proposed.body["status"], "proposed");
    assert_eq!(proposed.body["tags"], json!([]));
    assert_eq!(proposed.body["pinned"], false);
    let doc_id = proposed.body["id"].as_str().unwrap().to_owned();

    // Edit proposed: remains Proposed (never Active before approval).
    let edited = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}"),
        manager_session.mutation_headers(),
        Some(&json!({
            "title": "Code review checklist v1",
            "body": "Edited review body",
            "tags": ["Testing", "Review"],
            "review_after": "2026-04-01T00:00:00.000Z",
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(edited.body["status"], "proposed");
    assert_eq!(edited.body["revision"], 2);
    assert_eq!(edited.body["tags"], json!(["Testing", "Review"]));
    assert_eq!(edited.body["review_after"], "2026-04-01T00:00:00.000Z");
    let active_before_approve = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        active_before_approve.body["documents"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // Search/list filters: q, pinned, review_after, status, include_archived.
    let search = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/search?query=Edited&status=proposed"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(search.status, StatusCode::OK, "{}", search.text);
    assert_eq!(search.body["items"].as_array().unwrap().len(), 1);
    let pinned = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/pin"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(pinned.status, StatusCode::OK, "{}", pinned.text);
    assert_eq!(pinned.body["pinned"], true);
    let pinned_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?status=proposed&pinned=true"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(pinned_list.body["items"].as_array().unwrap().len(), 1);
    let review_due = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{project}/knowledge?status=proposed&review_after=2026-04-15T00:00:00.000Z"
        ),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(review_due.body["items"].as_array().unwrap().len(), 1);
    let review_future = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{project}/knowledge?status=proposed&review_after=2026-03-01T00:00:00.000Z"
        ),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(review_future.body["items"].as_array().unwrap().len(), 0);

    // Approve through existing human approval endpoint -> Active.
    let approved = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/approve"),
        manager_session.mutation_headers(),
        Some(&json!({"expected_revision": pinned.body["revision"]})),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["status"], "active");
    assert_eq!(approved.body["pinned"], true);

    // Edit active content (still Active) and verify active slice sees the updated body.
    let active_edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}"),
        manager_session.mutation_headers(),
        Some(&json!({
            "title": "Code review checklist active",
            "body": "Active edited body",
            "tags": ["Testing", "Active"],
            "expected_revision": approved.body["revision"]
        })),
    )
    .await;
    assert_eq!(active_edit.status, StatusCode::OK, "{}", active_edit.text);
    assert_eq!(active_edit.body["status"], "active");
    assert_eq!(active_edit.body["body"], "Active edited body");
    let active_slice = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(active_slice.body["documents"].as_array().unwrap().len(), 1);
    assert_eq!(
        active_slice.body["documents"][0]["body"],
        "Active edited body"
    );

    // Archive hides from active slice and default list; include_archived shows it; restore brings it back.
    let archived = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/archive"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    assert!(archived.body.get("archived_at").is_some());
    let active_hidden = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(active_hidden.body["documents"].as_array().unwrap().len(), 0);
    let default_hidden = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(default_hidden.body["items"].as_array().unwrap().len(), 0);
    let include_archived = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge?include_archived=true"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(include_archived.body["items"].as_array().unwrap().len(), 1);
    let restored = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/restore"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert!(restored.body.get("archived_at").is_none());

    // Disable hides; enable restores; unpin then pin round-trips.
    let disabled = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/disable"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(disabled.status, StatusCode::OK, "{}", disabled.text);
    assert!(disabled.body.get("disabled_at").is_some());
    let active_disabled = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        active_disabled.body["documents"].as_array().unwrap().len(),
        0
    );
    let enabled = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/enable"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.text);
    let unpinned = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/unpin"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(unpinned.body["pinned"], false);

    // Supersede creates a Proposed replacement; active stays old until human approval.
    let superseded = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{doc_id}/supersede"),
        manager_session.mutation_headers(),
        Some(&json!({
            "title": "Code review checklist v2",
            "body": "Version two body",
            "tags": ["V2"],
            "note": "Refresh checklist"
        })),
    )
    .await;
    assert_eq!(superseded.status, StatusCode::OK, "{}", superseded.text);
    assert_eq!(superseded.body["status"], "proposed");
    assert_eq!(superseded.body["stable_key"], "code-review");
    let new_doc_id = superseded.body["id"].as_str().unwrap().to_owned();
    let active_still_old = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        active_still_old.body["documents"][0]["body"],
        "Active edited body"
    );

    let compare_pending = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{project}/knowledge/{new_doc_id}/compare?from={doc_id}&to={new_doc_id}"
        ),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        compare_pending.status,
        StatusCode::OK,
        "{}",
        compare_pending.text
    );
    let changed_fields: Vec<&str> = compare_pending.body["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|change| change["field"].as_str())
        .collect();
    assert!(changed_fields.contains(&"title"));
    assert!(changed_fields.contains(&"body"));
    assert_eq!(compare_pending.body["identical"], false);

    let approve_v2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/knowledge/{new_doc_id}/approve"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(approve_v2.status, StatusCode::OK, "{}", approve_v2.text);
    assert_eq!(approve_v2.body["status"], "active");
    assert_eq!(approve_v2.body["version"], 2);
    let active_v2 = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/active"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(active_v2.body["documents"].as_array().unwrap().len(), 1);
    assert_eq!(active_v2.body["documents"][0]["body"], "Version two body");

    let history = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{new_doc_id}/history"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text);
    assert_eq!(history.body["versions"].as_array().unwrap().len(), 2);
    assert!(
        history.body["history"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["provenance"]["op"] == "edited"
                || entry["provenance"]["op"] == "supersede_requested")
    );
    let compare_history = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/knowledge/{new_doc_id}/compare"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        compare_history.status,
        StatusCode::OK,
        "{}",
        compare_history.text
    );
    assert_eq!(compare_history.body["from"]["id"], doc_id);
    assert_eq!(compare_history.body["to"]["id"], new_doc_id);
    assert_eq!(compare_history.body["identical"], false);

    // Project isolation: other project manager sees/edits nothing from this project.
    let other_get = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{other_project}/knowledge/{new_doc_id}"),
        other_session.read_headers(),
        None,
    )
    .await;
    other_get.assert_error(StatusCode::NOT_FOUND, "not_found");
    let other_edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{other_project}/knowledge/{new_doc_id}"),
        other_session.mutation_headers(),
        Some(&json!({"title": "Hijack"})),
    )
    .await;
    other_edit.assert_error(StatusCode::NOT_FOUND, "not_found");
    let other_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{other_project}/knowledge?include_archived=true&status=active"),
        other_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(other_list.body["items"].as_array().unwrap().len(), 0);
}
