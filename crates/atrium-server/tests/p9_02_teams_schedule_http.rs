//! P9 parity slice tests: teams/roles/agents/boosts, working-hours schedule + supervisor gating,
//! audit task creation, deploy-wide drain ops routes and admin update routes.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_server::supervisor::SupervisorService;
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

#[tokio::test]
async fn teams_roles_agents_and_boost_team_scope_persist_and_enforce_integrity() {
    let Some(db) = migrated_test_db_or_skip("teams_roles_agents_boost_scope").await else {
        return;
    };
    let now = dt("2026-07-15T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p902-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p902-teams", "Teams Project", owner).await;
    let manager = seed_account(&app.pool, "p902-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let manager_session = login(&app, "p902-manager@example.test").await;

    // Default team is seeded by trigger for every project.
    let teams = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/teams"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(teams.status, StatusCode::OK, "{}", teams.text);
    let items = teams.body["items"].as_array().expect("teams items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], "Development");
    assert_eq!(items[0]["slug"], "development");
    assert_eq!(items[0]["is_default"], true);
    assert_eq!(items[0]["preset"], "development");
    let default_team = items[0]["id"].as_str().unwrap().to_owned();

    // Team CRUD, duplicate validation, make-default, archive/restore and delete guards.
    let created = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Design Studio",
            "color": "#F472B6",
            "icon": "folders",
            "preset": "custom",
            "description": "Visual work"
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let design_team = created.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created.body["slug"], "design-studio");
    assert_eq!(created.body["color"], "#f472b6");
    assert_eq!(created.body["revision"], 1);

    let duplicate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "design studio"})),
    )
    .await;
    duplicate.assert_error(StatusCode::CONFLICT, "conflict");

    let invalid_icon = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "Bad", "icon": "rocket"})),
    )
    .await;
    invalid_icon.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let patched = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/teams/{design_team}"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "Design", "description": null, "expected_revision": 1})),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(patched.body["name"], "Design");
    assert_eq!(patched.body["revision"], 2);

    let stale = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/teams/{design_team}"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "Stale", "expected_revision": 1})),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");

    let made_default = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams/{design_team}/make-default"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(made_default.status, StatusCode::OK, "{}", made_default.text);
    assert_eq!(made_default.body["is_default"], true);

    let default_archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams/{design_team}/archive"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    default_archive.assert_error(StatusCode::CONFLICT, "conflict");

    // Create an unused team, archive/restore it, then delete it.
    let unused = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "Unused Team"})),
    )
    .await;
    assert_eq!(unused.status, StatusCode::OK, "{}", unused.text);
    let unused_id = unused.body["id"].as_str().unwrap().to_owned();
    let archived = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams/{unused_id}/archive"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    assert!(archived.body.get("archived_at").is_some());
    let restored = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams/{unused_id}/restore"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert!(restored.body.get("archived_at").is_none());
    let deleted = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/teams/{unused_id}"),
        manager_session.mutation_headers(),
        Some(&json!({"confirmation": "Unused Team"})),
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);

    // Role authoring fields, team filter, immutable scope and deterministic draft assistant.
    let role = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/roles"),
        manager_session.mutation_headers(),
        Some(&json!({
            "key": "design_lead",
            "name": "Design Lead",
            "team_id": design_team,
            "agent_name": "designer-agent",
            "model": "openai/gpt-5",
            "prompt": "Design polished interfaces.",
            "permissions": {"edit": "ask", "shell": "deny", "subagent": "deny"}
        })),
    )
    .await;
    assert_eq!(role.status, StatusCode::OK, "{}", role.text);
    let role_id = role.body["id"].as_str().unwrap().to_owned();
    assert_eq!(role.body["team_id"], design_team);
    assert_eq!(role.body["team_name"], "Design");
    assert_eq!(role.body["agent_name"], "designer-agent");
    assert_eq!(role.body["permissions"]["shell"], "deny");

    let updated_role = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/roles/{role_id}"),
        manager_session.mutation_headers(),
        Some(&json!({
            "model": null,
            "prompt": "Design polished accessible interfaces.",
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(updated_role.status, StatusCode::OK, "{}", updated_role.text);
    assert!(updated_role.body.get("model").is_none());
    assert_eq!(
        updated_role.body["prompt"],
        "Design polished accessible interfaces."
    );

    let scope_change = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/roles/{role_id}"),
        manager_session.mutation_headers(),
        Some(&json!({"team_id": Uuid::nil()})),
    )
    .await;
    scope_change.assert_error(StatusCode::CONFLICT, "conflict");

    let filtered_roles = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/roles?team_id={design_team}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        filtered_roles.status,
        StatusCode::OK,
        "{}",
        filtered_roles.text
    );
    let filtered = filtered_roles.body["items"].as_array().unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0]["key"], "design_lead");

    let draft_one = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/roles/draft-assistant"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "QA Engineer", "brief": "Test releases carefully", "team_id": design_team})),
    )
    .await;
    assert_eq!(draft_one.status, StatusCode::OK, "{}", draft_one.text);
    assert_eq!(draft_one.body["source"], "deterministic_template");
    assert_eq!(draft_one.body["key"], "qa_engineer");
    assert_eq!(draft_one.body["requires_human_confirmation"], true);
    let draft_two = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/roles/draft-assistant"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "QA Engineer", "brief": "Test releases carefully", "team_id": design_team})),
    )
    .await;
    assert_eq!(
        draft_one.body, draft_two.body,
        "draft must be deterministic"
    );

    // Agents: team/desk/model/avatar fields, desk uniqueness, team-role mismatch, delete.
    let agent = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/agents"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Iris",
            "role_key": "design_lead",
            "team_id": design_team,
            "desk_index": 10,
            "model": "openai/gpt-5-mini",
            "avatar": "iris"
        })),
    )
    .await;
    assert_eq!(agent.status, StatusCode::OK, "{}", agent.text);
    let agent_id = agent.body["id"].as_str().unwrap().to_owned();
    assert_eq!(agent.body["team_id"], design_team);
    assert_eq!(agent.body["desk_index"], 10);
    assert_eq!(agent.body["model"], "openai/gpt-5-mini");
    assert_eq!(agent.body["avatar"], "iris");

    let desk_conflict = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/agents"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Desk Clash",
            "role_key": "design_lead",
            "team_id": design_team,
            "desk_index": 10
        })),
    )
    .await;
    desk_conflict.assert_error(StatusCode::CONFLICT, "conflict");

    let mismatch = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/agents"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Wrong Team",
            "role_key": "design_lead",
            "team_id": default_team
        })),
    )
    .await;
    mismatch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        mismatch.body["error"]["details"]["issues"][0]["path"],
        "/team_id"
    );

    let agents = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/agents?team_id={design_team}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(agents.status, StatusCode::OK, "{}", agents.text);
    assert_eq!(agents.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(agents.body["items"][0]["team_name"], "Design");

    let team_counts = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/teams/{design_team}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(team_counts.body["counts"]["agents"], 1);
    assert_eq!(team_counts.body["counts"]["roles"], 1);

    let delete_in_use = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/teams/{design_team}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    delete_in_use.assert_error(StatusCode::CONFLICT, "conflict");

    let deleted_agent = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/agents/{agent_id}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        deleted_agent.status,
        StatusCode::NO_CONTENT,
        "{}",
        deleted_agent.text
    );
    let agents_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/agents?team_id={design_team}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(agents_after.body["items"].as_array().unwrap().len(), 0);

    // Boost accepts optional team_id and persists it.
    let boost = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/boosts"),
        manager_session.mutation_headers(),
        Some(&json!({
            "slots": 1,
            "starts_at": "2026-07-15T10:00:00.000Z",
            "expires_at": "2026-07-15T11:00:00.000Z",
            "reason": "Design crunch",
            "team_id": design_team
        })),
    )
    .await;
    assert_eq!(boost.status, StatusCode::OK, "{}", boost.text);
    assert_eq!(boost.body["team_id"], design_team);
    let boost_id = Uuid::parse_str(boost.body["id"].as_str().unwrap()).unwrap();
    let stored_team: Option<Uuid> =
        sqlx::query_scalar("SELECT team_id FROM temporary_boosts WHERE id = $1")
            .bind(boost_id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(stored_team, Some(Uuid::parse_str(&design_team).unwrap()));

    // Archived project guard for team writes.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let archived_create = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/teams"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "Blocked"})),
    )
    .await;
    archived_create.assert_error(StatusCode::CONFLICT, "conflict");
}

