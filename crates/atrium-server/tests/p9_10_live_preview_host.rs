//! P9-10 live-preview host contract lifecycle tests with a fake host (real PostgreSQL + service).

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use atrium_contracts::preview::LivePreviewSessionStatus;
use atrium_server::design::{
    LIVE_PREVIEW_DB_TEMPLATE_ENV, LIVE_PREVIEW_IMAGE_ENV, LivePreviewHost, LivePreviewHostResult,
    LivePreviewLaunchRequest, LivePreviewSettings, LivePreviewStopResult,
    reap_live_preview_sessions, start_live_preview_session, stop_live_preview_sessions,
};
use atrium_server::error::ErrorCode;
use atrium_server::preview::PreviewConfig;
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{TestApp, dt, seed_account, seed_project};
use support::db::migrated_test_db_or_skip;

struct FakeHost {
    available: bool,
    fail_start: AtomicBool,
    fail_stop: AtomicBool,
    starts: Mutex<Vec<LivePreviewLaunchRequest>>,
    stops: Mutex<Vec<Option<String>>>,
}

impl FakeHost {
    fn new() -> Self {
        Self {
            available: true,
            fail_start: AtomicBool::new(false),
            fail_stop: AtomicBool::new(false),
            starts: Mutex::new(Vec::new()),
            stops: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl LivePreviewHost for FakeHost {
    fn is_available(&self) -> bool {
        self.available
    }

    async fn start(&self, request: &LivePreviewLaunchRequest) -> LivePreviewHostResult {
        self.starts
            .lock()
            .expect("starts lock")
            .push(request.clone());
        if self.fail_start.load(Ordering::SeqCst) {
            return LivePreviewHostResult::failed("fake start failure");
        }
        LivePreviewHostResult::ok(
            request.container_name.clone(),
            "http://127.0.0.1:43123".to_owned(),
        )
    }

    async fn stop(&self, instance_id: Option<&str>) -> LivePreviewStopResult {
        self.stops
            .lock()
            .expect("stops lock")
            .push(instance_id.map(str::to_owned));
        if self.fail_stop.load(Ordering::SeqCst) {
            LivePreviewStopResult::failed("fake stop failure")
        } else {
            LivePreviewStopResult::ok()
        }
    }
}

fn enabled_settings(production_url: &str) -> LivePreviewSettings {
    let preview = PreviewConfig {
        preview_origin: Some("https://preview.example.test".to_owned()),
        live_preview_enabled: true,
    };
    LivePreviewSettings::from_lookup(&preview, production_url, |name| match name {
        LIVE_PREVIEW_IMAGE_ENV => Some("ghcr.io/example/atrium-preview:test".to_owned()),
        LIVE_PREVIEW_DB_TEMPLATE_ENV => {
            Some("postgres://preview:previewpass@db:5432/{database}".to_owned())
        }
        _ => None,
    })
}

async fn seed_variant(
    app: &TestApp,
    project: Uuid,
    owner: Uuid,
    label: &str,
    variant_status: &str,
) -> (Uuid, Uuid) {
    let task_id = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, $3)")
        .bind(task_id)
        .bind(project)
        .bind(format!("Live preview task {label}"))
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
    .bind(format!("Live preview study {label}"))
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
         VALUES ($1, $2, $3, 'v1', $4, '{\"width\":1280,\"height\":800}'::jsonb, $5, $5)",
    )
    .bind(variant_id)
    .bind(study_id)
    .bind(round_id)
    .bind(format!("Variant {label}"))
    .bind(variant_status)
    .execute(&app.pool)
    .await
    .expect("variant");
    (study_id, variant_id)
}

#[tokio::test]
async fn host_lifecycle_starts_joins_stops_fails_and_reaps_bounded_sessions() {
    let Some(db) = migrated_test_db_or_skip("p910_live_preview_host").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "p910-host-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p910-host", "P910 Host", owner).await;
    let (study_id, variant_id) = seed_variant(&app, project, owner, "ready", "ready").await;
    let settings = enabled_settings(app.state.config().database_url());
    assert!(settings.host_available());
    let host = FakeHost::new();

