//! P9-10 bounded live-preview session reaper tests on real PostgreSQL.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_server::design::expire_live_preview_sessions;
use axum::http::{HeaderMap, Method, StatusCode};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, dt, login, seed_account, seed_project, send, send_json};
use serde_json::json;
use support::db::migrated_test_db_or_skip;

struct Seed {
    study_id: Uuid,
    variant_id: Uuid,
}

async fn seed_variant(app: &TestApp, project: Uuid, owner: Uuid, label: &str) -> Seed {
    let task_id = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, $3)")
        .bind(task_id)
        .bind(project)
        .bind(format!("Design task {label}"))
        .execute(&app.pool)
        .await
        .expect("task");
    let study_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_studies (id, project_id, task_id, title, created_by) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(study_id)
    .bind(project)
    .bind(task_id)
    .bind(format!("Study {label}"))
    .bind(owner)
    .execute(&app.pool)
    .await
    .expect("study");
    let round_id = Uuid::now_v7();
    sqlx::query("INSERT INTO design_rounds (id, study_id, round_number) VALUES ($1, $2, 1)")
        .bind(round_id)
        .bind(study_id)
        .execute(&app.pool)
        .await
        .expect("round");
    let variant_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_variants \
         (id, study_id, round_id, variant_key, name, viewport, status, state) \
         VALUES ($1, $2, $3, 'v1', $4, '{\"width\":1280,\"height\":800}'::jsonb, 'ready', 'ready')",
    )
    .bind(variant_id)
    .bind(study_id)
    .bind(round_id)
    .bind(format!("Variant {label}"))
    .execute(&app.pool)
    .await
    .expect("variant");
    Seed {
        study_id,
        variant_id,
    }
}

#[allow(clippy::too_many_arguments)]
async fn insert_session(
    app: &TestApp,
    seed: &Seed,
    status: &str,
    started_at: OffsetDateTime,
    expires_at: OffsetDateTime,
    stopped_at: Option<OffsetDateTime>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO design_preview_sessions \
         (id, study_id, variant_id, status, container_id, instance_url, started_at, expires_at, \
          stopped_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'test-container', 'http://127.0.0.1:4173', $5, $6, $7, $5, $5)",
    )
    .bind(id)
    .bind(seed.study_id)
    .bind(seed.variant_id)
    .bind(status)
    .bind(started_at)
    .bind(expires_at)
    .bind(stopped_at)
    .execute(&app.pool)
    .await
    .expect("session");
    id
}

#[tokio::test]
async fn live_preview_status_endpoint_returns_bounded_session_metadata_and_auth_gates() {
    let Some(db) = migrated_test_db_or_skip("p910_live_preview_status").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p910-preview-status@example.test", "owner").await;
    let project = seed_project(
        &app.pool,
        "p910-preview-status",
        "P910 Preview Status",
        owner,
    )
    .await;
    let session = login(&app, "p910-preview-status@example.test").await;
    let seed = seed_variant(&app, project, owner, "status").await;
    let session_id = insert_session(
        &app,
        &seed,
        "ready",
        now - time::Duration::minutes(5),
        now + time::Duration::hours(1),
        None,
    )
    .await;

    let uri = format!(
        "/api/v1/projects/{project}/design/studies/{}/live-preview",
        seed.study_id
    );
    let response = send(&app, Method::GET, &uri, session.read_headers(), None).await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["enabled"], false, "disabled by default");
    assert_eq!(response.body["session"]["id"], session_id.to_string());
    assert_eq!(response.body["session"]["status"], "ready");
    assert_eq!(
        response.body["session"]["variant_id"],
        seed.variant_id.to_string()
    );
    assert!(response.body["session"].get("stopped_at").is_none());
    assert!(response.body["session"].get("token_hash").is_none());

    let unauth = send(&app, Method::GET, &uri, HeaderMap::default(), None).await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED, "{}", unauth.text);
    let wrong_project = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/design/studies/{}/live-preview",
            Uuid::now_v7(),
            seed.study_id
        ),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        wrong_project.status,
        StatusCode::NOT_FOUND,
        "{}",
        wrong_project.text
    );

    // Starting is explicitly gated off by default and records no session.
    let start = send_json(
        &app,
        Method::POST,
        &uri,
        session.mutation_headers(),
        Some(&json!({ "variant_id": seed.variant_id.to_string() })),
    )
    .await;
    assert_eq!(start.status, StatusCode::FORBIDDEN, "{}", start.text);
    assert_eq!(start.body["error"]["code"], "forbidden");
    assert_eq!(
        start.body["error"]["details"]["reason"],
        "live_preview_disabled"
    );
    assert_eq!(start.body["error"]["details"]["enabled"], false);
    let sessions_after_start: i64 =
        sqlx::query_scalar("SELECT count(*) FROM design_preview_sessions WHERE study_id = $1")
            .bind(seed.study_id)
            .fetch_one(&app.pool)
            .await
            .expect("session count");
    assert_eq!(sessions_after_start, 1);

    // A human with design:write stops the active bounded session; a repeat is idempotent.
    let stopped = send(&app, Method::DELETE, &uri, session.mutation_headers(), None).await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
    assert_eq!(stopped.body["session"]["status"], "stopped");
    assert!(stopped.body["session"].get("stopped_at").is_some());
    let stop_again = send(&app, Method::DELETE, &uri, session.mutation_headers(), None).await;
    assert_eq!(stop_again.status, StatusCode::OK, "{}", stop_again.text);
    assert_eq!(stop_again.body["session"]["status"], "stopped");
    let status_row: String =
        sqlx::query_scalar("SELECT status FROM design_preview_sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(&app.pool)
            .await
            .expect("session row");
    assert_eq!(status_row, "stopped");
}

