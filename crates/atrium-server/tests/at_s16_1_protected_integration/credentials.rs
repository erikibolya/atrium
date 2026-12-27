//! Worker authentication can precede a slow request body, row lock, PR
//! discovery or local audit write. Exercise those boundaries through HTTP.
use super::*;
use atrium_server::updates::sync_jobs::DEFAULT_SYNC_LEASE_TTL;
use axum::body::Body;
use support::db::{during_write, wait_for_row_waiter};
use time::Duration;
use tokio_stream::StreamExt;
use tower::ServiceExt;

async fn queued<'a>(app: &'a TestApp, gitea: &MockGitea) -> (WorkerHttp<'a>, Uuid, String) {
    let (project, owner, session) = push::setup(app, gitea).await;
    let configured = patch_project_settings(
        app,
        &session,
        project,
        protected_settings(&gitea.base_url, true),
    )
    .await;
    assert_eq!(configured.status, StatusCode::OK);
    let (task, run) = seed_verified_merge(
        &app.pool,
        project,
        "Publish",
        MERGE_A,
        Some(0),
        Some("approve"),
    )
    .await;
    let job = enqueue_sync(&app.pool, project, task, run, owner, MERGE_A).await;
    let worker = worker_http(app, &app.pool, project, owner).await;
    (worker, project, job)
}

async fn state(pool: &PgPool, job: &str) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_array(status, attempt, lease_id, worker_id, result,
          (SELECT count(*) FROM audit_events WHERE target_id=j.id))
         FROM checkout_sync_jobs j WHERE j.id=$1",
    )
    .bind(Uuid::parse_str(job).unwrap())
    .fetch_one(pool)
    .await
    .unwrap()
}

fn publication(gitea: &MockGitea, dispatch: &Value) -> Value {
    let branch = dispatch["integration_branch"].as_str().unwrap();
    gitea.set_branch_head(branch, MERGE_A);
    json!({
        "status":"awaiting_merge","remote_ref":format!("refs/heads/{branch}"),"remote_head":MERGE_A,
        "integration_branch":branch,"local_merge_commit":MERGE_A,
    })
}

// Axum polls this stream after the real token middleware has produced a principal.
async fn delayed_claim(
    worker: &WorkerHttp<'_>,
    edit: impl Future<Output = ()> + Send + 'static,
) -> StatusCode {
    let payload = json!({"worker_id": worker.worker_id,"protected_integration_v1":true});
    let stream = tokio_stream::once(edit).then(move |edit| {
        let body = payload.to_string();
        async move {
            edit.await;
            Ok::<_, std::io::Error>(body)
        }
    });
    let mut request = AxumRequest::builder()
        .method(Method::POST)
        .uri("/api/v1/worker/checkout-sync/claim")
        .header("content-type", "application/json")
        .body(Body::from_stream(stream))
        .unwrap();
    request.headers_mut().extend(bearer_headers(&worker.token));
    worker
        .app
        .router
        .clone()
        .oneshot(request)
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn claim_and_expiry_recovery_both_require_the_current_project_wide_grant() {
    let Some(db) = migrated_test_db_or_skip("checkout_grant").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), push::registry(), gitea_client());
    let (worker, project, job) = queued(&app, &gitea).await;
    let pool = app.pool.clone();
    let token: Uuid = sqlx::query_scalar("SELECT id FROM agent_tokens WHERE worker_id=$1")
        .bind(worker.worker_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let before = state(&pool, &job).await;
    let db_edit = pool.clone();
    let status = delayed_claim(&worker, async move {
        sqlx::query("DELETE FROM agent_token_projects WHERE token_id=$1 AND project_id=$2")
            .bind(token)
            .bind(project)
            .execute(&db_edit)
            .await
            .unwrap();
    })
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(state(&pool, &job).await, before);
    sqlx::query("INSERT INTO agent_token_projects(token_id,project_id) VALUES($1,$2)")
        .bind(token)
        .bind(project)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(worker.claim().await.unwrap()["attempt"], 1);
    app.clock.advance(DEFAULT_SYNC_LEASE_TTL);
    let leased = state(&pool, &job).await;
    let db_edit = pool.clone();
    let status = delayed_claim(&worker, async move {
        let edit = sqlx::query(
            "INSERT INTO agent_token_teams(token_id,team_id)
                 SELECT $1,id FROM teams WHERE project_id=$2 AND is_default",
        )
        .bind(token)
        .bind(project)
        .execute(&db_edit)
        .await
        .unwrap();
        assert_eq!(edit.rows_affected(), 1);
    })
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(state(&pool, &job).await, leased);
    let recovered = CheckoutSyncService::new(pool.clone())
        .recover_expired(app.clock.current())
        .await
        .unwrap();
    assert_eq!(recovered, [Uuid::parse_str(&job).unwrap()]);
    assert_eq!(
        audit_count(&pool, project, EVENT_SYNC_RETRY_SCHEDULED).await,
        1
    );
    assert_eq!(gitea.request_count(), 0);
}

