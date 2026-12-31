//! Ops revocation must settle pending updates without changing terminal evidence.
mod p3_09_support;
mod support;

use atrium_server::queue::revoke_worker_in_tx;
use axum::http::{Method, StatusCode};
use p3_09_support::{
    Session, TARGET_VERSION, TestApp, bearer_headers, create_worker_agent_token,
    fixture_schedule_body, login, seed_account, seed_project, seed_worker, send_json,
};
use serde_json::{Value, json};
use support::db::migrated_test_db_or_skip;
use time::OffsetDateTime;
use uuid::Uuid;

async fn revoke(app: &TestApp, session: &Session, worker: Uuid) -> Value {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/ops/actions/workers/{worker}/revoke"),
        session.mutation_headers(),
        Some(&json!({"reason_code":"worker_compromised"})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["status"], "offline");
    response.body
}

async fn stored(app: &TestApp, job: Uuid) -> Value {
    sqlx::query_scalar("SELECT to_jsonb(j) FROM worker_update_jobs j WHERE id=$1")
        .bind(job)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

async fn check_rollback(app: &TestApp, worker: Uuid, job: Uuid, before: &Value) {
    let mut tx = app.pool.begin().await.unwrap();
    revoke_worker_in_tx(&mut tx, worker, OffsetDateTime::now_utc())
        .await
        .unwrap();
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM active_worker_updates WHERE worker_id=$1),
                (SELECT count(*) FROM events WHERE worker_id=$1 AND type='worker.update_failed'),
                (SELECT count(*) FROM audit_events WHERE target_id=$2 AND action='worker.update_failed')",
    )
    .bind(worker)
    .bind(job)
    .fetch_one(tx.as_mut())
    .await
    .unwrap();
    assert_eq!(counts, (0, 1, 1));
    tx.rollback().await.unwrap();
    assert_eq!(&stored(app, job).await, before);
}

async fn check_settlement(app: &TestApp, worker: Uuid, job: Uuid, before: &Value) {
    let after = stored(app, job).await;
    let terminal = matches!(before["status"].as_str(), Some("restarted" | "failed"));
    if terminal {
        assert_eq!(&after, before);
    } else {
        assert_eq!(after["status"], "failed", "from {}", before["status"]);
        assert_eq!(after["last_error_code"], "worker_revoked");
        assert!(after["finished_at"].is_string());
        for (key, value) in before.as_object().unwrap() {
            if !matches!(
                key.as_str(),
                "status" | "last_error_code" | "last_error_message" | "finished_at" | "updated_at"
            ) {
                assert_eq!(&after[key], value, "{key}");
            }
        }
    }
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM active_worker_updates WHERE worker_id=$1),
                (SELECT count(*) FROM events WHERE worker_id=$1 AND resource_id=$2::uuid::text
                  AND type='worker.update_failed' AND actor_type='system'
                  AND payload->>'error_code'='worker_revoked'),
                (SELECT count(*) FROM audit_events WHERE target_id=$2
                  AND action='worker.update_failed' AND metadata->>'error_code'='worker_revoked')",
    )
    .bind(worker)
    .bind(job)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let expected = i64::from(!terminal);
    assert_eq!(counts, (0, expected, expected));
}

#[tokio::test]
async fn ops_revoke_settles_only_active_jobs_and_fences_late_reports() {
    let Some(db) = migrated_test_db_or_skip("p309_update_revoke").await else {
        return;
    };
    let app = TestApp::new(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "updates", owner, None, "dev").await;
    let session = login(&app, "owner@example.test").await;
    for stage in [
        "requested",
        "verified",
        "draining",
        "installed",
        "restarted",
        "failed",
    ] {
        let worker = seed_worker(&app.pool, &format!("worker-{stage}")).await;
        let token = create_worker_agent_token(
            &app.pool,
            worker,
            owner,
            &[project],
            &["worker:register", "worker:update"],
        )
        .await;
        let scheduled = send_json(
            &app,
            Method::POST,
            "/api/v1/ops/updates",
            session.mutation_headers(),
            Some(&fixture_schedule_body(&[worker], stage)),
        )
        .await;
        assert_eq!(scheduled.status, StatusCode::OK, "{}", scheduled.text);
        let job = Uuid::parse_str(scheduled.body["jobs"][0]["job_id"].as_str().unwrap()).unwrap();
        let state = format!("/api/v1/worker/update-jobs/{job}/state");
        let post = async |url: &str, mut body: Value| {
            body["worker_id"] = json!(worker);
            send_json(&app, Method::POST, url, bearer_headers(&token), Some(&body)).await
        };
        let restart = json!({"status":"restarted","installed_version":TARGET_VERSION,
            "drained":true,"restart_scheduled":true});
        if stage != "requested" {
            let claim = post("/api/v1/worker/update-jobs/claim", json!({})).await;
            assert_eq!(claim.body["job"]["attempt"], 1);
            let steps = if stage == "failed" {
                vec![json!({"status":"failed","error_code":"install_conflict"})]
            } else {
                vec![
                    json!({"status":"verified"}),
                    json!({"status":"draining"}),
                    json!({"status":"installed","installed_version":TARGET_VERSION,
                        "drained":true,"restart_scheduled":false}),
                    restart.clone(),
                ]
            };
            for step in steps {
                let done = step["status"] == stage;
                let response = post(&state, step).await;
                assert_eq!(response.status, StatusCode::OK, "{}", response.text);
                if done {
                    break;
                }
            }
        }
        let before = stored(&app, job).await;
        assert_eq!(before["status"], stage);
        if stage == "installed" {
            check_rollback(&app, worker, job, &before).await;
        }
        let first = revoke(&app, &session, worker).await;
        assert_eq!(first["revoked_agent_tokens"], 1);
        let settled = stored(&app, job).await;
        assert_eq!(revoke(&app, &session, worker).await["replayed"], true);
        assert_eq!(post(&state, restart).await.status, StatusCode::UNAUTHORIZED);
        assert_eq!(stored(&app, job).await, settled);
        check_settlement(&app, worker, job, &before).await;
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn concurrent_schedule_and_revoke_cannot_leave_an_active_job() {
    let Some(db) = migrated_test_db_or_skip("p309_update_revoke_race").await else {
        return;
    };
    let app = TestApp::new(&db);
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let worker = seed_worker(&app.pool, "racing-worker").await;
    let schedule = async |id: &str| {
        send_json(
            &app,
            Method::POST,
            "/api/v1/ops/updates",
            session.mutation_headers(),
            Some(&fixture_schedule_body(&[worker], id)),
        )
        .await
    };
    let (result, _) = tokio::join!(schedule("racing"), revoke(&app, &session, worker));
    assert_eq!(schedule("after").await.status, StatusCode::CONFLICT);
    let jobs: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT status, last_error_code FROM worker_update_jobs WHERE worker_id=$1")
            .bind(worker)
            .fetch_all(&app.pool)
            .await
            .unwrap();
    match result.status {
        StatusCode::OK => assert_eq!(jobs, [("failed".into(), Some("worker_revoked".into()))]),
        StatusCode::CONFLICT => assert_eq!(jobs.len(), 0, "unexpected update jobs: {jobs:?}"),
        _ => panic!("{}", result.text),
    }
    db.cleanup().await.unwrap();
}
