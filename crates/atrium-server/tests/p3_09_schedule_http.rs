//! A signed worker update stops command and checkout admission. Scheduling
//! and the idempotency response must commit under the original Ops grant.
mod p3_09_support;
mod support;

use atrium_server::auth::ManualClock;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use p3_09_support::{
    EXPECTED_COMMIT, TestApp, TestResponse, bearer_headers, create_pat, fixture_schedule_body,
    login, seed_account, seed_project, seed_worker, send, send_json,
};
use serde_json::{Value, json};
use std::sync::Arc;
use support::db::{during_write, migrated_test_db_or_skip};
use time::{Duration, OffsetDateTime};

const ENDPOINT: &str = "/api/v1/ops/updates";

async fn schedule(app: &TestApp, mut headers: HeaderMap, body: &Value) -> TestResponse {
    headers.insert("idempotency-key", HeaderValue::from_static("rollout-1"));
    send_json(app, Method::POST, ENDPOINT, headers, Some(body)).await
}

async fn receipts(app: &TestApp) -> (i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM worker_update_jobs),
                (SELECT count(*) FROM events WHERE type='worker.update_requested'),
                (SELECT count(*) FROM audit_events WHERE action='worker.update_requested'),
                (SELECT count(*) FROM update_request_idempotency)",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn update_scopes_require_a_current_ops_account() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_member").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = &app.pool;
    let account = seed_account(pool, "scheduler@example.test", "admin").await;
    let worker = seed_worker(pool, "test-worker").await;
    let pat = create_pat(pool, account, &[], &["ops:admin"], false, "scheduler").await;
    let body = fixture_schedule_body(&[worker], "upd-scheduler");
    let first = schedule(&app, bearer_headers(&pat), &body).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    sqlx::query("UPDATE accounts SET global_role='member' WHERE id=$1 RETURNING id")
        .bind(account)
        .fetch_one(pool)
        .await
        .unwrap();
    let list = send(&app, Method::GET, ENDPOINT, bearer_headers(&pat), None).await;
    let replay = schedule(&app, bearer_headers(&pat), &body).await;
    for denied in [list, replay] {
        denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
        assert!(!denied.text.contains("upd-scheduler"));
    }
    assert_eq!(receipts(&app).await, (1, 1, 1, 1));
}

