//! Lose a committed abandon response in Chromium, then reconcile through Ops.
mod p3_09_support;
mod support;

use std::{path::Path, sync::Arc, time::Duration};

use atrium_server::{auth::SystemClock, config::OPS_UI_DIR_ENV};
use axum::http::{Method, StatusCode};
use p3_09_support::{
    EXPECTED_COMMIT, PASSWORD, TARGET_VERSION, TestApp, bearer_headers, create_worker_agent_token,
    fixture_schedule_body, login, seed_account, seed_project, seed_worker, send_json,
};
use serde_json::{Value, json};
use support::db::TestDatabase;
use tokio::{net::TcpListener, process::Command, time::timeout};
use uuid::Uuid;

const EMAIL: &str = "operator@example.test";

async fn interrupted_install(app: &TestApp, owner: Uuid, worker: Uuid) -> Uuid {
    let project = seed_project(&app.pool, "updates", owner, None, "dev").await;
    let agent = create_worker_agent_token(
        &app.pool,
        worker,
        owner,
        &[project],
        &["worker:register", "worker:update"],
    )
    .await;
    let session = login(app, EMAIL).await;
    let scheduled = send_json(
        app,
        Method::POST,
        "/api/v1/ops/updates",
        session.mutation_headers(),
        Some(&fixture_schedule_body(&[worker], "interrupted")),
    )
    .await;
    assert_eq!(scheduled.status, StatusCode::OK);
    let id = Uuid::parse_str(scheduled.body["jobs"][0]["job_id"].as_str().unwrap()).unwrap();
    let claim = send_json(
        app,
        Method::POST,
        "/api/v1/worker/update-jobs/claim",
        bearer_headers(&agent),
        Some(&json!({"worker_id": worker})),
    )
    .await;
    assert_eq!(claim.body["job"]["attempt"], 1);
    for status in ["verified", "draining", "installed"] {
        let mut body = json!({"worker_id": worker, "status": status});
        if status == "installed" {
            body["installed_version"] = json!(TARGET_VERSION);
            body["drained"] = json!(true);
            body["restart_scheduled"] = json!(false);
        }
        let response = send_json(
            app,
            Method::POST,
            &format!("/api/v1/worker/update-jobs/{id}/state"),
            bearer_headers(&agent),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK);
    }
    sqlx::query(
        "UPDATE workers SET status='offline', registered_at=now()-interval '2 days',
         last_heartbeat_at=now()-interval '1 day' WHERE id=$1 RETURNING id",
    )
    .bind(worker)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    id
}

async fn fill_history(app: &TestApp, job: Uuid) {
    let other = seed_worker(&app.pool, "history-worker").await;
    sqlx::query("UPDATE workers SET name='History worker' WHERE id=$1")
        .bind(other)
        .execute(&app.pool)
        .await
        .unwrap();
    // Keep the signed manifest and put 50 completed installs strictly after the
    // interrupted one, independent of clock resolution and UUID ordering.
    let inserted = sqlx::query(
        "WITH older AS (
            UPDATE worker_update_jobs SET
                created_at=created_at-interval '55 seconds', updated_at=updated_at-interval '55 seconds',
                claimed_at=claimed_at-interval '55 seconds', installed_at=installed_at-interval '55 seconds',
                draining_started_at=draining_started_at-interval '55 seconds',
                drain_deadline_at=drain_deadline_at-interval '55 seconds'
            WHERE id=$1 RETURNING *
         ), history AS (
            SELECT older.*, installed_at + n * interval '1 second' AS started
            FROM older CROSS JOIN generate_series(1,50) AS n
         )
         INSERT INTO worker_update_jobs (
            id, worker_id, status, target_version, expected_commit, artifact_url, sha256,
            signature, signing_key_id, manifest, manifest_hash, restart_policy, drain_timeout_ms,
            attempt, idempotency_key, requested_by, installed_version, drained, restart_scheduled,
            created_at, claimed_at, draining_started_at, drain_deadline_at, installed_at,
            restarted_at, finished_at, updated_at)
         SELECT gen_random_uuid(), $2, 'restarted', target_version, expected_commit, artifact_url,
            sha256, signature, signing_key_id, manifest, manifest_hash, restart_policy,
            drain_timeout_ms, attempt, gen_random_uuid()::text, requested_by, installed_version,
            true, true, started, started, started, started + drain_timeout_ms * interval '1 ms',
            started, started, started, started FROM history",
    )
    .bind(job)
    .bind(other)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(inserted.rows_affected(), 50);
}