#[tokio::test]
async fn reaper_expires_ttl_stale_start_and_stop_failed_without_touching_live_rows() {
    let Some(db) = migrated_test_db_or_skip("p910_live_preview_reaper").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p910-preview-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p910-preview", "P910 Preview", owner).await;

    // ready + never expired is left alone
    let live_seed = seed_variant(&app, project, owner, "live").await;
    let live = insert_session(
        &app,
        &live_seed,
        "ready",
        now - time::Duration::minutes(15),
        now + time::Duration::hours(1),
        None,
    )
    .await;
    // ready + TTL elapsed is reaped
    let expired_seed = seed_variant(&app, project, owner, "expired").await;
    let expired = insert_session(
        &app,
        &expired_seed,
        "ready",
        now - time::Duration::hours(2),
        now - time::Duration::minutes(1),
        None,
    )
    .await;
    // starting older than the 10-minute grace window is reaped even before TTL
    let stale_seed = seed_variant(&app, project, owner, "stale").await;
    let stale = insert_session(
        &app,
        &stale_seed,
        "starting",
        now - time::Duration::minutes(20),
        now + time::Duration::hours(1),
        None,
    )
    .await;
    // fresh starting row inside the grace window is left alone
    let fresh_seed = seed_variant(&app, project, owner, "fresh").await;
    let fresh = insert_session(
        &app,
        &fresh_seed,
        "starting",
        now - time::Duration::minutes(2),
        now + time::Duration::hours(1),
        None,
    )
    .await;
    // stop_failed is retried every pass regardless of TTL
    let stop_failed_seed = seed_variant(&app, project, owner, "stop-failed").await;
    let stop_failed = insert_session(
        &app,
        &stop_failed_seed,
        "stop_failed",
        now - time::Duration::minutes(20),
        now + time::Duration::hours(1),
        None,
    )
    .await;
    // stopped history is immutable audit history
    let history_seed = seed_variant(&app, project, owner, "history").await;
    let history_stopped_at = now - time::Duration::hours(3);
    let history = insert_session(
        &app,
        &history_seed,
        "stopped",
        now - time::Duration::hours(4),
        now - time::Duration::hours(3),
        Some(history_stopped_at),
    )
    .await;

    let affected = expire_live_preview_sessions(&app.pool, now)
        .await
        .expect("reaper sweep");
    assert_eq!(affected, 3, "expired + stale + stop_failed");
    assert_eq!(
        expire_live_preview_sessions(&app.pool, now)
            .await
            .expect("idempotent sweep"),
        0
    );

    let rows =
        sqlx::query("SELECT id, status, stopped_at, last_error FROM design_preview_sessions")
            .fetch_all(&app.pool)
            .await
            .expect("rows");
    let by_id = |id: Uuid| {
        let row = rows
            .iter()
            .find(|row| row.get::<Uuid, _>("id") == id)
            .expect("row");
        (
            row.get::<String, _>("status"),
            row.get::<Option<OffsetDateTime>, _>("stopped_at"),
            row.get::<Option<String>, _>("last_error"),
        )
    };

    let (status, stopped_at, error) = by_id(live);
    assert_eq!(status, "ready");
    assert!(stopped_at.is_none());
    assert!(error.is_none());

    let (status, stopped_at, _) = by_id(fresh);
    assert_eq!(status, "starting");
    assert!(stopped_at.is_none());

    for reaped in [expired, stale, stop_failed] {
        let (status, stopped_at, error) = by_id(reaped);
        assert_eq!(status, "stopped", "reaped session {reaped}");
        assert_eq!(stopped_at, Some(now));
        if reaped == stop_failed {
            assert_eq!(error.as_deref(), Some("preview_stop_failed"));
        }
    }

    let (status, stopped_at, _) = by_id(history);
    assert_eq!(status, "stopped");
    assert_eq!(stopped_at, Some(history_stopped_at));
}
