//! P9-11 temporary externalist boost HTTP/DB/reaper tests (real Postgres + HTTP).

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_server::temporary_boosts::reap;
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, dt, login, seed_account, seed_project, send, send_json};
use support::db::migrated_test_db_or_skip;

async fn insert_task(
    app: &TestApp,
    project: Uuid,
    title: &str,
    status: &str,
    role_key: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, role_key, priority) \
         VALUES ($1, $2, $3, $4, $5, 5)",
    )
    .bind(id)
    .bind(project)
    .bind(title)
    .bind(status)
    .bind(role_key)
    .execute(&app.pool)
    .await
    .expect("task");
    id
}

async fn insert_agent(app: &TestApp, project: Uuid, name: &str) {
    sqlx::query(
        "INSERT INTO agent_instances (id, project_id, role_key, name, status) \
         VALUES ($1, $2, 'programmer', $3, 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(name)
    .execute(&app.pool)
    .await
    .expect("agent");
}

fn boost_uri(project: Uuid, suffix: &str) -> String {
    format!("/api/v1/projects/{project}/temporary-agent-boosts{suffix}")
}

#[tokio::test]
async fn temporary_boost_modes_caps_snapshots_reaper_and_stop_all_persist() {
    let Some(db) = migrated_test_db_or_skip("p911_temporary_boosts").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p911-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p911-boost", "P911 Boost", owner).await;
    let other_project = seed_project(&app.pool, "p911-other", "P911 Other", owner).await;
    let session = login(&app, "p911-owner@example.test").await;
    // Default roster triggers seed permanent agents; disable them so this test controls the
    // permanent-lane baseline deterministically.
    sqlx::query("UPDATE agent_instances SET status = 'disabled' WHERE project_id IN ($1, $2)")
        .bind(project)
        .bind(other_project)
        .execute(&app.pool)
        .await
        .expect("disable default roster");
    insert_agent(&app, project, "Permanent Programmer").await;
    insert_agent(&app, other_project, "Other Programmer").await;
    let _programmer_task =
        insert_task(&app, project, "Implement feature", "ready", "programmer").await;
    let _qa_task = insert_task(&app, project, "Verify feature", "ready", "qa").await;
    let other_ready = insert_task(&app, other_project, "Other ready", "ready", "programmer").await;

    // Preview: worker fallback 8 lanes - 1 reserved - 2 permanent = 5 available; fair share
    // beside the other ready project reduces the grant visibly.
    let preview = send_json(
        &app,
        Method::POST,
        &boost_uri(project, "/preview"),
        session.mutation_headers(),
        Some(&json!({
            "mode": "duration",
            "duration_minutes": 30,
            "roles": [
                { "role_key": "programmer", "agents": 1 },
                { "role_key": "qa", "agents": 2 }
            ]
        })),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(preview.body["mode"], "duration");
    assert_eq!(preview.body["worker_lane_capacity"], 8);
    assert_eq!(preview.body["reviewer_reserved_lanes"], 1);
    assert_eq!(preview.body["other_ready_projects"], 1);
    assert_eq!(preview.body["can_start"], true, "{}", preview.text);
    assert_eq!(preview.body["granted_agents"], 2, "{}", preview.text);
    assert_eq!(preview.body["role_mix"].as_array().unwrap().len(), 2);
    assert!(
        preview.body.get("task_ids").is_none()
            || preview.body["task_ids"].as_array().unwrap().is_empty()
    );

    // Start Duration creates active boost + temporary agent rows (permanent roster untouched).
    let started = send_json(
        &app,
        Method::POST,
        &boost_uri(project, ""),
        session.mutation_headers(),
        Some(&json!({
            "mode": "duration",
            "duration_minutes": 30,
            "roles": [
                { "role_key": "programmer", "agents": 1 },
                { "role_key": "qa", "agents": 2 }
            ]
        })),
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    let boost_id = started.body["boost"]["id"].as_str().expect("boost id");
    assert_eq!(started.body["boost"]["status"], "active");
    assert_eq!(started.body["boost"]["granted_agents"], 2);
    assert_eq!(started.body["boost"]["agents"].as_array().unwrap().len(), 2);
    assert!(started.body["boost"]["expires_at"].is_string());
    let agent_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM temporary_agent_boost_agents WHERE boost_id = $1")
            .bind(Uuid::parse_str(boost_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("agent count");
    assert_eq!(agent_count, 2);
    let active_permanent: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_instances WHERE status = 'active'")
            .fetch_one(&app.pool)
            .await
            .expect("permanent");
    assert_eq!(active_permanent, 2, "permanent roster unchanged");

    // Ops overview exposes the active temporary boost/agent indicator.
    let ops = send(
        &app,
        Method::GET,
        "/api/v1/ops/overview",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(ops.status, StatusCode::OK, "{}", ops.text);
    assert_eq!(ops.body["temporary_boosts"]["active_boosts"], 1);
    assert_eq!(ops.body["temporary_boosts"]["active_agents"], 2);

    // A second duration preview sees the active temporary agents and fair-share cap.
    let capped = send_json(
        &app,
        Method::POST,
        &boost_uri(project, "/preview"),
        session.mutation_headers(),
        Some(&json!({
            "mode": "duration",
            "duration_minutes": 30,
            "roles": [{ "role_key": "programmer", "agents": 8 }]
        })),
    )
    .await;
    assert_eq!(capped.status, StatusCode::OK, "{}", capped.text);
    assert_eq!(capped.body["active_temporary_agents_in_project"], 2);
    assert_eq!(capped.body["capped"], true);
    assert_eq!(capped.body["can_start"], false);
    assert!(
        capped.body["warning"]
            .as_str()
            .unwrap()
            .contains("Capped at")
    );

    // Remove the other ready project's demand so TaskSet/Auto have worker headroom.
    sqlx::query("UPDATE tasks SET status = 'done' WHERE id = $1")
        .bind(other_ready)
        .execute(&app.pool)
        .await
        .expect("complete other ready task");
    // TaskSet snapshots an immutable task id and completes when the task becomes terminal.
    let snapshot_task = insert_task(&app, project, "Snapshot task", "ready", "programmer").await;
    let taskset = send_json(
        &app,
        Method::POST,
        &boost_uri(project, ""),
        session.mutation_headers(),
        Some(&json!({
            "mode": "taskset",
            "task_ids": [snapshot_task.to_string()],
            "roles": [{ "role_key": "qa", "agents": 1 }]
        })),
    )
    .await;
    assert_eq!(taskset.status, StatusCode::OK, "{}", taskset.text);
    let taskset_id = taskset.body["boost"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        taskset.body["boost"]["task_ids"][0],
        snapshot_task.to_string()
    );
    assert!(taskset.body["boost"].get("expires_at").is_none());
    sqlx::query("UPDATE tasks SET status = 'done' WHERE id = $1")
        .bind(snapshot_task)
        .execute(&app.pool)
        .await
        .expect("complete snapshot task");
    let settled = reap(&app.pool, now + time::Duration::seconds(5))
        .await
        .expect("reap taskset");
    assert!(settled >= 1);
    let status: String =
        sqlx::query_scalar("SELECT status FROM temporary_agent_boosts WHERE id = $1")
            .bind(Uuid::parse_str(&taskset_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("taskset status");
    assert_eq!(status, "completed");

    // Auto mode distributes the ceiling over claimable demand and expires at its boundary.
    let auto_start = send_json(
        &app,
        Method::POST,
        &boost_uri(project, ""),
        session.mutation_headers(),
        Some(&json!({
            "mode": "auto",
            "duration_minutes": 15,
            "ceiling": 2
        })),
    )
    .await;
    assert_eq!(auto_start.status, StatusCode::OK, "{}", auto_start.text);
    assert_eq!(auto_start.body["boost"]["mode"], "auto");
    assert_eq!(auto_start.body["boost"]["ceiling"], 2);
    assert_eq!(auto_start.body["boost"]["granted_agents"], 2);
    let auto_id = auto_start.body["boost"]["id"].as_str().unwrap().to_owned();
    let roles: Value = auto_start.body["boost"]["roles"].clone();
    assert_eq!(
        roles
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["agents"].as_u64().unwrap())
            .sum::<u64>(),
        2
    );
    let expired = reap(&app.pool, now + time::Duration::minutes(16))
        .await
        .expect("reap expiry");
    assert!(expired >= 1);
    let auto_status: String =
        sqlx::query_scalar("SELECT status FROM temporary_agent_boosts WHERE id = $1")
            .bind(Uuid::parse_str(&auto_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("auto status");
    assert_eq!(auto_status, "expired");

    // Stop-all releases the remaining active duration boost agents.
    let stopped = send_json(
        &app,
        Method::POST,
        &boost_uri(project, "/stop-all"),
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
    assert!(stopped.body["released_agents"].as_u64().unwrap() >= 2);
    let active_boosts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM temporary_agent_boosts WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("active boosts");
    assert_eq!(active_boosts, 0);
    let active_agents: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM temporary_agent_boost_agents WHERE project_id = $1 AND status = 'active'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("active agents");
    assert_eq!(active_agents, 0);
    let ops_after = send(
        &app,
        Method::GET,
        "/api/v1/ops/overview",
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(ops_after.status, StatusCode::OK, "{}", ops_after.text);
    assert_eq!(ops_after.body["temporary_boosts"]["active_boosts"], 0);
    assert_eq!(ops_after.body["temporary_boosts"]["active_agents"], 0);

    // List shows persisted history and zero active agents.
    let list = send(
        &app,
        Method::GET,
        &boost_uri(project, ""),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.body["active_agents"], 0);
    assert!(list.body["boosts"].as_array().unwrap().len() >= 3);
    let row = sqlx::query(
        "SELECT mode, status, requested_agents, granted_agents FROM temporary_agent_boosts WHERE project_id = $1 ORDER BY created_at ASC LIMIT 1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("first boost");
    assert_eq!(row.get::<String, _>("mode"), "duration");
    assert_eq!(row.get::<String, _>("status"), "stopped");
    assert_eq!(row.get::<i32, _>("requested_agents"), 3);
    assert_eq!(row.get::<i32, _>("granted_agents"), 2);

    // Unauthenticated list is rejected.
    let unauth = send(
        &app,
        Method::GET,
        &boost_uri(project, ""),
        HeaderMap::default(),
        None,
    )
    .await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED, "{}", unauth.text);

    // Sanity: timestamp after reaper persisted evaluation.
    let evaluated: Option<OffsetDateTime> = sqlx::query_scalar(
        "SELECT max(last_evaluated_at) FROM temporary_agent_boosts WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("evaluated");
    assert!(evaluated.is_some());
}

#[tokio::test]
async fn auto_boost_periodic_reconcile_expands_only_to_demand_within_ceiling() {
    let Some(db) = migrated_test_db_or_skip("p911_auto_reconcile").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p911-auto-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p911-auto", "P911 Auto", owner).await;
    let session = login(&app, "p911-auto-owner@example.test").await;
    sqlx::query("UPDATE agent_instances SET status = 'disabled' WHERE project_id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("disable default roster");
    let _programmer = insert_task(&app, project, "Programmer work", "ready", "programmer").await;

    let started = send_json(
        &app,
        Method::POST,
        &boost_uri(project, ""),
        session.mutation_headers(),
        Some(&json!({
            "mode": "auto",
            "duration_minutes": 15,
            "ceiling": 3
        })),
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    let boost_id = started.body["boost"]["id"].as_str().unwrap().to_owned();
    assert_eq!(started.body["boost"]["ceiling"], 3);
    assert_eq!(started.body["boost"]["granted_agents"], 1);
    assert_eq!(started.body["boost"]["roles"][0]["role_key"], "programmer");
    assert_eq!(
        reap(&app.pool, now + time::Duration::seconds(1))
            .await
            .expect("idle reconcile"),
        0
    );

    // New QA demand is staffed on the next reaper pass, up to the ceiling.
    let _qa1 = insert_task(&app, project, "QA one", "ready", "qa").await;
    let _qa2 = insert_task(&app, project, "QA two", "ready", "qa").await;
    let _qa3 = insert_task(&app, project, "QA three", "ready", "qa").await;
    reap(&app.pool, now + time::Duration::seconds(2))
        .await
        .expect("expand auto boost");
    let row = sqlx::query(
        "SELECT granted_agents, roles::text AS roles FROM temporary_agent_boosts WHERE id = $1",
    )
    .bind(Uuid::parse_str(&boost_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("boost row");
    assert_eq!(row.get::<i32, _>("granted_agents"), 3);
    let roles: Vec<Value> =
        serde_json::from_str(&row.get::<String, _>("roles")).expect("roles json");
    let programmer = roles
        .iter()
        .find(|role| role["role_key"] == "programmer")
        .and_then(|role| role["agents"].as_u64())
        .unwrap_or(0);
    let qa = roles
        .iter()
        .find(|role| role["role_key"] == "qa")
        .and_then(|role| role["agents"].as_u64())
        .unwrap_or(0);
    assert_eq!((programmer, qa), (1, 2));
    let active_agents: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM temporary_agent_boost_agents WHERE boost_id = $1 AND status = 'active'",
    )
    .bind(Uuid::parse_str(&boost_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("active agents");
    assert_eq!(active_agents, 3);

    // Reaching the ceiling is idempotent even while more demand exists.
    reap(&app.pool, now + time::Duration::seconds(3))
        .await
        .expect("ceiling reconcile");
    let active_agents_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM temporary_agent_boost_agents WHERE boost_id = $1 AND status = 'active'",
    )
    .bind(Uuid::parse_str(&boost_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("active agents after");
    assert_eq!(active_agents_after, 3);
}
