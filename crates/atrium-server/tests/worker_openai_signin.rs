//! Device authorization across owner and worker sessions, with a real Postgres audit log.
mod p7_03_support;
mod support;

use axum::http::{Method, StatusCode};
use p7_03_support::{
    TestApp, bearer_headers, create_agent_token, create_pat, dt, login, seed_account, seed_project,
    seed_run, seed_task, seed_worker, send_json,
};
use serde_json::{Value, json};
use support::db::migrated_test_db_or_skip;
use uuid::Uuid;

const LIST: &str = "/api/v1/me/worker-sign-ins";
const WORKER: &str = "/api/v1/worker/openai";

#[tokio::test]
async fn worker_openai_signin_reports_a_fresh_login_without_retaining_deleted_task_alerts() {
    let Some(db) = migrated_test_db_or_skip("worker_openai_first_login").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(&app.pool, "fresh", "Fresh", owner).await;
    let worker = seed_worker(&app.pool, "fresh").await;
    let list = || send_json(&app, Method::GET, LIST, session.read_headers(), None);
    let required = json!({"worker_id": worker, "state": "required"});
    let (token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:heartbeat"],
        Some(worker),
    )
    .await;
    assert_eq!(list().await.body["items"], json!([]));
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            WORKER,
            bearer_headers(&token),
            Some(&required)
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        list().await.body["items"],
        json!([{"worker_id":worker,"name":"Worker fresh","online":true}])
    );
    app.set_now(now + time::Duration::seconds(41));
    assert_eq!(list().await.body["items"][0]["online"], false);
    let idle = json!({"worker_id":worker,"state":"idle"});
    send_json(
        &app,
        Method::POST,
        WORKER,
        bearer_headers(&token),
        Some(&idle),
    )
    .await;
    assert_eq!(list().await.body["items"], json!([]));

    let task = seed_block(&app, project, worker, "reviewer_config_failed").await;
    assert_eq!(
        list().await.body["items"][0]["worker_id"],
        worker.to_string()
    );
    sqlx::query("UPDATE tasks SET deleted_at=now() WHERE id=$1")
        .bind(task)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(list().await.body["items"], json!([]));
    seed_block(&app, project, worker, "reviewer_config_failed").await;
    sqlx::query("UPDATE projects SET deleted_at=now() WHERE id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(list().await.body["items"], json!([]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn worker_openai_signin_is_owner_initiated_bound_ephemeral_and_audited() {
    let Some(db) = migrated_test_db_or_skip("worker_openai_signin").await else {
        return;
    };
    let now = dt("2026-12-15T12:35:00.000Z");
    let app = TestApp::new(&db, now);
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    seed_account(&app.pool, "admin@example.test", "admin").await;
    let project = seed_project(&app.pool, "signin", "Sign in", owner).await;
    let worker = seed_worker(&app.pool, "review").await;
    let other = seed_worker(&app.pool, "other").await;
    let task = seed_block(&app, project, worker, "reviewer_config_failed").await;
    seed_block(&app, project, other, "configuration_failed").await;
    sqlx::query(
        "UPDATE project_loops SET state='paused', revision=12, only_task_id=$2 WHERE project_id=$1",
    )
    .bind(project)
    .bind(task)
    .execute(&app.pool)
    .await
    .unwrap();
    let session = login(&app, "owner@example.test").await;
    let admin = login(&app, "admin@example.test").await;
    let (pat, _) = create_pat(&app.pool, owner, &[project], &["task:read"], false, "test").await;
    assert_eq!(
        send_json(&app, Method::GET, LIST, bearer_headers(&pat), None)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let (token, _) = create_agent_token(
        &app.pool,
        owner,
        &[project],
        &["worker:heartbeat"],
        Some(worker),
    )
    .await;
    let path = format!("{LIST}/{worker}/openai");
    let existing = send_json(&app, Method::GET, LIST, session.read_headers(), None).await;
    assert_eq!(
        existing.body["items"],
        json!([{"worker_id":worker,"name":"Worker review","online":false}])
    );
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            &path,
            session.mutation_headers(),
            Some(&json!({}))
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    let report = |body: Value| {
        let app = &app;
        let headers = bearer_headers(&token);
        async move { send_json(app, Method::POST, WORKER, headers, Some(&body)).await }
    };
    let idle = json!({"worker_id":worker,"state":"required"});
    let first = report(idle.clone()).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert!(first.body["request_id"].is_null());
    assert_eq!(
        report(json!({"worker_id": other,"state":"required"}))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let notices = send_json(&app, Method::GET, LIST, session.read_headers(), None).await;
    assert_eq!(notices.body["items"][0]["worker_id"], worker.to_string());
    assert_eq!(notices.body["items"][0]["name"], "Worker review");
    assert_eq!(notices.body["items"][0]["online"], true);
    assert_eq!(
        send_json(&app, Method::GET, LIST, admin.read_headers(), None)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            &path,
            session.read_headers(),
            Some(&json!({}))
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            &path,
            admin.mutation_headers(),
            Some(&json!({}))
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let start = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(start.body["state"], "starting");
    let request_id = report(idle.clone()).await.body["request_id"].clone();
    assert!(request_id.is_string());
    let waiting =
        json!({"worker_id":worker,"state":"verifying","request_id":request_id,"code":"ABCD-1234"});
    let mut invalid = waiting.clone();
    invalid["url"] = json!("https://example.test");
    assert!(report(invalid).await.status.is_client_error());
    let mut stale = waiting.clone();
    stale["request_id"] = json!(Uuid::now_v7());
    assert!(report(stale).await.body["request_id"].is_null());
    assert_eq!(report(waiting.clone()).await.status, StatusCode::OK);
    let view = send_json(&app, Method::GET, &path, session.read_headers(), None).await;
    assert_eq!(view.body["code"], "ABCD-1234");
    assert_eq!(view.header("cache-control"), Some("no-store"));
    let another = login(&app, "owner@example.test").await;
    assert_eq!(
        send_json(
            &app,
            Method::POST,
            &path,
            another.mutation_headers(),
            Some(&json!({}))
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        send_json(&app, Method::GET, &path, another.read_headers(), None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert!(
        !send_json(&app, Method::GET, LIST, session.read_headers(), None)
            .await
            .text
            .contains("ABCD-1234")
    );
    let success = json!({"state":"connected","worker_id":worker,"request_id":request_id});
    assert!(report(success.clone()).await.body["request_id"].is_null());
    assert!(report(success).await.body["request_id"].is_null());
    assert!(report(waiting).await.body["request_id"].is_null());
    let view = send_json(&app, Method::GET, &path, session.read_headers(), None).await;
    assert_eq!(view.body["state"], "connected");
    assert!(view.body["code"].is_null());
    assert_eq!(
        send_json(&app, Method::GET, LIST, session.read_headers(), None)
            .await
            .body["items"],
        json!([])
    );
    let rows: Vec<(String, Value)> = sqlx::query_as("SELECT action,metadata FROM audit_events WHERE target_id=$1 AND action LIKE 'worker.openai_%' ORDER BY seq")
        .bind(worker).fetch_all(&app.pool).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].0, "worker.openai_connected");
    assert!(!format!("{rows:?}").contains("ABCD-1234"));
    let restarted = TestApp::new(&db, now);
    assert_eq!(
        send_json(&restarted, Method::GET, LIST, session.read_headers(), None)
            .await
            .body["items"],
        json!([])
    );
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT t.status='blocked' AND t.needs_attention_reason='provider_auth_required'
            AND t.attempts_used=0 AND l.state='paused' AND l.revision=12 AND l.only_task_id=t.id
         FROM tasks t JOIN project_loops l ON l.project_id=t.project_id WHERE t.id=$1"
        )
        .bind(task)
        .fetch_one(&app.pool)
        .await
        .unwrap()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM worker_commands")
            .fetch_one(&app.pool)
            .await
            .unwrap(),
        0
    );
    // A restart while a code is visible must retire that code and allow a fresh attempt.
    report(idle.clone()).await;
    let retry = || {
        let app = &app;
        let path = &path;
        let headers = session.mutation_headers();
        async move { send_json(app, Method::POST, path, headers, Some(&json!({}))).await }
    };
    assert_eq!(retry().await.body["state"], "starting");
    let interrupted = report(idle.clone()).await.body["request_id"].clone();
    report(
        json!({"worker_id":worker,"state":"verifying","request_id":interrupted,"code":"ABCD-4321"}),
    )
    .await;
    assert!(report(idle.clone()).await.body["request_id"].is_null());
    let view = send_json(&app, Method::GET, &path, session.read_headers(), None).await;
    assert_eq!(view.body, json!({"state":"failed","code":null}));
    assert_eq!(retry().await.body["state"], "starting");
    let failed = report(idle.clone()).await.body["request_id"].clone();
    assert!(failed.is_string() && failed != interrupted);
    assert_eq!(
        report(json!({"worker_id":worker,"state":"connected","request_id":failed}))
            .await
            .status,
        StatusCode::CONFLICT
    );
    report(json!({"worker_id":worker,"state":"failed","request_id":failed})).await;
    assert_eq!(
        send_json(&app, Method::GET, &path, session.read_headers(), None)
            .await
            .body["state"],
        "failed"
    );
    // Let a still-pending attempt expire. A late reply cannot confirm it.
    report(idle.clone()).await;
    send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    let next = report(idle).await.body["request_id"].clone();
    assert!(next.is_string() && next != request_id);
    report(json!({"worker_id":worker,"state":"verifying","request_id":next,"code":"ABCD-2345"}))
        .await;
    app.set_now(now + time::Duration::minutes(11));
    assert!(
        report(json!({"worker_id":worker,"state":"connected","request_id":next}))
            .await
            .body["request_id"]
            .is_null()
    );
    assert_eq!(
        send_json(&app, Method::GET, &path, session.read_headers(), None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    db.cleanup().await.unwrap();
}

async fn report_required(app: &TestApp, worker: Uuid, token: &str) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        WORKER,
        bearer_headers(token),
        Some(&json!({"worker_id":worker,"state":"required"})),
    )
    .await
}

#[tokio::test]
async fn worker_cannot_continue_a_device_request_after_owner_logout() {
    let Some(db) = migrated_test_db_or_skip("worker_signin_logout").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(pool, "owner", "Owner", owner).await;
    let worker = seed_worker(pool, "device").await;
    let (token, _) =
        create_agent_token(pool, owner, &[project], &["worker:heartbeat"], Some(worker)).await;
    let path = format!("{LIST}/{worker}/openai");
    let required = || report_required(&app, worker, &token);
    assert_eq!(required().await.status, StatusCode::OK);
    let start = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(start.body["state"], "starting");
    let request_id = required().await.body["request_id"].clone();
    assert!(request_id.is_string());
    sqlx::query("UPDATE sessions SET revoked_at=now() WHERE id=$1")
        .bind(session.session_id)
        .execute(pool)
        .await
        .unwrap();
    let later = required().await;
    assert_eq!(later.status, StatusCode::OK);
    assert!(
        later.body["request_id"].is_null(),
        "worker received a signed-out owner's directive"
    );
    let another = login(&app, "owner@example.test").await;
    let fresh = send_json(
        &app,
        Method::POST,
        &path,
        another.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(fresh.body["state"], "starting");
    let next = required().await.body["request_id"].clone();
    assert!(next.is_string() && next != request_id);
    let stale =
        json!({"worker_id":worker,"state":"verifying","request_id":request_id,"code":"ABCD-1234"});
    let ignored = send_json(
        &app,
        Method::POST,
        WORKER,
        bearer_headers(&token),
        Some(&stale),
    )
    .await;
    assert!(ignored.body["request_id"].is_null());
    let view = send_json(&app, Method::GET, &path, another.read_headers(), None).await;
    assert_eq!(view.body, json!({"state":"starting","code":null}));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn sign_in_audit_wait_is_local_to_the_worker_and_requires_a_live_owner() {
    let Some(db) = migrated_test_db_or_skip("worker_signin_start").await else {
        return;
    };
    let app = TestApp::new(&db, time::OffsetDateTime::now_utc());
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(pool, "delayed", "Delayed", owner).await;
    let worker = seed_worker(pool, "starting").await;
    let other = seed_worker(pool, "online").await;
    let (token, _) =
        create_agent_token(pool, owner, &[project], &["worker:heartbeat"], Some(worker)).await;
    let (second, _) =
        create_agent_token(pool, owner, &[project], &["worker:heartbeat"], Some(other)).await;
    assert_eq!(
        report_required(&app, worker, &token).await.status,
        StatusCode::OK
    );
    let path = format!("{LIST}/{worker}/openai");
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE audit_events IN SHARE MODE")
        .execute(editing.as_mut())
        .await
        .unwrap();
    let body = json!({});
    let pending = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&body),
    );
    tokio::pin!(pending);
    tokio::select! {
        reply=&mut pending => panic!("missing owner audit: {}",reply.status),
        ()=support::db::wait_for_lock_wait(pool,"INSERT INTO audit_events",None,"owner sign-in audit") => {}
    }
    let active = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        report_required(&app, other, &second),
    )
    .await;
    sqlx::query("UPDATE sessions SET revoked_at=now() WHERE id=$1")
        .bind(session.session_id)
        .execute(editing.as_mut())
        .await
        .unwrap();
    editing.commit().await.unwrap();
    let response = pending.await;
    assert_eq!(
        active
            .expect("unrelated device poll stalled on the audit")
            .status,
        StatusCode::OK
    );
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    assert!(report_required(&app, worker, &token).await.body["request_id"].is_null());
    let started: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE target_id=$1 AND action='worker.openai_requested'",
    )
    .bind(worker)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(started, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_signin_must_recheck_the_reporting_token_before_confirming() {
    let Some(db) = migrated_test_db_or_skip("worker_signin_scope").await else {
        return;
    };
    let now = time::OffsetDateTime::now_utc();
    let app = TestApp::new(&db, now);
    let pool = &app.pool;
    let owner = seed_account(pool, "owner@example.test", "owner").await;
    let session = login(&app, "owner@example.test").await;
    let project = seed_project(pool, "delayed", "Delayed", owner).await;
    let worker = seed_worker(pool, "sign-in").await;
    let (token, id) =
        create_agent_token(pool, owner, &[project], &["worker:heartbeat"], Some(worker)).await;
    let path = format!("{LIST}/{worker}/openai");
    let report = async |body: Value| {
        send_json(
            &app,
            Method::POST,
            WORKER,
            bearer_headers(&token),
            Some(&body),
        )
        .await
    };
    assert_eq!(
        report_required(&app, worker, &token).await.status,
        StatusCode::OK
    );
    let start = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(start.body["state"], "starting");
    let request_id = report_required(&app, worker, &token).await.body["request_id"].clone();
    assert!(request_id.is_string());
    let verifying =
        json!({"worker_id":worker,"state":"verifying","request_id":request_id,"code":"ABCD-1234"});
    assert_eq!(report(verifying).await.status, StatusCode::OK);
    let success = json!({"worker_id":worker,"state":"connected","request_id":request_id});
    let status = async || send_json(&app, Method::GET, &path, session.read_headers(), None).await;
    let count = async || {
        sqlx::query_scalar::<_,i64>(
        "SELECT count(*) FROM audit_events WHERE target_id=$1 AND action='worker.openai_connected'"
    ).bind(worker).fetch_one(pool).await.unwrap()
    };
    for edit in ["scope", "token", "attempt"] {
        let deadline = now + time::Duration::seconds(5);
        sqlx::query(
            "UPDATE agent_tokens SET expires_at=$2,scopes=ARRAY['worker:heartbeat'] WHERE id=$1",
        )
        .bind(id)
        .bind((edit == "token").then_some(deadline))
        .execute(pool)
        .await
        .unwrap();
        let response =
            support::db::during_write(pool, "audit_events", report(success.clone()), async {
                match edit {
                    "scope" => {
                        sqlx::query(
                            "UPDATE agent_tokens SET scopes=ARRAY['worker:claim'] WHERE id=$1",
                        )
                        .bind(id)
                        .execute(pool)
                        .await
                        .unwrap();
                    }
                    "token" => app.set_now(deadline),
                    _ => app.set_now(now + time::Duration::minutes(11)),
                }
            })
            .await;
        let expected = match edit {
            "scope" => StatusCode::FORBIDDEN,
            "token" => StatusCode::UNAUTHORIZED,
            _ => StatusCode::OK,
        };
        assert_eq!(response.status, expected, "stale {edit} accepted");
        assert_eq!(
            count().await,
            0,
            "sign-in audit committed after loss of {edit}"
        );
        let current = status().await;
        if edit == "attempt" {
            assert_eq!(current.status, StatusCode::NOT_FOUND);
        } else {
            assert_eq!(current.body["state"], "verifying");
        }
    }
    assert!(report(success).await.body["request_id"].is_null());
    assert_eq!(count().await, 0);
    db.cleanup().await.unwrap();
}

async fn seed_block(app: &TestApp, project: Uuid, worker: Uuid, reason: &str) -> Uuid {
    let task = seed_task(&app.pool, project, "Work", "blocked", 0, 0, 5, 3).await;
    sqlx::query("UPDATE tasks SET needs_attention_reason='provider_auth_required' WHERE id=$1")
        .bind(task)
        .execute(&app.pool)
        .await
        .unwrap();
    let run = seed_run(
        &app.pool,
        task,
        Some(worker),
        "failed",
        Some("configuration"),
        Some(reason),
    )
    .await;
    sqlx::query(
        "UPDATE runs SET finished_at=created_at, agent_model='deepseek/deepseek-flash',
        dispatched_reviewer_model='openai/gpt-6.3-astra' WHERE id=$1",
    )
    .bind(run)
    .execute(&app.pool)
    .await
    .unwrap();
    task
}
