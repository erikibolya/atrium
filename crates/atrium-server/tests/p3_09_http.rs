//! P3-09 HTTP/API integration tests: admin/ops auth matrix (sessions/PAT scopes/read-only/CSRF/
//! agent denial), error envelope, idempotency replay, stale-build snapshot/refresh, worker
//! update-job claim/state endpoints and checkout-sync claim/result endpoints.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::assert_is_empty
)]

mod p3_09_support;
mod support;

use atrium_contracts::ids::RunId;
use atrium_contracts::updates::{
    CheckoutSyncStatus, UpdateJobStatus, WorkerCheckoutSyncClaimRequest,
    WorkerCheckoutSyncResultRequest, WorkerUpdateClaimRequest, WorkerUpdateStateReport,
};
use atrium_server::queue::{CommandCompletionStatus, CommandKind, CompletionContext, QueueActor};
use atrium_server::updates::sync_jobs::{
    CheckoutSyncService, EnqueueCheckoutSyncRequest, record_checkout_sync_after_merge_completion,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use p3_09_support::{
    EXPECTED_COMMIT, TARGET_VERSION, TestApp, bearer_headers, create_pat,
    create_worker_agent_token, fixture_schedule_body, fixture_signed_update, login, seed_account,
    seed_project, seed_worker, send, send_json,
};
use support::db::migrated_test_db_or_skip;

async fn seed_done_run(pool: &PgPool, project: Uuid, merge_commit: &str) -> (Uuid, Uuid) {
    let task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 't', 'done')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, merge_commit) \
         VALUES ($1, $2, 1, 'succeeded', $3)",
    )
    .bind(run)
    .bind(task)
    .bind(merge_commit)
    .execute(pool)
    .await
    .expect("run");
    (task, run)
}

async fn audit_exists(pool: &PgPool, action: &str, target_id: Uuid) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM audit_events WHERE action = $1 AND target_id = $2)",
    )
    .bind(action)
    .bind(target_id)
    .fetch_one(pool)
    .await
    .expect("audit exists")
}

fn with_header(mut headers: HeaderMap, name: &'static str, value: &str) -> HeaderMap {
    headers.insert(
        HeaderName::from_static(name),
        HeaderValue::from_str(value).expect("header"),
    );
    headers
}