#[tokio::test]
async fn working_hours_schedule_validates_gates_supervisor_and_respects_human_pause() {
    let Some(db) = migrated_test_db_or_skip("working_hours_schedule").await else {
        return;
    };
    let now = dt("2026-07-15T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p902-sched-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p902-sched", "Schedule Project", owner).await;
    let manager = seed_account(&app.pool, "p902-sched-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let session = login(&app, "p902-sched-manager@example.test").await;

    let default_schedule = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/schedule"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        default_schedule.status,
        StatusCode::OK,
        "{}",
        default_schedule.text
    );
    assert_eq!(default_schedule.body["enabled"], false);
    assert_eq!(default_schedule.body["revision"], 0);

    let bad_tz = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": false,
            "timezone": "Mars/Olympus",
            "windows": [{"days": [1, 2, 3, 4, 5], "start": "09:00", "end": "17:00"}]
        })),
    )
    .await;
    bad_tz.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let bad_window = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": true,
            "timezone": "Europe/Prague",
            "windows": [{"days": [1], "start": "17:00", "end": "09:00"}]
        })),
    )
    .await;
    bad_window.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let hard_stop = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": true,
            "timezone": "Europe/Prague",
            "finish_in_progress": false,
            "windows": [{"days": [1, 2, 3, 4, 5], "start": "09:00", "end": "17:00"}]
        })),
    )
    .await;
    hard_stop.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let empty_enabled = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({"enabled": true, "timezone": "Europe/Prague", "windows": []})),
    )
    .await;
    empty_enabled.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Wednesday 12:00 Prague local -> inside; day_mask Monday-Friday = 31.
    let saved = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": true,
            "timezone": "Europe/Prague",
            "windows": [{"days": [1, 2, 3, 4, 5], "start": "09:00", "end": "17:00"}]
        })),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["revision"], 1);
    assert_eq!(saved.body["is_open_now"], true);
    assert_eq!(saved.body["windows"][0]["day_mask"], 31);

    let updated = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": true,
            "timezone": "Europe/Prague",
            "windows": [{"days_mask": 31, "start": "09:00", "end": "17:00"}],
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    assert_eq!(updated.body["revision"], 2);

    let supervisor = SupervisorService::new(app.pool.clone());
    // Wednesday 04:00 Prague local (02:00 UTC) -> outside; active loop pauses with schedule marker.
    let outside = dt("2026-07-15T02:00:00.000Z");
    supervisor.tick(outside).await.expect("tick outside");
    let (state, paused_by_schedule): (String, bool) =
        sqlx::query_as("SELECT state, paused_by_schedule FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(state, "paused");
    assert!(paused_by_schedule);

    // Wednesday 09:30 Prague local (07:30 UTC) -> inside; schedule-owned pause resumes.
    let inside = dt("2026-07-15T07:30:00.000Z");
    supervisor.tick(inside).await.expect("tick inside");
    let (state, paused_by_schedule): (String, bool) =
        sqlx::query_as("SELECT state, paused_by_schedule FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(state, "active");
    assert!(!paused_by_schedule);

    // DST: winter 08:30 Prague local (07:30 UTC) is outside; summer 09:30 (07:30 UTC) is inside.
    let windows: serde_json::Value =
        sqlx::query_scalar("SELECT windows FROM project_schedules WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let winter_open: bool =
        sqlx::query_scalar("SELECT atrium_schedule_open('Europe/Prague', $1, NULL, $2)")
            .bind(&windows)
            .bind(dt("2026-01-15T07:30:00.000Z"))
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(!winter_open, "winter 08:30 Prague is outside 09:00-17:00");
    let summer_open: bool =
        sqlx::query_scalar("SELECT atrium_schedule_open('Europe/Prague', $1, NULL, $2)")
            .bind(&windows)
            .bind(dt("2026-07-15T07:30:00.000Z"))
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(summer_open, "summer 09:30 Prague is inside 09:00-17:00");

    // Manual override keeps a schedule-paused loop open outside the window.
    supervisor.tick(outside).await.expect("pause again");
    let override_until = "2026-07-15T04:00:00.000Z";
    let override_saved = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": true,
            "timezone": "Europe/Prague",
            "windows": [{"days": [1, 2, 3, 4, 5], "start": "09:00", "end": "17:00"}],
            "manual_override_until": override_until
        })),
    )
    .await;
    assert_eq!(
        override_saved.status,
        StatusCode::OK,
        "{}",
        override_saved.text
    );
    supervisor
        .tick(dt("2026-07-15T03:00:00.000Z"))
        .await
        .expect("tick override");
    let (state, paused_by_schedule): (String, bool) =
        sqlx::query_as("SELECT state, paused_by_schedule FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(state, "active");
    assert!(!paused_by_schedule);

    // Human pause is never resumed by the schedule even inside the window.
    sqlx::query("UPDATE project_loops SET state = 'paused', paused_by_schedule = false WHERE project_id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let clear_override = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": true,
            "timezone": "Europe/Prague",
            "windows": [{"days": [1, 2, 3, 4, 5], "start": "09:00", "end": "17:00"}],
            "manual_override_until": null
        })),
    )
    .await;
    assert_eq!(
        clear_override.status,
        StatusCode::OK,
        "{}",
        clear_override.text
    );
    supervisor.tick(inside).await.expect("tick human pause");
    let (state, paused_by_schedule): (String, bool) =
        sqlx::query_as("SELECT state, paused_by_schedule FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(state, "paused");
    assert!(!paused_by_schedule);

    // Disabling releases only its own pause.
    let disabled = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/projects/{project}/schedule"),
        session.mutation_headers(),
        Some(&json!({
            "enabled": false,
            "timezone": "Europe/Prague",
            "windows": [{"days": [1, 2, 3, 4, 5], "start": "09:00", "end": "17:00"}]
        })),
    )
    .await;
    assert_eq!(disabled.status, StatusCode::OK, "{}", disabled.text);
}