#[tokio::test]
async fn a_delayed_claim_cannot_issue_an_expired_lease_or_outlive_the_request_token() {
    let Some(db) = migrated_test_db_or_skip("checkout_claim_clock").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), push::registry(), gitea_client());
    let (worker, _, job) = queued(&app, &gitea).await;
    let pool = &app.pool;
    let before = state(pool, &job).await;
    for ttl in [DEFAULT_SYNC_LEASE_TTL, Duration::seconds(1)] {
        if ttl < DEFAULT_SYNC_LEASE_TTL {
            sqlx::query("UPDATE agent_tokens SET expires_at=$2 WHERE worker_id=$1")
                .bind(worker.worker_id)
                .bind(app.clock.current() + ttl)
                .execute(pool)
                .await
                .unwrap();
        }
        let claim = during_write(pool, "audit_events", worker.claim(), async {
            app.clock.advance(ttl);
        })
        .await;
        assert!(claim.is_none(), "late claim issued a checkout lease");
        assert_eq!(state(pool, &job).await, before);
    }
}

#[tokio::test]
async fn a_busy_worker_project_grant_defers_claim_and_result_without_publishing() {
    let Some(db) = migrated_test_db_or_skip("checkout_busy_grant").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), push::registry(), gitea_client());
    let (worker, project, job) = queued(&app, &gitea).await;
    let pool = &app.pool;
    let lock = async || {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT token_id FROM agent_token_projects WHERE project_id=$1 FOR UPDATE")
            .bind(project)
            .fetch_one(tx.as_mut())
            .await
            .unwrap();
        tx
    };
    let before = state(pool, &job).await;
    let held = lock().await;
    let wait = std::time::Duration::from_secs(3);
    let claim = tokio::time::timeout(wait, worker.claim()).await;
    held.rollback().await.unwrap();
    assert!(claim.unwrap().is_none());
    assert_eq!(state(pool, &job).await, before);
    let dispatch = worker.claim().await.unwrap();
    let report = publication(&gitea, &dispatch);
    let leased = state(pool, &job).await;
    let held = lock().await;
    let result = tokio::time::timeout(wait, worker.submit(&job, &dispatch, report.clone())).await;
    held.rollback().await.unwrap();
    let busy = result.unwrap();
    busy.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(busy.body["error"]["retryable"], true);
    assert_eq!(state(pool, &job).await, leased);
    assert_eq!(gitea.request_count(), 0);
    let accepted = worker.submit(&job, &dispatch, report).await;
    assert_eq!(accepted.body["status"], "awaiting_merge");
    assert_eq!(gitea.create_calls(), 1);
    assert_eq!(gitea.merge_calls(), 1);
}