#[tokio::test]
async fn ops_update_endpoints_enforce_auth_csrf_scopes_audit_and_validation() {
    let Some(db) = migrated_test_db_or_skip("p309_ops_http_auth").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p309-http-owner@example.test", "owner").await;
    let member = seed_account(&pool, "p309-http-member@example.test", "member").await;
    let project = seed_project(
        &pool,
        "p309-http-project",
        owner,
        Some("https://git.example.invalid/org/repo.git"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p309-http-worker").await;
    let worker2 = seed_worker(&pool, "p309-http-worker-2").await;
    let owner_session = login(&app, "p309-http-owner@example.test").await;
    let member_session = login(&app, "p309-http-member@example.test").await;

    // Cookie mutation without CSRF is rejected before state changes.
    let body = fixture_schedule_body(&[worker], "upd-http-1");
    let no_csrf = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        owner_session.read_headers(),
        Some(&body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let jobs_after_no_csrf: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_update_jobs")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(jobs_after_no_csrf, 0);

    // Non-admin session forbidden.
    let member_post = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        member_session.mutation_headers(),
        Some(&body),
    )
    .await;
    member_post.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let member_get = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates",
        member_session.read_headers(),
        None,
    )
    .await;
    member_get.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Owner session with CSRF schedules an update and audits it.
    let created = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        owner_session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "body: {}", created.text);
    assert_eq!(created.body["jobs"][0]["status"], "requested");
    assert_eq!(created.body["jobs"][0]["worker_id"], worker.to_string());
    assert_eq!(created.body["jobs"][0]["target_version"], TARGET_VERSION);
    assert_eq!(created.body["jobs"][0]["expected_commit"], EXPECTED_COMMIT);
    let job_id =
        Uuid::parse_str(created.body["jobs"][0]["job_id"].as_str().expect("job_id")).expect("uuid");
    assert!(audit_exists(&pool, "worker.update_requested", job_id).await);
    assert!(created.header("x-request-id").is_some());

    // Idempotency-Key replay returns the same response with replay header; different body conflicts.
    let mut idem_headers = owner_session.mutation_headers();
    idem_headers = with_header(idem_headers, "idempotency-key", "p309-idem-1");
    let idem_body = fixture_schedule_body(&[worker2], "upd-http-idem");
    let first = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        idem_headers.clone(),
        Some(&idem_body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "body: {}", first.text);
    assert_eq!(first.header("x-atrium-idempotent-replay"), None);
    let replay = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        idem_headers.clone(),
        Some(&idem_body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "body: {}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, first.body);
    let conflict_body = fixture_schedule_body(&[worker2], "upd-http-idem-other");
    let conflict = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        idem_headers,
        Some(&conflict_body),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // PAT scopes/read-only matrix.
    let pat_admin = create_pat(&pool, owner, &[], &["ops:admin"], false, "ops admin").await;
    let pat_read = create_pat(&pool, owner, &[], &["ops:read"], false, "ops read").await;
    let pat_none = create_pat(&pool, owner, &[], &["project:read"], false, "no ops").await;
    let pat_readonly = create_pat(&pool, owner, &[], &["ops:admin"], true, "readonly ops").await;
    let worker3 = seed_worker(&pool, "p309-http-worker-3").await;
    let pat_body = fixture_schedule_body(&[worker3], "upd-http-pat");
    let pat_success = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        bearer_headers(&pat_admin),
        Some(&pat_body),
    )
    .await;
    assert_eq!(
        pat_success.status,
        StatusCode::OK,
        "body: {}",
        pat_success.text
    );
    let pat_worker4 = seed_worker(&pool, "p309-http-worker-4").await;
    let pat_body2 = fixture_schedule_body(&[pat_worker4], "upd-http-pat2");
    let pat_read_post = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        bearer_headers(&pat_read),
        Some(&pat_body2),
    )
    .await;
    pat_read_post.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_none_get = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates",
        bearer_headers(&pat_none),
        None,
    )
    .await;
    pat_none_get.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_read_get = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates",
        bearer_headers(&pat_read),
        None,
    )
    .await;
    assert_eq!(
        pat_read_get.status,
        StatusCode::OK,
        "body: {}",
        pat_read_get.text
    );
    assert_eq!(
        pat_read_get.body["items"].as_array().expect("items").len(),
        3
    );
    let pat_readonly_post = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        bearer_headers(&pat_readonly),
        Some(&pat_body2),
    )
    .await;
    pat_readonly_post.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Agent token denied on ops admin route (non-worker route policy).
    let agent_token = create_worker_agent_token(
        &pool,
        worker,
        owner,
        &[project],
        &["worker:register", "worker:update", "worker:execute"],
    )
    .await;
    let agent_get = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates",
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_get.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Single job read + unknown job 404 envelope.
    let job_get = send(
        &app,
        Method::GET,
        &format!("/api/v1/ops/updates/{job_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(job_get.status, StatusCode::OK, "body: {}", job_get.text);
    assert_eq!(job_get.body["job_id"], job_id.to_string());
    let missing = send(
        &app,
        Method::GET,
        &format!("/api/v1/ops/updates/{}", Uuid::now_v7()),
        owner_session.read_headers(),
        None,
    )
    .await;
    missing.assert_error(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        missing.body["error"]["request_id"],
        missing.header("x-request-id").expect("request id")
    );

    // Validation: unknown field -> 400, mismatched expected commit -> 422, expired manifest -> 422.
    let unknown_field = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        owner_session.mutation_headers(),
        Some(&json!({"worker_ids": [], "signed_manifest": {}, "extra": true})),
    )
    .await;
    unknown_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    let mismatch_app = TestApp::with_expected_commit(&db, Some(&"c".repeat(40)));
    let mismatch_session = login(&mismatch_app, "p309-http-owner@example.test").await;
    let fresh_worker = seed_worker(&pool, "p309-http-worker-5").await;
    let mismatch_body = fixture_schedule_body(&[fresh_worker], "upd-http-mismatch");
    let mismatch = send_json(
        &mismatch_app,
        Method::POST,
        "/api/v1/ops/updates",
        mismatch_session.mutation_headers(),
        Some(&mismatch_body),
    )
    .await;
    mismatch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        mismatch.body["error"]["details"]["issues"][0]["path"],
        "/signed_manifest/manifest/expected_commit"
    );

    let mut expired_body = fixture_schedule_body(&[worker2], "upd-http-expired");
    expired_body["signed_manifest"]["manifest"]["expires_at"] = json!("2000-01-01T00:00:00.000Z");
    let expired = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        owner_session.mutation_headers(),
        Some(&expired_body),
    )
    .await;
    expired.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let _ = member;
    let _ = worker2;
}