    // Start creates one bounded ready session and calls the host once.
    let started = start_live_preview_session(
        &app.pool, &host, &settings, project, study_id, variant_id, owner, now,
    )
    .await
    .expect("start live preview");
    assert!(started.enabled);
    let session = started.session.expect("session");
    assert_eq!(session.status, LivePreviewSessionStatus::Ready);
    assert_eq!(session.variant_id.as_uuid(), variant_id);
    assert_eq!(
        session.expires_at.unix_millis() - session.started_at.unix_millis(),
        60 * 60 * 1000
    );
    assert_eq!(host.starts.lock().unwrap().len(), 1);
    assert_eq!(
        host.starts.lock().unwrap()[0].session_id,
        session.id.as_uuid()
    );
    let row = sqlx::query(
        "SELECT status, container_id, instance_url, started_by, token_hash \
         FROM design_preview_sessions WHERE id = $1",
    )
    .bind(session.id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("session row");
    assert_eq!(row.get::<String, _>("status"), "ready");
    assert!(
        row.get::<String, _>("container_id")
            .starts_with("atrium-design-preview-")
    );
    assert_eq!(
        row.get::<Option<String>, _>("instance_url").as_deref(),
        Some("http://127.0.0.1:43123")
    );
    assert_eq!(row.get::<Option<Uuid>, _>("started_by"), Some(owner));
    assert!(row.get::<Option<String>, _>("token_hash").is_none());

    // A second start joins the active session instead of launching a second instance.
    let joined = start_live_preview_session(
        &app.pool,
        &host,
        &settings,
        project,
        study_id,
        variant_id,
        owner,
        now + time::Duration::seconds(10),
    )
    .await
    .expect("join live preview");
    assert_eq!(joined.session.expect("joined").id, session.id);
    assert_eq!(host.starts.lock().unwrap().len(), 1);

    // Human stop calls the host and records stopped history.
    stop_live_preview_sessions(&app.pool, &host, project, study_id, now)
        .await
        .expect("stop live preview");
    assert_eq!(
        host.stops.lock().unwrap().as_slice(),
        &[Some(
            "atrium-design-preview-".to_owned() + &session.id.as_uuid().simple().to_string()
        )]
    );
    let status: String =
        sqlx::query_scalar("SELECT status FROM design_preview_sessions WHERE id = $1")
            .bind(session.id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .expect("stopped status");
    assert_eq!(status, "stopped");

    // A new start after stop creates a fresh session; a failing host marks the row failed.
    host.fail_start.store(true, Ordering::SeqCst);
    let failed = start_live_preview_session(
        &app.pool,
        &host,
        &settings,
        project,
        study_id,
        variant_id,
        owner,
        now + time::Duration::minutes(1),
    )
    .await
    .expect_err("failing host start");
    assert_eq!(failed.code(), ErrorCode::DependencyUnavailable);
    let latest = sqlx::query(
        "SELECT status, last_error, stopped_at FROM design_preview_sessions \
         WHERE study_id = $1 ORDER BY started_at DESC LIMIT 1",
    )
    .bind(study_id)
    .fetch_one(&app.pool)
    .await
    .expect("failed row");
    assert_eq!(latest.get::<String, _>("status"), "failed");
    assert_eq!(
        latest.get::<Option<String>, _>("last_error").as_deref(),
        Some("fake start failure")
    );
    assert!(
        latest
            .get::<Option<OffsetDateTime>, _>("stopped_at")
            .is_some()
    );

    // Stop failure leaves stop_failed and the reaper retries the host stop.
    host.fail_start.store(false, Ordering::SeqCst);
    host.fail_stop.store(true, Ordering::SeqCst);
    let active = start_live_preview_session(
        &app.pool,
        &host,
        &settings,
        project,
        study_id,
        variant_id,
        owner,
        now + time::Duration::minutes(2),
    )
    .await
    .expect("restart before stop failure")
    .session
    .expect("active session");
    let stop_err = stop_live_preview_sessions(&app.pool, &host, project, study_id, now)
        .await
        .expect_err("stop failure");
    assert_eq!(stop_err.code(), ErrorCode::DependencyUnavailable);
    let row = sqlx::query("SELECT status, last_error FROM design_preview_sessions WHERE id = $1")
        .bind(active.id.as_uuid())
        .fetch_one(&app.pool)
        .await
        .expect("stop_failed row");
    assert_eq!(row.get::<String, _>("status"), "stop_failed");
    assert_eq!(
        row.get::<Option<String>, _>("last_error").as_deref(),
        Some("preview_stop_failed")
    );
    assert_eq!(
        reap_live_preview_sessions(&app.pool, &host, now)
            .await
            .expect("failed reap"),
        0
    );
    host.fail_stop.store(false, Ordering::SeqCst);
    assert_eq!(
        reap_live_preview_sessions(&app.pool, &host, now)
            .await
            .expect("successful reap"),
        1
    );
    let row = sqlx::query("SELECT status, stopped_at FROM design_preview_sessions WHERE id = $1")
        .bind(active.id.as_uuid())
        .fetch_one(&app.pool)
        .await
        .expect("reaped row");
    assert_eq!(row.get::<String, _>("status"), "stopped");
    assert!(row.get::<Option<OffsetDateTime>, _>("stopped_at").is_some());

    // A pending variant cannot start a preview.
    let (pending_study, pending_variant) =
        seed_variant(&app, project, owner, "pending", "pending").await;
    let err = start_live_preview_session(
        &app.pool,
        &host,
        &settings,
        project,
        pending_study,
        pending_variant,
        owner,
        now,
    )
    .await
    .expect_err("pending variant");
    assert_eq!(err.code(), ErrorCode::Conflict);
}