#[tokio::test]
async fn a_waiting_result_and_its_replay_reauthorize_the_token_used_at_http_entry() {
    let Some(db) = migrated_test_db_or_skip("checkout_waiting_grant").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), push::registry(), gitea_client());
    let (worker, project, job) = queued(&app, &gitea).await;
    let pool = &app.pool;
    let dispatch = worker.claim().await.unwrap();
    let report = publication(&gitea, &dispatch);
    for replay in [false, true] {
        let before = state(pool, &job).await;
        let requests = gitea.request_count();
        let mut gate = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM checkout_sync_jobs WHERE id=$1 FOR UPDATE")
            .bind(Uuid::parse_str(&job).unwrap())
            .fetch_one(gate.as_mut())
            .await
            .unwrap();
        let action = worker.submit(&job, &dispatch, report.clone());
        tokio::pin!(action);
        tokio::select! {
            _=&mut action => panic!("checkout result did not wait for the job"),
            ()=wait_for_row_waiter(&mut gate,"checkout after authorization")=>{}
        }
        if replay {
            let rotated =
                atrium_server::tokens::generate_token(atrium_server::tokens::TokenKind::Agent)
                    .unwrap();
            sqlx::query("UPDATE agent_tokens SET token_hash=$2 WHERE worker_id=$1")
                .bind(worker.worker_id)
                .bind(rotated.token_hash)
                .execute(gate.as_mut())
                .await
                .unwrap();
        } else {
            sqlx::query(
                "UPDATE agent_tokens SET scopes=ARRAY['worker:register'] WHERE worker_id=$1",
            )
            .bind(worker.worker_id)
            .execute(gate.as_mut())
            .await
            .unwrap();
        }
        gate.commit().await.unwrap();
        let denied = action.await;
        assert_eq!(denied.status, StatusCode::NOT_FOUND);
        assert!(!denied.text.contains(MERGE_A));
        assert!(denied.header("x-atrium-idempotent-replay").is_none());
        assert_eq!(state(pool, &job).await, before);
        assert_eq!(gitea.request_count(), requests);
        if !replay {
            sqlx::query("UPDATE agent_tokens SET scopes=ARRAY['worker:register','worker:execute'] WHERE worker_id=$1")
                .bind(worker.worker_id).execute(pool).await.unwrap();
            let accepted = worker.submit(&job, &dispatch, report.clone()).await;
            assert_eq!(accepted.body["status"], "awaiting_merge");
        }
    }
    assert_eq!(audit_count(pool, project, EVENT_PR_CREATED).await, 1);
    assert_eq!(gitea.create_calls(), 1);
}

#[tokio::test]
async fn expiry_during_discovery_or_pr_creation_stops_the_next_provider_call() {
    for (method, token_expiry, existing) in [
        (Method::GET, false, false),
        (Method::GET, true, true),
        (Method::POST, true, false),
    ] {
        let Some(db) = migrated_test_db_or_skip("checkout_pr_clock").await else {
            return;
        };
        let gitea = MockGitea::start().await;
        let app =
            TestApp::new_with_providers_and_gitea(&db, now(), push::registry(), gitea_client());
        let (worker, project, job) = queued(&app, &gitea).await;
        let pool = &app.pool;
        let dispatch = worker.claim().await.unwrap();
        let report = publication(&gitea, &dispatch);
        if existing {
            gitea.seed_existing_pull("unrelated", MERGE_B, "dev", false, None);
        }
        let expiry = if token_expiry {
            let end = now() + Duration::seconds(1);
            sqlx::query("UPDATE agent_tokens SET expires_at=$2 WHERE worker_id=$1")
                .bind(worker.worker_id)
                .bind(end)
                .execute(pool)
                .await
                .unwrap();
            end
        } else {
            now() + DEFAULT_SYNC_LEASE_TTL
        };
        let before = state(pool, &job).await;
        gitea.state.lock().unwrap().expire_at = Some((method.clone(), app.clock.clone(), expiry));
        let response = worker.submit(&job, &dispatch, report).await;
        if token_expiry {
            assert_eq!(response.status, StatusCode::NOT_FOUND);
        } else {
            response.assert_error(StatusCode::CONFLICT, "lease_lost");
        }
        assert_eq!(
            gitea.request_count(),
            if method == Method::GET { 1 } else { 2 }
        );
        assert_eq!(gitea.create_calls(), u32::from(method == Method::POST));
        assert_eq!(gitea.merge_calls(), 0);
        assert_eq!(state(pool, &job).await, before);
        assert_eq!(audit_count(pool, project, EVENT_PR_CREATED).await, 0);
    }
}

#[tokio::test]
async fn an_expired_result_cannot_commit_a_retry_after_waiting_for_the_audit() {
    let Some(db) = migrated_test_db_or_skip("checkout_late_retry").await else {
        return;
    };
    let gitea = MockGitea::start().await;
    let app = TestApp::new_with_providers_and_gitea(&db, now(), push::registry(), gitea_client());
    let (worker, project, job) = queued(&app, &gitea).await;
    let dispatch = worker.claim().await.unwrap();
    let before = state(&app.pool, &job).await;
    let report = json!({"status":"failed","error_code":"network","retryable":true});
    let late = during_write(
        &app.pool,
        "audit_events",
        worker.submit(&job, &dispatch, report),
        async {
            app.clock.advance(DEFAULT_SYNC_LEASE_TTL);
        },
    )
    .await;
    late.assert_error(StatusCode::CONFLICT, "lease_lost");
    assert_eq!(state(&app.pool, &job).await, before);
    assert_eq!(
        audit_count(&app.pool, project, EVENT_SYNC_RETRY_SCHEDULED).await,
        0
    );
    assert_eq!(gitea.request_count(), 0);
}