#[tokio::test]
async fn stale_build_endpoints_and_worker_update_state_flow() {
    let Some(db) = migrated_test_db_or_skip("p309_http_worker_update_flow").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p309-flow-owner@example.test", "owner").await;
    let member = seed_account(&pool, "p309-flow-member@example.test", "member").await;
    let project = seed_project(
        &pool,
        "p309-flow-project",
        owner,
        Some("https://git.example.invalid/org/repo.git"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p309-flow-worker").await;
    let owner_session = login(&app, "p309-flow-owner@example.test").await;
    let pat_read = create_pat(&pool, owner, &[], &["ops:read"], false, "ops read").await;

    // Stale-build read/refresh endpoints and auth.
    sqlx::query("UPDATE workers SET build_commit = 'unknown', version = 'unknown' WHERE id = $1")
        .bind(worker)
        .execute(&pool)
        .await
        .expect("mark stale");
    let refresh = send(
        &app,
        Method::POST,
        "/api/v1/ops/updates/stale-builds/refresh",
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(refresh.status, StatusCode::OK, "body: {}", refresh.text);
    assert_eq!(refresh.body["workers"][0]["stale_build"], true);
    assert_eq!(refresh.body["workers"][0]["design_render_allowed"], false);
    assert_eq!(refresh.body["expected_commit"], EXPECTED_COMMIT);
    let snapshot = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates/stale-builds",
        bearer_headers(&pat_read),
        None,
    )
    .await;
    assert_eq!(snapshot.status, StatusCode::OK, "body: {}", snapshot.text);
    assert_eq!(snapshot.body["workers"][0]["stale_build"], true);
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM audit_events WHERE action = 'worker.stale_build' \
             AND target_id = $1)",
        )
        .bind(worker)
        .fetch_one(&pool)
        .await
        .expect("audit")
    );
    let member_stale = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates/stale-builds",
        login(&app, "p309-flow-member@example.test")
            .await
            .read_headers(),
        None,
    )
    .await;
    member_stale.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Schedule update for the stale worker.
    let schedule_body = fixture_schedule_body(&[worker], "upd-flow-1");
    let scheduled = send_json(
        &app,
        Method::POST,
        "/api/v1/ops/updates",
        owner_session.mutation_headers(),
        Some(&schedule_body),
    )
    .await;
    assert_eq!(scheduled.status, StatusCode::OK, "body: {}", scheduled.text);
    let update_job_id = scheduled.body["jobs"][0]["job_id"]
        .as_str()
        .expect("job id")
        .to_owned();

    // Agent token scopes/binding/protocol enforcement on worker update routes.
    let token = create_worker_agent_token(
        &pool,
        worker,
        owner,
        &[project],
        &["worker:register", "worker:update", "worker:execute"],
    )
    .await;
    let claim_uri = "/api/v1/worker/update-jobs/claim";
    let claim_body = serde_json::to_value(WorkerUpdateClaimRequest {
        worker_id: p3_09_support::worker_id(worker),
    })
    .expect("claim body");
    let pat_on_worker = send_json(
        &app,
        Method::POST,
        claim_uri,
        bearer_headers(&create_pat(&pool, owner, &[], &["ops:admin"], false, "pat").await),
        Some(&claim_body),
    )
    .await;
    pat_on_worker.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let session_on_worker = send_json(
        &app,
        Method::POST,
        claim_uri,
        owner_session.mutation_headers(),
        Some(&claim_body),
    )
    .await;
    session_on_worker.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let wrong_protocol = send_json(
        &app,
        Method::POST,
        claim_uri,
        with_header(
            with_header(bearer_headers(&token), "x-atrium-protocol", "9"),
            "accept",
            "application/json",
        ),
        Some(&claim_body),
    )
    .await;
    wrong_protocol.assert_error(StatusCode::UPGRADE_REQUIRED, "protocol_unsupported");
    let other_worker = seed_worker(&pool, "p309-flow-other-worker").await;
    let mismatch_identity = send_json(
        &app,
        Method::POST,
        claim_uri,
        bearer_headers(&token),
        Some(&json!({"worker_id": other_worker.to_string()})),
    )
    .await;
    mismatch_identity.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let scope_worker = seed_worker(&pool, "p309-flow-scope-worker").await;
    let missing_scope_token = create_worker_agent_token(
        &pool,
        scope_worker,
        owner,
        &[project],
        &["worker:register", "worker:execute"],
    )
    .await;
    let missing_scope = send_json(
        &app,
        Method::POST,
        claim_uri,
        bearer_headers(&missing_scope_token),
        Some(&json!({"worker_id": scope_worker.to_string()})),
    )
    .await;
    missing_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Bound agent claims the signed update job.
    let claimed = send_json(
        &app,
        Method::POST,
        claim_uri,
        with_header(bearer_headers(&token), "x-atrium-protocol", "1"),
        Some(&claim_body),
    )
    .await;
    assert_eq!(claimed.status, StatusCode::OK, "body: {}", claimed.text);
    assert_eq!(claimed.body["job"]["job_id"], update_job_id);
    assert_eq!(
        claimed.body["job"]["signed_manifest"]["signing_key_id"],
        p3_09_support::FIXTURE_KEY_ID
    );
    assert_eq!(
        claimed.body["job"]["payload"]["expected_commit"],
        EXPECTED_COMMIT
    );
    assert_eq!(
        claimed.body["job"]["signed_manifest"]["manifest"]["worker"]["version"],
        TARGET_VERSION
    );

    // Typed state transitions + idempotent replay + invalid transition conflict.
    let state_uri = format!("/api/v1/worker/update-jobs/{update_job_id}/state");
    let state_body = |status: &str| {
        serde_json::to_value(WorkerUpdateStateReport {
            worker_id: p3_09_support::worker_id(worker),
            status: UpdateJobStatus::parse(status).expect("status"),
            installed_version: None,
            drained: None,
            restart_scheduled: None,
            error_code: None,
            error_message: None,
        })
        .expect("state body")
    };
    let role_headers = with_header(bearer_headers(&token), "x-atrium-protocol", "1");
    let verified = send_json(
        &app,
        Method::POST,
        &state_uri,
        role_headers.clone(),
        Some(&state_body("verified")),
    )
    .await;
    assert_eq!(verified.status, StatusCode::OK, "body: {}", verified.text);
    assert_eq!(verified.body["job"]["status"], "verified");
    let verified_replay = send_json(
        &app,
        Method::POST,
        &state_uri,
        role_headers.clone(),
        Some(&state_body("verified")),
    )
    .await;
    assert_eq!(
        verified_replay.status,
        StatusCode::OK,
        "body: {}",
        verified_replay.text
    );
    assert_eq!(
        verified_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let invalid = send_json(
        &app,
        Method::POST,
        &state_uri,
        role_headers.clone(),
        Some(&state_body("installed")),
    )
    .await;
    invalid.assert_error(StatusCode::CONFLICT, "conflict");
    let draining = send_json(
        &app,
        Method::POST,
        &state_uri,
        role_headers.clone(),
        Some(&state_body("draining")),
    )
    .await;
    assert_eq!(draining.status, StatusCode::OK, "body: {}", draining.text);
    let mut installed_body = state_body("installed");
    installed_body["installed_version"] = json!(TARGET_VERSION);
    installed_body["drained"] = json!(true);
    installed_body["restart_scheduled"] = json!(false);
    let installed = send_json(
        &app,
        Method::POST,
        &state_uri,
        role_headers.clone(),
        Some(&installed_body),
    )
    .await;
    assert_eq!(installed.status, StatusCode::OK, "body: {}", installed.text);
    assert_eq!(installed.body["job"]["status"], "installed");
    let mut restarted_body = state_body("restarted");
    restarted_body["installed_version"] = json!(TARGET_VERSION);
    restarted_body["drained"] = json!(true);
    restarted_body["restart_scheduled"] = json!(true);
    let restarted = send_json(
        &app,
        Method::POST,
        &state_uri,
        role_headers,
        Some(&restarted_body),
    )
    .await;
    assert_eq!(restarted.status, StatusCode::OK, "body: {}", restarted.text);
    assert_eq!(restarted.body["job"]["status"], "restarted");
    assert!(
        audit_exists(
            &pool,
            "worker.update_restarted",
            Uuid::parse_str(&update_job_id).expect("uuid")
        )
        .await
    );
    let _ = member;
}