#[tokio::test]
async fn worker_updates_require_explicit_ops_access_through_the_last_write() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_grants").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let project = seed_project(pool, "project", owner, None, "dev").await;
    let worker = seed_worker(pool, "test-worker").await;
    let session = login(&app, "owner@example.test").await;
    let issue = async |scope: &str| {
        let issued = send_json(
            &app,
            Method::POST,
            "/api/v1/tokens",
            session.mutation_headers(),
            Some(&json!({"name":scope,"project_ids":[project],"scopes":[scope]})),
        )
        .await;
        assert_eq!(issued.status, StatusCode::OK);
        (
            bearer_headers(issued.body["token"].as_str().unwrap()),
            uuid::Uuid::parse_str(issued.body["pat"]["id"].as_str().unwrap()).unwrap(),
        )
    };
    let body = fixture_schedule_body(&[worker], "upd-grants");
    let (project_only, _) = issue("project:write").await;
    let (ops, token) = issue("ops:admin").await;
    let team = uuid::Uuid::now_v7();
    sqlx::query("INSERT INTO teams (id,project_id,name,slug) VALUES($1,$2,'Isolated','isolated')")
        .bind(team)
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    schedule(&app, project_only.clone(), &body)
        .await
        .assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let narrowed = during_write(
        pool,
        "update_request_idempotency",
        schedule(&app, ops.clone(), &body),
        async {
            sqlx::query("INSERT INTO personal_access_token_teams(token_id,team_id) VALUES($1,$2)")
                .bind(token)
                .bind(team)
                .execute(pool)
                .await
                .unwrap();
        },
    )
    .await;
    narrowed.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(receipts(&app).await, (0, 0, 0, 0));
    let (admin, _) = issue("ops:admin").await;
    let created = schedule(&app, admin, &body).await;
    assert_eq!(created.status, StatusCode::OK);
    for (headers, status, code) in [
        (project_only, StatusCode::FORBIDDEN, "insufficient_scope"),
        (ops, StatusCode::NOT_FOUND, "not_found"),
    ] {
        let replay = schedule(&app, headers.clone(), &body).await;
        let list = send(&app, Method::GET, ENDPOINT, headers, None).await;
        for denied in [replay, list] {
            denied.assert_error(status, code);
            assert!(!denied.text.contains("upd-grants"));
        }
    }
    assert_eq!(receipts(&app).await, (1, 1, 1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stale_build_diagnostics_do_not_repeat_credentials_from_legacy_worker_fields() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_stale_redaction").await else {
        return;
    };
    let app = TestApp::new(&db);
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let worker = seed_worker(&app.pool, "legacy").await;
    let session = login(&app, "owner@example.test").await;
    let marker = "synthetic-p309-credential";
    sqlx::query(
        "UPDATE workers SET name='token=' || $2,version='Bearer ' || $2,
                 build_commit='password=' || $2 WHERE id=$1",
    )
    .bind(worker)
    .bind(marker)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO worker_build_status(worker_id,reported_version,reported_build_commit,build_status,
                 renderer_status,stale_build,degraded,design_render_allowed,evaluated_at,reasons)
                 SELECT id,version,build_commit,'unknown','unknown',true,true,false,now(),
                   jsonb_build_array(jsonb_build_object('code','build_commit_unknown','actual',build_commit))
                 FROM workers WHERE id=$1")
        .bind(worker).execute(&app.pool).await.unwrap();
    for (method, path, headers) in [
        (
            Method::GET,
            "/api/v1/ops/updates/stale-builds".to_owned(),
            session.read_headers(),
        ),
        (
            Method::GET,
            format!("/api/v1/ops/workers/{worker}"),
            session.read_headers(),
        ),
        (
            Method::POST,
            "/api/v1/ops/updates/stale-builds/refresh".to_owned(),
            session.mutation_headers(),
        ),
        (
            Method::GET,
            format!("/api/v1/ops/workers/{worker}"),
            session.read_headers(),
        ),
    ] {
        let response = send(&app, method, &path, headers, None).await;
        assert_eq!(response.status, StatusCode::OK);
        assert!(!response.text.contains(marker), "{path}");
    }
    let safe: bool = sqlx::query_scalar(
        "SELECT stale_build AND NOT design_render_allowed AND NOT (to_jsonb(b)::text LIKE $2)
            AND NOT EXISTS(SELECT FROM events WHERE worker_id=$1 AND payload::text LIKE $2)
         FROM worker_build_status b WHERE worker_id=$1",
    )
    .bind(worker)
    .bind(format!("%{marker}%"))
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(safe);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stale_build_refresh_loses_all_tentative_evidence_if_the_admin_grant_changes() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_refresh_grant").await else {
        return;
    };
    let app = TestApp::new(&db);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let admin = seed_account(&app.pool, "admin@example.test", "admin").await;
    let first = seed_worker(&app.pool, "a").await;
    let second = seed_worker(&app.pool, "b").await;
    sqlx::query("UPDATE workers SET build_commit='unknown' WHERE id IN ($1,$2)")
        .bind(first)
        .bind(second)
        .execute(&app.pool)
        .await
        .unwrap();
    let pat = create_pat(&app.pool, admin, &[], &["ops:admin"], false, "refresh").await;
    let refresh = async |headers| {
        send(
            &app,
            Method::POST,
            "/api/v1/ops/updates/stale-builds/refresh",
            headers,
            None,
        )
        .await
    };
    let counts = async || {
        sqlx::query_as::<_, (i64, i64, i64, i64)>(
            "SELECT (SELECT count(*) FROM workers WHERE stale_build),
                (SELECT count(*) FROM worker_build_status),
                (SELECT count(*) FROM events WHERE type='worker.stale_build'),
                (SELECT count(*) FROM audit_events WHERE action='worker.stale_build')",
        )
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    let denied = during_write(
        &app.pool,
        "audit_events",
        refresh(bearer_headers(&pat)),
        async {
            sqlx::query("UPDATE accounts SET global_role='member' WHERE id=$1 RETURNING id")
                .bind(admin)
                .fetch_one(&app.pool)
                .await
                .unwrap();
        },
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(counts().await, (0, 0, 0, 0));
    let valid = create_pat(&app.pool, owner, &[], &["ops:admin"], false, "refresh").await;
    for _ in 0..2 {
        let response = refresh(bearer_headers(&valid)).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        assert_eq!(counts().await, (2, 2, 2, 2));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn update_schedule_withdrawn_during_the_final_write_leaves_workers_available() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_auth").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = &app.pool;
    let owner = seed_account(pool, "scheduler@example.test", "owner").await;
    let a = seed_worker(pool, "worker-a").await;
    let b = seed_worker(pool, "worker-b").await;
    let pat = create_pat(pool, owner, &[], &["ops:admin"], false, "scheduler").await;
    let body = fixture_schedule_body(&[b, a], "upd-scheduler");
    let denied = during_write(
        pool,
        "update_request_idempotency",
        schedule(&app, bearer_headers(&pat), &body),
        async {
            sqlx::query(
                "UPDATE personal_access_tokens SET read_only=true WHERE account_id=$1 RETURNING id",
            )
            .bind(owner)
            .fetch_one(pool)
            .await
            .unwrap();
        },
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(receipts(&app).await, (0, 0, 0, 0));
    let session = login(&app, "scheduler@example.test").await;
    let expired = during_write(
        pool,
        "audit_events",
        schedule(&app, session.mutation_headers(), &body),
        async {
            sqlx::query("UPDATE sessions SET revoked_at=now() WHERE account_id=$1 RETURNING id")
                .bind(owner)
                .fetch_one(pool)
                .await
                .unwrap();
        },
    )
    .await;
    expired.assert_error(StatusCode::UNAUTHORIZED, "session_expired");
    assert_eq!(receipts(&app).await, (0, 0, 0, 0));
    let fresh = login(&app, "scheduler@example.test").await;
    let accepted = schedule(&app, fresh.mutation_headers(), &body).await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.text);
    assert_eq!(accepted.header("x-atrium-idempotent-replay"), None);
    assert_eq!(accepted.body["jobs"][0]["worker_id"], b.to_string());
    assert_eq!(accepted.body["jobs"][1]["worker_id"], a.to_string());
    assert_eq!(receipts(&app).await, (2, 2, 2, 1));
}

#[tokio::test]
async fn update_schedule_cannot_publish_an_expired_manifest_after_a_database_wait() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_expiry").await else {
        return;
    };
    let now = OffsetDateTime::now_utc();
    let clock = Arc::new(ManualClock::new(now));
    let app = TestApp::with_clock(&db, Some(EXPECTED_COMMIT), clock.clone());
    let pool = &app.pool;
    seed_account(pool, "scheduler@example.test", "owner").await;
    let worker = seed_worker(pool, "test-worker").await;
    let session = login(&app, "scheduler@example.test").await;
    let body = fixture_schedule_body(&[worker], "upd-scheduler");
    let expired = during_write(
        pool,
        "update_request_idempotency",
        schedule(&app, session.mutation_headers(), &body),
        async {
            clock.set(now + Duration::minutes(11));
        },
    )
    .await;
    expired.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(receipts(&app).await, (0, 0, 0, 0));
}