#[tokio::test]
async fn audit_task_creation_deploy_drain_and_update_admin_routes_work() {
    let Some(db) = migrated_test_db_or_skip("audit_drain_updates_routes").await else {
        return;
    };
    let now = dt("2026-07-15T10:00:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p902-ops-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p902-ops", "Ops Project", owner).await;
    let manager = seed_account(&app.pool, "p902-ops-manager@example.test", "member").await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    let owner_session = login(&app, "p902-ops-owner@example.test").await;
    let manager_session = login(&app, "p902-ops-manager@example.test").await;

    // Audit tasks can be created and queued through the existing task endpoints.
    let audit_task = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        manager_session.mutation_headers(),
        Some(&json!({"title": "Audit the repository", "kind": "audit", "priority": 5})),
    )
    .await;
    assert_eq!(audit_task.status, StatusCode::OK, "{}", audit_task.text);
    assert_eq!(audit_task.body["kind"], "audit");
    assert_eq!(audit_task.body["status"], "backlog");
    let audit_task_id = audit_task.body["id"].as_str().unwrap().to_owned();
    let queued = send(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{audit_task_id}/queue"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    let kind: String = sqlx::query_scalar("SELECT kind FROM tasks WHERE id = $1")
        .bind(Uuid::parse_str(&audit_task_id).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(kind, "audit");

    // Deploy-wide drain: admin-only, idempotent, audited, wait/status/abort.
    let member_status = send(
        &app,
        Method::GET,
        "/api/v1/ops/drain",
        manager_session.read_headers(),
        None,
    )
    .await;
    member_status.assert_error(StatusCode::FORBIDDEN, "forbidden");

    let status = send(
        &app,
        Method::GET,
        "/api/v1/ops/drain",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(status.status, StatusCode::OK, "{}", status.text);
    assert_eq!(status.body["active"], false);

    let started = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/drain/start",
        owner_session.mutation_headers(),
        Some(&json!({"reason": "deploy", "timeout_ms": 30000})),
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    assert_eq!(started.body["active"], true);
    let started_again = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/drain/start",
        owner_session.mutation_headers(),
        Some(&json!({"reason": "deploy", "timeout_ms": 30000})),
    )
    .await;
    assert_eq!(
        started_again.status,
        StatusCode::OK,
        "{}",
        started_again.text
    );
    assert_eq!(started_again.body["active"], true);
    assert_eq!(started_again.body["revision"], started.body["revision"]);

    let waited = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/drain/wait",
        owner_session.mutation_headers(),
        Some(&json!({"timeout_ms": 1000})),
    )
    .await;
    assert_eq!(waited.status, StatusCode::OK, "{}", waited.text);
    assert_eq!(waited.body["active"], true);

    let aborted = send(
        &app,
        Method::POST,
        "/api/v1/ops/drain/abort",
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(aborted.status, StatusCode::OK, "{}", aborted.text);
    assert_eq!(aborted.body["active"], false);
    let resumed = send(
        &app,
        Method::POST,
        "/api/v1/ops/drain/resume",
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    assert_eq!(resumed.body["active"], false);

    let audit_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE action IN \
         ('supervisor.deploy_drain_started','supervisor.deploy_drain_resumed') ORDER BY seq",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert!(
        audit_actions
            .iter()
            .any(|a| a == "supervisor.deploy_drain_started")
    );
    assert!(
        audit_actions
            .iter()
            .any(|a| a == "supervisor.deploy_drain_resumed")
    );

    // Admin update routes exist and respond (GET list/stale builds; POST validates body).
    let updates = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(updates.status, StatusCode::OK, "{}", updates.text);
    let stale = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates/stale-builds",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(stale.status, StatusCode::OK, "{}", stale.text);
    let invalid_update = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert!(
        invalid_update.status == StatusCode::BAD_REQUEST
            || invalid_update.status == StatusCode::UNPROCESSABLE_ENTITY,
        "unexpected update POST status {}: {}",
        invalid_update.status,
        invalid_update.text
    );
    let member_updates = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates",
        manager_session.read_headers(),
        None,
    )
    .await;
    member_updates.assert_error(StatusCode::FORBIDDEN, "forbidden");
}