async fn browser(ops: &Path, app: &TestApp, worker: Uuid, job: Uuid, entry: &str) -> bool {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = app.router.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let result = timeout(
        Duration::from_secs(120),
        Command::new("node")
            .current_dir(ops)
            .arg("tests/updates-live/abandon.mjs")
            .arg(port.to_string())
            .arg(worker.to_string())
            .arg(job.to_string())
            .arg(entry)
            .env_remove("DATABASE_URL")
            .env_remove("TEST_DATABASE_URL")
            .env("OPS_FIXTURE_EMAIL", EMAIL)
            .env("OPS_FIXTURE_PASSWORD", PASSWORD)
            .kill_on_drop(true)
            .status(),
    )
    .await;
    server.abort();
    let _ = server.await;
    result.expect("Ops browser timeout").unwrap().success()
}

async fn stored(app: &TestApp, job: Uuid) -> Value {
    sqlx::query_scalar("SELECT to_jsonb(j) FROM worker_update_jobs j WHERE id=$1")
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires PostgreSQL 17, Ops build dependencies and desktop Playwright Chromium"]
async fn ops_reloads_interrupted_install_after_losing_abandon_response() {
    assert!(std::env::var("TEST_DATABASE_URL").is_ok_and(|url| !url.trim().is_empty()));
    let ops = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/ops");
    let ui = std::env::temp_dir().join(format!("ops-browser-{}", Uuid::now_v7()));
    let build = Command::new("node")
        .current_dir(&ops)
        .args(["node_modules/vite/bin/vite.js", "build", "--outDir"])
        .arg(&ui)
        .status()
        .await
        .unwrap();
    assert!(build.success());
    for entry in ["worker", "table"] {
        run_scenario(&ops, &ui, entry).await;
    }
    std::fs::remove_dir_all(ui).unwrap();
}

async fn run_scenario(ops: &Path, ui: &Path, entry: &str) {
    let db = TestDatabase::create_migrated().await.unwrap();
    let version: i32 = sqlx::query_scalar("SELECT current_setting('server_version_num')::int")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(version / 10_000, 17);
    let app = TestApp::with_platform(&db, Some(EXPECTED_COMMIT), Arc::new(SystemClock), |key| {
        (key == OPS_UI_DIR_ENV).then(|| ui.to_str().unwrap().to_owned())
    });
    let owner = seed_account(&app.pool, EMAIL, "owner").await;
    let worker = seed_worker(&app.pool, "interrupted-worker").await;
    let job = interrupted_install(&app, owner, worker).await;
    if entry == "worker" {
        fill_history(&app, job).await;
    }
    let before = stored(&app, job).await;
    assert_eq!(before["status"], "installed");
    assert_eq!(before["installed_version"], TARGET_VERSION);
    assert_eq!(before["restart_scheduled"], false);
    let passed = browser(ops, &app, worker, job, entry).await;
    let after = stored(&app, job).await;
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM active_worker_updates WHERE worker_id=$2),
                (SELECT count(*) FROM events WHERE type='worker.update_failed'
                 AND resource_id=$1::uuid::text AND worker_id=$2),
                count(*), count(*) FILTER (WHERE actor_type='user' AND actor_account_id=$3
                 AND outcome='success' AND metadata->>'error_code'='operator_abandoned')
         FROM audit_events WHERE action='worker.update_failed' AND target_id=$1",
    )
    .bind(job)
    .bind(worker)
    .bind(owner)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    db.cleanup().await.unwrap();
    assert!(passed, "Ops browser scenario failed: {entry}");
    assert_eq!(counts, (0, 1, 1, 1));
    assert_eq!(after["status"], "failed");
    assert_eq!(after["last_error_code"], "operator_abandoned");
    assert!(!after["finished_at"].is_null());
    for key in [
        "worker_id",
        "attempt",
        "sha256",
        "installed_version",
        "drained",
        "restart_scheduled",
    ] {
        assert_eq!(after[key], before[key], "{key}");
    }
    println!("Ops {entry}: committed once, reconciled, persisted state and audit verified");
}