#[tokio::test]
async fn update_schedule_needs_the_entire_configured_commit_even_if_the_prefix_matches() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_pin").await else {
        return;
    };
    let app = TestApp::new(&db);
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let worker = seed_worker(&app.pool, "pin-worker").await;
    let session = login(&app, "owner@example.test").await;
    let body = fixture_schedule_body(&[worker], "upd-pinned");
    let abbreviated = TestApp::with_expected_commit(&db, Some(&EXPECTED_COMMIT[..12]));
    let mut longer = p3_09_support::fixture_signed_update("upd-longer");
    longer.manifest.expected_commit = format!("{EXPECTED_COMMIT}{}", "a".repeat(24));
    longer
        .manifest
        .worker
        .commit
        .clone_from(&longer.manifest.expected_commit);
    longer.signature = atrium_contracts::updates::fixture_sign_manifest(
        &p3_09_support::fixture_key(),
        &longer.manifest,
    )
    .unwrap();
    let different = serde_json::json!({"worker_ids":[worker],"signed_manifest":longer});
    for (server, request) in [(&abbreviated, &body), (&app, &different)] {
        let denied = schedule(server, session.mutation_headers(), request).await;
        denied.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(denied.text.contains("expected_commit"));
        assert_eq!(receipts(&app).await, (0, 0, 0, 0));
    }
    let ready = schedule(&app, session.mutation_headers(), &body).await;
    assert_eq!(ready.status, StatusCode::OK, "{}", ready.text);
    assert_eq!(receipts(&app).await, (1, 1, 1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn update_schedule_requires_the_configured_worker_and_renderer_versions_and_protocols() {
    use atrium_server::updates::stale::{EXPECTED_RENDERERS_ENV, EXPECTED_VERSION_ENV};
    use p3_09_support::{TARGET_VERSION, fixture_renderers};
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_renderers").await else {
        return;
    };
    let configured = |version: &str, adapter: &str, protocols: Vec<u32>| {
        let mut renderers = fixture_renderers();
        renderers[1].adapter_version = adapter.to_owned();
        renderers[1].protocol_versions = protocols;
        TestApp::with_platform(
            &db,
            Some(EXPECTED_COMMIT),
            Arc::new(atrium_server::auth::SystemClock),
            |name| match name {
                EXPECTED_RENDERERS_ENV => Some(serde_json::to_string(&renderers).unwrap()),
                EXPECTED_VERSION_ENV => Some(version.to_owned()),
                _ => None,
            },
        )
    };
    let app = configured(TARGET_VERSION, TARGET_VERSION, vec![1]);
    seed_account(&app.pool, "owner@example.test", "owner").await;
    let worker = seed_worker(&app.pool, "version-worker").await;
    let session = login(&app, "owner@example.test").await;
    let body = fixture_schedule_body(&[worker], "upd-matched");
    let policies = [
        (configured(TARGET_VERSION, "0.3.0", vec![1]), "renderers"),
        (
            configured(TARGET_VERSION, TARGET_VERSION, vec![1, 2]),
            "renderers",
        ),
        (
            configured("0.3.0", TARGET_VERSION, vec![1]),
            "target_version",
        ),
        (
            configured(
                &format!("{TARGET_VERSION}+another"),
                TARGET_VERSION,
                vec![1],
            ),
            "target_version",
        ),
    ];
    for (server, field) in &policies {
        let denied = schedule(server, session.mutation_headers(), &body).await;
        denied.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(denied.text.contains(field));
        assert_eq!(receipts(&app).await, (0, 0, 0, 0));
    }
    let ready = schedule(&app, session.mutation_headers(), &body).await;
    assert_eq!(ready.status, StatusCode::OK, "{}", ready.text);
    // A cached success cannot approve an obsolete rollout after policy changes.
    for (server, _) in &policies {
        let denied = schedule(server, session.mutation_headers(), &body).await;
        denied.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    assert_eq!(receipts(&app).await, (1, 1, 1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn update_schedule_rejects_a_manifest_before_its_signed_issue_time() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_early").await else {
        return;
    };
    let now = OffsetDateTime::now_utc();
    let clock = Arc::new(ManualClock::new(now - Duration::minutes(2)));
    let app = TestApp::with_clock(&db, Some(EXPECTED_COMMIT), clock.clone());
    seed_account(&app.pool, "scheduler@example.test", "owner").await;
    let worker = seed_worker(&app.pool, "scheduled-worker").await;
    let session = login(&app, "scheduler@example.test").await;
    let body = fixture_schedule_body(&[worker], "upd-future");
    let early = schedule(&app, session.mutation_headers(), &body).await;
    early.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(early.text.contains("/signed_manifest/manifest/issued_at"));
    assert_eq!(receipts(&app).await, (0, 0, 0, 0));
    clock.set(now);
    let ready = schedule(&app, session.mutation_headers(), &body).await;
    assert_eq!(ready.status, StatusCode::OK, "{}", ready.text);
    assert_eq!(receipts(&app).await, (1, 1, 1, 1));
}

#[tokio::test]
async fn update_schedule_does_not_substitute_a_different_signature_on_replay() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_signature").await else {
        return;
    };
    let app = TestApp::new(&db);
    seed_account(&app.pool, "scheduler@example.test", "owner").await;
    let worker = seed_worker(&app.pool, "scheduled-worker").await;
    let session = login(&app, "scheduler@example.test").await;
    let body = fixture_schedule_body(&[worker], "upd-signed");
    let send = async |body: &Value| {
        send_json(
            &app,
            Method::POST,
            ENDPOINT,
            session.mutation_headers(),
            Some(body),
        )
        .await
    };
    let created = send(&body).await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    for terminal in [false, true] {
        if terminal {
            sqlx::query("UPDATE worker_update_jobs SET status='failed',finished_at=now() WHERE worker_id=$1")
                .bind(worker).execute(&app.pool).await.unwrap();
        }
        for field in ["signing_key_id", "signature"] {
            let mut changed = body.clone();
            let original = body["signed_manifest"][field].as_str().unwrap();
            changed["signed_manifest"][field] = Value::from(format!(
                "{}{}",
                if original.starts_with('a') { "b" } else { "a" },
                &original[1..]
            ));
            send(&changed)
                .await
                .assert_error(StatusCode::CONFLICT, "conflict");
        }
        let replay = send(&body).await;
        assert_eq!(
            replay.body["jobs"][0]["job_id"],
            created.body["jobs"][0]["job_id"]
        );
        assert_eq!(receipts(&app).await, (1, 1, 1, 0));
    }
}

#[tokio::test]
async fn concurrent_update_requests_replay_the_same_committed_receipt() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_update_replay").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = &app.pool;
    seed_account(pool, "scheduler@example.test", "owner").await;
    let worker = seed_worker(pool, "test-worker").await;
    let session = login(&app, "scheduler@example.test").await;
    let body = fixture_schedule_body(&[worker], "upd-scheduler");
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM workers WHERE id=$1 FOR UPDATE")
        .bind(worker)
        .fetch_one(blocker.as_mut())
        .await
        .unwrap();
    let release = async {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_stat_activity
                    WHERE datname=current_database() AND state='active' AND wait_event_type='Lock'",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting >= 2 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("both schedule requests reached PostgreSQL");
        blocker.commit().await.unwrap();
    };
    let (a, b, ()) = tokio::join!(
        schedule(&app, session.mutation_headers(), &body),
        schedule(&app, session.mutation_headers(), &body),
        release
    );
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK));
    assert_eq!(a.body, b.body);
    assert_ne!(
        a.header("x-atrium-idempotent-replay"),
        b.header("x-atrium-idempotent-replay")
    );
    assert_eq!(receipts(&app).await, (1, 1, 1, 1));
}