#[tokio::test]
async fn checkout_sync_worker_endpoints_and_ops_listing() {
    let Some(db) = migrated_test_db_or_skip("p309_http_sync_flow").await else {
        return;
    };
    let app = TestApp::new(&db);
    let pool = app.pool.clone();
    let owner = seed_account(&pool, "p309-sync-owner@example.test", "owner").await;
    let project = seed_project(
        &pool,
        "p309-sync-project",
        owner,
        Some("https://git.example.invalid/org/repo.git"),
        "dev",
    )
    .await;
    let worker = seed_worker(&pool, "p309-sync-worker").await;
    let merge_commit = "e".repeat(40);
    let (task, run) = seed_done_run(&pool, project, &merge_commit).await;
    let now = OffsetDateTime::now_utc();
    let mut tx = pool.begin().await.expect("tx");
    let recorded = record_checkout_sync_after_merge_completion(
        &mut tx,
        &CompletionContext {
            queue_config: atrium_server::queue::QueueConfig::default(),
            command_id: Uuid::now_v7(),
            project_id: project,
            task_id: task,
            run_id: Some(run),
            kind: CommandKind::MergeRun,
            status: CommandCompletionStatus::Succeeded,
            attempt: 1,
            worker_id: None,
            idempotency_key: format!("merge_run:{run}"),
            stored_result: json!({"merged": true, "merge_commit": merge_commit}),
            recorded_at: now,
        },
    )
    .await
    .expect("record")
    .expect("job");
    tx.commit().await.expect("commit");
    let job_id = recorded.job.job_id.clone();
    assert_eq!(recorded.job.status, CheckoutSyncStatus::Queued);
    let _ = (
        CheckoutSyncService::new(pool.clone()),
        EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task),
            run_id: run,
            merge_commit: merge_commit.clone(),
            actor: QueueActor::User(owner),
            now,
        },
        RunId::from_uuid(run),
    );

    let token = create_worker_agent_token(
        &pool,
        worker,
        owner,
        &[project],
        &["worker:register", "worker:execute"],
    )
    .await;
    let role_headers = with_header(bearer_headers(&token), "x-atrium-protocol", "1");
    let claim_body = serde_json::to_value(WorkerCheckoutSyncClaimRequest {
        worker_id: p3_09_support::worker_id(worker),
        protected_integration_v1: false,
    })
    .expect("claim");
    let restrict = || async {
        sqlx::query(
            "INSERT INTO agent_token_teams(token_id,team_id)
            SELECT a.id,t.id FROM agent_tokens a JOIN teams t ON t.project_id=$2 AND t.is_default
            WHERE a.worker_id=$1",
        )
        .bind(worker)
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
    };
    let restore = || async {
        sqlx::query("DELETE FROM agent_token_teams t USING agent_tokens a WHERE a.id=t.token_id AND a.worker_id=$1")
            .bind(worker).execute(&pool).await.unwrap();
    };
    restrict().await;
    let skipped = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/checkout-sync/claim",
        role_headers.clone(),
        Some(&claim_body),
    )
    .await;
    assert_eq!(skipped.status, StatusCode::NO_CONTENT);
    restore().await;
    let claimed = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/checkout-sync/claim",
        role_headers.clone(),
        Some(&claim_body),
    )
    .await;
    assert_eq!(claimed.status, StatusCode::OK, "body: {}", claimed.text);
    assert_eq!(claimed.body["job"]["job_id"], job_id);
    assert_eq!(claimed.body["job"]["target_branch"], "dev");
    assert_eq!(claimed.body["job"]["target_commit"], merge_commit);
    let lease_id = claimed.body["job"]["lease_id"]
        .as_str()
        .expect("lease id")
        .to_owned();
    let lease_token = claimed.body["job"]["lease_token"]
        .as_str()
        .expect("lease token")
        .to_owned();
    assert_ne!(lease_token, "");

    // No second queued job -> 204.
    let none = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/checkout-sync/claim",
        role_headers.clone(),
        Some(&claim_body),
    )
    .await;
    assert_eq!(none.status, StatusCode::NO_CONTENT, "body: {}", none.text);

    // Result contract validation and success evidence.
    let result_uri = format!("/api/v1/worker/checkout-sync/{job_id}/result");
    let bad_head = send_json(
        &app,
        Method::POST,
        &result_uri,
        role_headers.clone(),
        Some(&json!({
            "worker_id": worker.to_string(),
            "lease_id": lease_id,
            "lease_token": lease_token,
            "status": "succeeded",
            "remote_head": "not-a-commit"
        })),
    )
    .await;
    bad_head.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let result_body = serde_json::to_value(WorkerCheckoutSyncResultRequest {
        worker_id: p3_09_support::worker_id(worker),
        lease_id: atrium_contracts::ids::LeaseId::parse(&lease_id).expect("lease id"),
        lease_token: lease_token.clone(),
        status: atrium_contracts::updates::CheckoutSyncResultStatus::Succeeded,
        remote_ref: Some("refs/heads/dev".to_owned()),
        remote_head: Some(merge_commit.clone()),
        integration_branch: None,
        local_merge_commit: None,
        remote_merge_commit: None,
        ancestry_verified: false,
        error_code: None,
        error_message: None,
        classification: None,
        retryable: false,
    })
    .expect("result body");
    restrict().await;
    let denied = send_json(
        &app,
        Method::POST,
        &result_uri,
        role_headers.clone(),
        Some(&result_body),
    )
    .await;
    assert_eq!(denied.status, StatusCode::NOT_FOUND);
    restore().await;
    let succeeded = send_json(
        &app,
        Method::POST,
        &result_uri,
        role_headers.clone(),
        Some(&result_body),
    )
    .await;
    assert_eq!(succeeded.status, StatusCode::OK, "body: {}", succeeded.text);
    assert_eq!(succeeded.body["status"], "succeeded");
    assert_eq!(succeeded.body["replayed"], false);
    assert_eq!(succeeded.body["job"]["remote_head"], merge_commit);
    let replay = send_json(
        &app,
        Method::POST,
        &result_uri,
        role_headers.clone(),
        Some(&result_body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "body: {}", replay.text);
    assert_eq!(replay.body["replayed"], true);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));

    sqlx::query("DELETE FROM agent_token_projects p USING agent_tokens a WHERE a.id=p.token_id AND a.worker_id=$1")
        .bind(worker).execute(&pool).await.unwrap();
    let removed = send_json(
        &app,
        Method::POST,
        &result_uri,
        role_headers.clone(),
        Some(&result_body),
    )
    .await;
    assert_eq!(removed.status, StatusCode::NOT_FOUND);
    assert!(!removed.text.contains(&merge_commit));

    // Token without worker:execute scope cannot claim sync jobs.
    let no_scope_worker = seed_worker(&pool, "p309-sync-scope-worker").await;
    let no_scope_token = create_worker_agent_token(
        &pool,
        no_scope_worker,
        owner,
        &[project],
        &["worker:register", "worker:update"],
    )
    .await;
    let denied = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/checkout-sync/claim",
        bearer_headers(&no_scope_token),
        Some(&json!({"worker_id": no_scope_worker.to_string()})),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Ops listing exposes persisted remote evidence; member forbidden.
    let owner_session = login(&app, "p309-sync-owner@example.test").await;
    let list = send(
        &app,
        Method::GET,
        "/api/v1/ops/updates/checkout-sync",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "body: {}", list.text);
    assert_eq!(list.body["items"][0]["status"], "succeeded");
    assert_eq!(list.body["items"][0]["remote_head"], merge_commit);
    assert_eq!(list.body["items"][0]["remote_ref"], "refs/heads/dev");
    let member = seed_account(&pool, "p309-sync-member@example.test", "member").await;
    let _ = member;
    let _ = fixture_signed_update("unused");
    let _ = EXPECTED_COMMIT;
    let _ = Value::Null;
}
