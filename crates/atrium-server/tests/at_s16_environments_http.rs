//! AT-S16 Environment Management real-PostgreSQL + HTTP integration tests.
//!
//! Uses real PostgreSQL migrations (including `0057_environments.sql`,
//! `0058_environment_production_approvals.sql` and `0059_environment_pending_alpha_deployments.sql`)
//! and the isolated fake/Gitea-fixture provider adapters injected explicitly for tests. No live
//! deployments, no network calls and no real secrets are used.
//! Tests skip cleanly when no database URL is configured.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

#[path = "at_s16_environments_http/alpha.rs"]
mod alpha;
#[path = "at_s16_environments_http/delivery.rs"]
mod delivery;
#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "at_s16_environments_http/selection.rs"]
mod selection;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::updates::{CheckoutSyncResultStatus, CheckoutSyncStatus};
use atrium_core::environments::{
    DeploymentSourceType as CoreDeploymentSourceType, deployment_idempotency_key,
};
use atrium_server::environments::{
    EnvironmentProviderRegistry, GenericWebhookProvider, GiteaActionsProvider, HttpRequestTemplate,
    MapSecretResolver, ProviderError, ProviderFuture, ProviderHttpResponse, ProviderHttpTransport,
    provider_secret_binding_requirements,
};
use atrium_server::queue::{CommandCompletionStatus, CommandKind, CompletionContext, QueueActor};
use atrium_server::updates::UpdatesCompletionHook;
use atrium_server::updates::sync_jobs::{
    CheckoutSyncService, ClaimCheckoutSyncRequest, CompleteCheckoutSyncInput, EVENT_SYNC_FAILED,
    EnqueueCheckoutSyncRequest, record_checkout_sync_after_merge_completion,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, login, seed_account,
    seed_project, send, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const MERGE_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MERGE_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const MERGE_C: &str = "cccccccccccccccccccccccccccccccccccccccc";
const MERGE_D: &str = "dddddddddddddddddddddddddddddddddddddddd";

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp")
}

async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    p7_03_support::seed_worker_at(pool, key, now(), &["run_task"]).await
}

#[allow(clippy::too_many_arguments)]
async fn seed_done_task_with_merge_evidence(
    pool: &PgPool,
    project_id: Uuid,
    title: &str,
    status: &str,
    merge_commit: Option<&str>,
    run_status: &str,
    verify_exit_code: Option<i32>,
    review_verdict: Option<&str>,
) -> Uuid {
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status, priority, attempts_used, \
         infra_attempts, max_attempts, max_infra_attempts) \
         VALUES ($1, $2, $3, 'implementation', $4, 10, 1, 0, 3, 5)",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(title)
    .bind(status)
    .execute(pool)
    .await
    .expect("insert task");
    if let Some(commit) = merge_commit {
        let previous_merge: Option<String> = sqlx::query_scalar(
            "SELECT lower(btrim(r.merge_commit)) FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE t.project_id = $1 AND r.merge_commit IS NOT NULL \
             ORDER BY r.created_at DESC, r.id DESC LIMIT 1",
        )
        .bind(project_id)
        .fetch_optional(pool)
        .await
        .expect("select previous merge");
        let base_commit = previous_merge.unwrap_or_else(|| "0".repeat(40));
        let head_commit = commit.trim().to_ascii_lowercase();
        let run_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO runs (id, task_id, attempt_number, status, merge_commit, base_commit, \
             head_commit, verify_command, verify_exit_code) \
             VALUES ($1, $2, 1, $3, $4, $5, $6, $7, $8)",
        )
        .bind(run_id)
        .bind(task_id)
        .bind(run_status)
        .bind(commit)
        .bind(base_commit)
        .bind(head_commit)
        .bind(verify_exit_code.map(|_| "cargo test".to_owned()))
        .bind(verify_exit_code)
        .execute(pool)
        .await
        .expect("insert run");
        if let Some(verdict) = review_verdict {
            sqlx::query(
                "INSERT INTO review_decisions \
                    (id, run_id, task_id, source, verdict, feedback, findings, policy_snapshot) \
                 VALUES ($1, $2, $3, 'reviewer_agent', $4, 'verified', '[]'::jsonb, '{}'::jsonb)",
            )
            .bind(Uuid::now_v7())
            .bind(run_id)
            .bind(task_id)
            .bind(verdict)
            .execute(pool)
            .await
            .expect("insert review decision");
        }
    }
    task_id
}

async fn seed_done_task_with_merge(
    pool: &PgPool,
    project_id: Uuid,
    title: &str,
    status: &str,
    merge_commit: Option<&str>,
) -> Uuid {
    seed_done_task_with_merge_evidence(
        pool,
        project_id,
        title,
        status,
        merge_commit,
        "succeeded",
        Some(0),
        Some("approve"),
    )
    .await
}

async fn seed_secret_binding(
    pool: &PgPool,
    project_id: Uuid,
    authorized_by: Uuid,
    provider: &str,
    secret_ref: &str,
    destination: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO environment_secret_bindings \
            (id, project_id, provider, secret_ref, destination, authorized_by) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (project_id, provider, secret_ref, destination) DO NOTHING",
    )
    .bind(id)
    .bind(project_id)
    .bind(provider)
    .bind(secret_ref)
    .bind(destination)
    .bind(authorized_by)
    .execute(pool)
    .await
    .expect("insert secret binding");
    id
}

/// Simulates an owner authorizing every destination required by a provider config so existing
/// environment tests that focus on other guards still have valid secret bindings.
async fn authorize_provider_config_bindings(
    pool: &PgPool,
    project_id: Uuid,
    owner: Uuid,
    config: &Value,
) {
    let requirements =
        provider_secret_binding_requirements(config).expect("provider secret requirements");
    for requirement in requirements {
        seed_secret_binding(
            pool,
            project_id,
            owner,
            &requirement.provider,
            &requirement.secret_ref,
            &requirement.destination,
        )
        .await;
    }
}

async fn seed_merged_task_with_history(
    pool: &PgPool,
    project_id: Uuid,
    title: &str,
    merge_commit: &str,
    base_commit: Option<&str>,
    head_commit: Option<&str>,
    finished_at: OffsetDateTime,
) -> Uuid {
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status, priority, attempts_used, \
         infra_attempts, max_attempts, max_infra_attempts) \
         VALUES ($1, $2, $3, 'implementation', 'done', 10, 1, 0, 3, 5)",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(title)
    .execute(pool)
    .await
    .expect("insert task");
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, merge_commit, base_commit, \
         head_commit, verify_command, verify_exit_code, finished_at) \
         VALUES ($1, $2, 1, 'succeeded', $3, $4, $5, 'cargo test', 0, $6)",
    )
    .bind(run_id)
    .bind(task_id)
    .bind(merge_commit)
    .bind(base_commit)
    .bind(head_commit)
    .bind(finished_at)
    .execute(pool)
    .await
    .expect("insert run");
    sqlx::query(
        "INSERT INTO review_decisions \
            (id, run_id, task_id, source, verdict, feedback, findings, policy_snapshot) \
         VALUES ($1, $2, $3, 'reviewer_agent', 'approve', 'verified', '[]'::jsonb, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(run_id)
    .bind(task_id)
    .execute(pool)
    .await
    .expect("insert review decision");
    task_id
}

async fn set_repository_url(pool: &PgPool, project_id: Uuid, url: Option<&str>) {
    sqlx::query("UPDATE projects SET repository_url = $2 WHERE id = $1")
        .bind(project_id)
        .bind(url)
        .execute(pool)
        .await
        .expect("update repo url");
}

async fn create_env(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    body: Value,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/environments"),
        headers,
        Some(&body),
    )
    .await
}

fn env_id(response: &p7_03_support::TestResponse) -> String {
    response.body["id"]
        .as_str()
        .expect("environment id")
        .to_owned()
}

fn deployment_id(response: &p7_03_support::TestResponse) -> String {
    response.body["id"]
        .as_str()
        .expect("deployment id")
        .to_owned()
}

async fn trigger(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    environment_id: &str,
    body: Value,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/environments/{environment_id}/deployments"),
        headers,
        Some(&body),
    )
    .await
}

async fn refresh(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    environment_id: &str,
    deployment_id: &str,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project_id}/environments/{environment_id}/deployments/{deployment_id}/refresh"
        ),
        headers,
        None,
    )
    .await
}

async fn rollback(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    environment_id: &str,
    body: Value,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/environments/{environment_id}/rollback"),
        headers,
        Some(&body),
    )
    .await
}

async fn promote_beta_candidate(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    environment_id: &str,
    candidate_id: &str,
    body: Value,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project_id}/environments/{environment_id}/candidates/{candidate_id}/promote"
        ),
        headers,
        Some(&body),
    )
    .await
}

async fn cancel_deployment(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    environment_id: &str,
    deployment_id: &str,
    reason: &str,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project_id}/environments/{environment_id}/deployments/{deployment_id}/cancel"
        ),
        headers,
        Some(&json!({ "reason": reason })),
    )
    .await
}

async fn environment_revision(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    environment_id: &str,
) -> u64 {
    let response = send(
        app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/environments/{environment_id}"),
        headers,
        None,
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["revision"].as_u64().expect("revision")
}

async fn patch_provider_outcome(
    app: &TestApp,
    headers: HeaderMap,
    project_id: Uuid,
    environment_id: &str,
    outcome: &str,
) -> p7_03_support::TestResponse {
    let revision = environment_revision(app, headers.clone(), project_id, environment_id).await;
    send_json(
        app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/environments/{environment_id}"),
        headers,
        Some(&json!({
            "provider_config": { "provider": "fake", "fake_outcome": outcome },
            "expected_revision": revision
        })),
    )
    .await
}

async fn current_deployment_pointer(pool: &PgPool, environment_id: &str) -> Option<Uuid> {
    sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
        .bind(Uuid::parse_str(environment_id).expect("environment uuid"))
        .fetch_one(pool)
        .await
        .expect("current deployment pointer")
}

async fn provider_dispatch_count(pool: &PgPool, environment_id: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(environment_id).expect("environment uuid"))
    .fetch_one(pool)
    .await
    .expect("provider dispatch count")
}

async fn deployment_count(pool: &PgPool, environment_id: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE environment_id = $1")
        .bind(Uuid::parse_str(environment_id).expect("environment uuid"))
        .fetch_one(pool)
        .await
        .expect("deployment count")
}

type FixtureResult = Result<ProviderHttpResponse, atrium_server::environments::ProviderError>;

#[derive(Default)]
struct FixtureTransport {
    responses: Mutex<VecDeque<FixtureResult>>,
    requests: Mutex<Vec<HttpRequestTemplate>>,
}

impl FixtureTransport {
    fn with_responses(responses: Vec<ProviderHttpResponse>) -> Self {
        Self {
            responses: Mutex::new(responses.into_iter().map(Ok).collect()),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn request_count(&self) -> usize {
        self.requests.lock().expect("lock").len()
    }

    fn recorded_requests(&self) -> Vec<HttpRequestTemplate> {
        self.requests.lock().expect("lock").clone()
    }

    fn push_responses(&self, responses: Vec<ProviderHttpResponse>) {
        self.responses
            .lock()
            .expect("lock")
            .extend(responses.into_iter().map(Ok));
    }

    fn push_error(&self, error: atrium_server::environments::ProviderError) {
        self.responses.lock().expect("lock").push_back(Err(error));
    }
}

impl ProviderHttpTransport for FixtureTransport {
    fn send<'a>(
        &'a self,
        request: &'a HttpRequestTemplate,
    ) -> ProviderFuture<'a, ProviderHttpResponse> {
        Box::pin(async move {
            self.requests.lock().expect("lock").push(request.clone());
            self.responses
                .lock()
                .expect("lock")
                .pop_front()
                .unwrap_or(Err(atrium_server::environments::ProviderError::Unavailable))
        })
    }
}

fn fixture_response(body: Value) -> ProviderHttpResponse {
    ProviderHttpResponse {
        status: 200,
        body,
        location: None,
    }
}

async fn complete_checkout_sync_for_merge_input(
    pool: &PgPool,
    service: &CheckoutSyncService,
    worker: Uuid,
    owner: Uuid,
    project: Uuid,
    task_id: Uuid,
    merge_commit: &str,
) -> CompleteCheckoutSyncInput {
    let run_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM runs WHERE task_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("run id");
    let job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task_id),
            run_id,
            merge_commit: merge_commit.to_owned(),
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue")
        .job;
    let claimed = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: now(),
        })
        .await
        .expect("claim")
        .expect("job");
    let input = CompleteCheckoutSyncInput {
        job_id: Uuid::parse_str(&job.job_id).expect("job uuid"),
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        status: CheckoutSyncResultStatus::Succeeded,
        remote_ref: Some("refs/heads/dev".to_owned()),
        remote_head: Some(merge_commit.to_owned()),
        error_code: None,
        error_message: None,
        classification: None,
        retryable: false,
        now: now(),
    };
    let completed = service.complete(&input).await.expect("complete");
    assert_eq!(completed.job.status, CheckoutSyncStatus::Succeeded);
    input
}

async fn complete_checkout_sync_for_merge(
    pool: &PgPool,
    service: &CheckoutSyncService,
    worker: Uuid,
    owner: Uuid,
    project: Uuid,
    task_id: Uuid,
    merge_commit: &str,
) {
    let _ = complete_checkout_sync_for_merge_input(
        pool,
        service,
        worker,
        owner,
        project,
        task_id,
        merge_commit,
    )
    .await;
}

#[tokio::test]
async fn environment_crud_rbac_provider_confirmation_idempotency_cancel_and_audit() {
    let Some(db) = migrated_test_db_or_skip("at_s16_env_crud_rbac").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-owner@example.test", "owner").await;
    let manager = seed_account(pool, "ats16-manager@example.test", "member").await;
    let member = seed_account(pool, "ats16-member@example.test", "member").await;
    let viewer = seed_account(pool, "ats16-viewer@example.test", "member").await;
    let project = seed_project(pool, "ats16-env", "AT-S16 Env", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    add_membership(pool, project, member, "member", owner).await;
    add_membership(pool, project, viewer, "viewer", owner).await;
    let owner_session = login(&app, "ats16-owner@example.test").await;
    let manager_session = login(&app, "ats16-manager@example.test").await;
    let member_session = login(&app, "ats16-member@example.test").await;
    let viewer_session = login(&app, "ats16-viewer@example.test").await;

    // Viewer can read an empty list but cannot create/manage environments.
    let empty = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.text);
    assert_eq!(empty.body["items"].as_array().expect("items").len(), 0);

    let alpha_body = json!({
        "name": "Alpha",
        "slug": "alpha",
        "kind": "alpha",
        "url": "https://alpha.example.invalid",
        "target_branch": "dev",
        "deploy_policy": "auto",
        "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
    });
    let viewer_create = create_env(
        &app,
        viewer_session.mutation_headers(),
        project,
        alpha_body.clone(),
    )
    .await;
    viewer_create.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let member_create = create_env(
        &app,
        member_session.mutation_headers(),
        project,
        alpha_body.clone(),
    )
    .await;
    member_create.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let secret_create = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Bad",
            "slug": "bad",
            "kind": "custom",
            "provider_config": {"provider": "fake", "token": "TEST_RAW_SECRET_VALUE"}
        }),
    )
    .await;
    secret_create.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let protected_branch = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({"name": "Bad", "slug": "bad-main", "kind": "custom", "target_branch": "main"}),
    )
    .await;
    protected_branch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let prod_auto = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({"name": "Prod", "slug": "prod-auto", "kind": "production", "deploy_policy": "auto"}),
    )
    .await;
    prod_auto.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let alpha_create = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        alpha_body,
    )
    .await;
    assert_eq!(alpha_create.status, StatusCode::OK, "{}", alpha_create.text);
    let alpha_id = env_id(&alpha_create);
    assert_eq!(alpha_create.body["kind"], "alpha");
    assert_eq!(alpha_create.body["status"], "active");
    assert_eq!(alpha_create.body["revision"], 1);

    let beta_create = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({"name": "Beta", "slug": "beta", "kind": "beta", "deploy_policy": "manual", "provider_config": {"provider": "fake"}}),
    )
    .await;
    assert_eq!(beta_create.status, StatusCode::OK, "{}", beta_create.text);
    let beta_id = env_id(&beta_create);

    let production_create = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "url": "https://app.example.invalid",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(
        production_create.status,
        StatusCode::OK,
        "{}",
        production_create.text
    );
    let production_id = env_id(&production_create);
    assert_eq!(production_create.body["protected"], true);
    assert_eq!(production_create.body["deploy_policy"], "approval");

    // Member can trigger non-production deployments; viewer cannot.
    let trigger_body = json!({
        "source_type": "commit",
        "commit_sha": MERGE_A,
        "version_tag": "v1.0.0"
    });
    let viewer_deploy = trigger(
        &app,
        viewer_session.mutation_headers(),
        project,
        &alpha_id,
        trigger_body.clone(),
    )
    .await;
    viewer_deploy.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let deploy = trigger(
        &app,
        member_session.mutation_headers(),
        project,
        &alpha_id,
        trigger_body.clone(),
    )
    .await;
    assert_eq!(deploy.status, StatusCode::OK, "{}", deploy.text);
    let deployment = deployment_id(&deploy);
    assert_eq!(deploy.body["status"], "building");
    assert_eq!(deploy.body["source_type"], "commit");
    assert_eq!(deploy.body["commit_sha"], MERGE_A);
    assert_eq!(
        deploy.body["requested_by"],
        member_session.account_id.to_string()
    );

    // Same request replays idempotently without dispatching a second deployment.
    let replay = trigger(
        &app,
        member_session.mutation_headers(),
        project,
        &alpha_id,
        trigger_body.clone(),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(deployment_id(&replay), deployment);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&alpha_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(count, 1);

    // Concurrent second deployment on the same environment is rejected.
    let concurrent = trigger(
        &app,
        member_session.mutation_headers(),
        project,
        &alpha_id,
        json!({"source_type": "commit", "commit_sha": MERGE_B}),
    )
    .await;
    concurrent.assert_error(StatusCode::CONFLICT, "conflict");

    // Provider confirmation transitions building -> deploying -> succeeded with exact commit.
    let confirmed = refresh(
        &app,
        member_session.mutation_headers(),
        project,
        &alpha_id,
        &deployment,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_commit_sha"], MERGE_A);
    assert_eq!(confirmed.body["confirmed_version_tag"], "v1.0.0");
    let env_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{alpha_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(env_after.status, StatusCode::OK, "{}", env_after.text);
    assert_eq!(env_after.body["current_deployment_id"], deployment);

    // Provider mismatch never becomes succeeded.
    let mismatch_env = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Mismatch",
            "slug": "mismatch",
            "kind": "custom",
            "provider_config": {"provider": "fake", "fake_outcome": "mismatch"}
        }),
    )
    .await;
    assert_eq!(mismatch_env.status, StatusCode::OK, "{}", mismatch_env.text);
    let mismatch_id = env_id(&mismatch_env);
    let mismatch_deploy = trigger(
        &app,
        member_session.mutation_headers(),
        project,
        &mismatch_id,
        json!({"source_type": "commit", "commit_sha": MERGE_B}),
    )
    .await;
    assert_eq!(
        mismatch_deploy.status,
        StatusCode::OK,
        "{}",
        mismatch_deploy.text
    );
    let mismatch_dep = deployment_id(&mismatch_deploy);
    let mismatch_refresh = refresh(
        &app,
        member_session.mutation_headers(),
        project,
        &mismatch_id,
        &mismatch_dep,
    )
    .await;
    assert_eq!(
        mismatch_refresh.status,
        StatusCode::OK,
        "{}",
        mismatch_refresh.text
    );
    assert_eq!(mismatch_refresh.body["status"], "failed");
    assert_eq!(
        mismatch_refresh.body["error"],
        "commit_confirmation_mismatch"
    );
    assert_eq!(mismatch_refresh.body["confirmed_commit_sha"], Value::Null);

    // Pending deployment can be cancelled and never transitions to succeeded afterwards.
    let pending_env = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Pending",
            "slug": "pending",
            "kind": "custom",
            "provider_config": {"provider": "fake", "fake_outcome": "pending"}
        }),
    )
    .await;
    assert_eq!(pending_env.status, StatusCode::OK, "{}", pending_env.text);
    let pending_id = env_id(&pending_env);
    let pending_deploy = trigger(
        &app,
        member_session.mutation_headers(),
        project,
        &pending_id,
        json!({"source_type": "commit", "commit_sha": MERGE_C}),
    )
    .await;
    let pending_dep = deployment_id(&pending_deploy);
    let cancelled = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{pending_id}/deployments/{pending_dep}/cancel"
        ),
        member_session.mutation_headers(),
        Some(&json!({"reason": "No longer needed"})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["status"], "cancelled");
    let after_cancel = refresh(
        &app,
        member_session.mutation_headers(),
        project,
        &pending_id,
        &pending_dep,
    )
    .await;
    assert_eq!(after_cancel.body["status"], "cancelled");

    // Update requires matching revision and increments revision.
    let stale_update = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "Beta 2", "expected_revision": 99})),
    )
    .await;
    stale_update.assert_error(StatusCode::CONFLICT, "revision_conflict");
    let updated = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        manager_session.mutation_headers(),
        Some(&json!({"name": "Beta Stage", "expected_revision": 1})),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    assert_eq!(updated.body["revision"], 2);
    assert_eq!(updated.body["name"], "Beta Stage");

    // Production endpoint rejects direct triggers; managers can delete inactive environments.
    let prod_direct = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &production_id,
        json!({"source_type": "tag", "source_ref": "v1", "commit_sha": MERGE_A}),
    )
    .await;
    prod_direct.assert_error(StatusCode::CONFLICT, "conflict");
    let deleted_history = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/environments/{pending_id}?expected_revision=1"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    deleted_history.assert_error(StatusCode::CONFLICT, "conflict");
    let disposable = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Disposable",
            "slug": "disposable",
            "kind": "custom",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(disposable.status, StatusCode::OK, "{}", disposable.text);
    let disposable_id = env_id(&disposable);
    let deleted = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}/environments/{disposable_id}?expected_revision=1"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);

    // PAT scopes and agent token restrictions.
    let (read_pat, _) = create_pat(
        pool,
        viewer,
        &[project],
        &["environment:read"],
        true,
        "env-read",
    )
    .await;
    let pat_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments"),
        bearer_headers(&read_pat),
        None,
    )
    .await;
    assert_eq!(pat_list.status, StatusCode::OK, "{}", pat_list.text);
    let (deploy_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["environment:deploy"],
        false,
        "env-deploy",
    )
    .await;
    let pat_deploy = trigger(
        &app,
        bearer_headers(&deploy_pat),
        project,
        &alpha_id,
        json!({"source_type": "commit", "commit_sha": MERGE_C}),
    )
    .await;
    assert_eq!(pat_deploy.status, StatusCode::OK, "{}", pat_deploy.text);
    let (readonly_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["environment:deploy"],
        true,
        "env-readonly",
    )
    .await;
    let readonly_denied = trigger(
        &app,
        bearer_headers(&readonly_pat),
        project,
        &alpha_id,
        json!({"source_type": "commit", "commit_sha": MERGE_B}),
    )
    .await;
    readonly_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let (agent_token, _) =
        create_agent_token(pool, owner, &[project], &["worker:claim"], None).await;
    let agent_denied = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments"),
        bearer_headers(&agent_token),
        None,
    )
    .await;
    agent_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Audit trail includes every mutation and never contains raw secret values.
    let audit_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE project_id = $1 ORDER BY created_at, id",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .unwrap();
    for action in [
        "environment.created",
        "environment.updated",
        "environment.deleted",
        "environment.deployment_requested",
        "environment.deployment_status_changed",
    ] {
        assert!(
            audit_actions.iter().any(|item| item == action),
            "missing audit action {action}"
        );
    }
    let audit_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!audit_text.contains("TEST_RAW_SECRET_VALUE"));
    let event_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!event_text.contains("TEST_RAW_SECRET_VALUE"));
    let deployment_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(snapshot::text || provider_handle::text || COALESCE(error, ''), ' '), '') \
         FROM environment_deployments WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!deployment_text.contains("TEST_RAW_SECRET_VALUE"));

    // Environment routes stay project-scoped even for a manager who belongs to both projects.
    let other_project = seed_project(pool, "ats16-other", "AT-S16 Other", owner).await;
    add_membership(pool, other_project, manager, "manager", owner).await;
    let cross_read = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{other_project}/environments/{alpha_id}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    cross_read.assert_error(StatusCode::NOT_FOUND, "not_found");
    let cross_trigger = trigger(
        &app,
        manager_session.mutation_headers(),
        other_project,
        &alpha_id,
        json!({"source_type": "commit", "commit_sha": MERGE_C}),
    )
    .await;
    cross_trigger.assert_error(StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn beta_candidate_production_approval_only_and_rollback() {
    let Some(db) = migrated_test_db_or_skip("at_s16_beta_prod_rollback").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-owner2@example.test", "owner").await;
    let manager = seed_account(pool, "ats16-manager2@example.test", "member").await;
    let member = seed_account(pool, "ats16-member2@example.test", "member").await;
    let project = seed_project(pool, "ats16-release", "AT-S16 Release", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    add_membership(pool, project, member, "member", owner).await;
    let owner_session = login(&app, "ats16-owner2@example.test").await;
    let manager_session = login(&app, "ats16-manager2@example.test").await;
    let member_session = login(&app, "ats16-member2@example.test").await;

    let beta_resp = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({"name": "Beta", "slug": "beta", "kind": "beta", "deploy_policy": "manual", "provider_config": {"provider": "fake"}}),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);

    let task_a = seed_done_task_with_merge(pool, project, "Task A", "done", Some(MERGE_A)).await;
    let task_b = seed_done_task_with_merge(pool, project, "Task B", "done", Some(MERGE_B)).await;
    let task_open = seed_done_task_with_merge(pool, project, "Task open", "ready", None).await;

    // Non-done task, failed tests and conflicts are rejected before freezing.
    let open_candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        member_session.mutation_headers(),
        Some(&json!({
            "name": "Bad",
            "task_ids": [task_open.to_string()],
            "tests_passed": true,
            "test_summary": "tests"
        })),
    )
    .await;
    open_candidate.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let failed_tests = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        member_session.mutation_headers(),
        Some(&json!({
            "name": "Bad tests",
            "task_ids": [task_a.to_string()],
            "tests_passed": false,
            "test_summary": "none"
        })),
    )
    .await;
    failed_tests.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let conflict_candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        member_session.mutation_headers(),
        Some(&json!({
            "name": "Conflict",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "tests",
            "conflicts": ["merge conflict"]
        })),
    )
    .await;
    conflict_candidate.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Member can freeze a candidate; frozen manifest is immutable and idempotent.
    let candidate_body = json!({
        "name": "Beta 1",
        "task_ids": [task_b.to_string(), task_a.to_string()],
        "tests_passed": true,
        "test_summary": "cargo test: 42 passed",
        "environment_id": beta_id
    });
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        member_session.mutation_headers(),
        Some(&candidate_body),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"]
        .as_str()
        .expect("candidate id")
        .to_owned();
    assert_eq!(candidate.body["status"], "frozen");
    assert_eq!(
        candidate.body["manifest"]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let candidate_head = candidate.body["manifest"]["head_commit"]
        .as_str()
        .expect("composed candidate head")
        .to_owned();
    assert_eq!(candidate_head.len(), 40);
    assert_ne!(candidate_head, MERGE_B);
    assert!(
        candidate.body["manifest"]["tree_sha"]
            .as_str()
            .is_some_and(|value| value.len() == 40)
    );
    assert!(
        candidate.body["manifest"]["artifact_digest"]
            .as_str()
            .is_some_and(|value| value.starts_with("sha256:"))
    );
    assert_eq!(candidate.body["digest"].as_str().unwrap().len(), 64);
    let candidate_replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        member_session.mutation_headers(),
        Some(&candidate_body),
    )
    .await;
    assert_eq!(candidate_replay.body["id"], candidate_id);
    assert_eq!(
        candidate_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );

    // A candidate scoped to one beta environment cannot be triggered into another beta lane.
    let beta2_resp = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({"name": "Beta 2", "slug": "beta-2", "kind": "beta", "deploy_policy": "manual", "provider_config": {"provider": "fake"}}),
    )
    .await;
    assert_eq!(beta2_resp.status, StatusCode::OK, "{}", beta2_resp.text);
    let beta2_id = env_id(&beta2_resp);
    let cross_beta = trigger(
        &app,
        member_session.mutation_headers(),
        project,
        &beta2_id,
        json!({
            "source_type": "candidate",
            "candidate_id": candidate_id,
            "commit_sha": candidate_head,
            "version_tag": "beta-cross"
        }),
    )
    .await;
    cross_beta.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Promote candidate to beta and confirm provider status.
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        member_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-1"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep_1 = deployment_id(&promoted);
    assert_eq!(promoted.body["status"], "building");
    assert_eq!(promoted.body["commit_sha"], candidate_head);
    assert_eq!(
        promoted.body["snapshot"]["candidate_identity"]["composed_commit_sha"],
        candidate_head
    );
    let beta_confirmed = refresh(
        &app,
        member_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_1,
    )
    .await;
    assert_eq!(
        beta_confirmed.status,
        StatusCode::OK,
        "{}",
        beta_confirmed.text
    );
    assert_eq!(beta_confirmed.body["status"], "succeeded");
    assert_eq!(beta_confirmed.body["confirmed_version_tag"], "beta-1");

    // A newer beta snapshot becomes latest stable; older snapshot cannot be promoted directly.
    let candidate2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        member_session.mutation_headers(),
        Some(&json!({
            "name": "Beta 2",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: 50 passed",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate2.status, StatusCode::OK, "{}", candidate2.text);
    let candidate2_head = candidate2.body["manifest"]["head_commit"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(candidate2_head, MERGE_A);
    let candidate2_id = candidate2.body["id"].as_str().unwrap().to_owned();
    let promoted2 = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate2_id}/promote"
        ),
        member_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-2"})),
    )
    .await;
    assert_eq!(promoted2.status, StatusCode::OK, "{}", promoted2.text);
    let beta_dep_2 = deployment_id(&promoted2);
    let beta_confirmed_2 = refresh(
        &app,
        member_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_2,
    )
    .await;
    assert_eq!(beta_confirmed_2.body["status"], "succeeded");
    assert_eq!(beta_confirmed_2.body["confirmed_version_tag"], "beta-2");

    // Production target projection exposes latest stable beta and requires approval.
    let target = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-target"),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(target.status, StatusCode::OK, "{}", target.text);
    assert_eq!(target.body["latest_stable_beta"]["id"], beta_dep_2);
    assert_eq!(target.body["requires_approval"], true);

    // Production approval is human-session-only: even a manager's PAT with
    // environment:approve is denied, and so is production rollback through a PAT.
    let (approve_pat, _) = create_pat(
        pool,
        manager,
        &[project],
        &["environment:approve", "environment:deploy"],
        false,
        "env-approve",
    )
    .await;
    let pat_prod = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        bearer_headers(&approve_pat),
        Some(&json!({
            "beta_deployment_id": beta_dep_2,
            "reason": "PAT must not approve",
            "confirmed": true
        })),
    )
    .await;
    pat_prod.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Member cannot approve production; manager can only approve the latest stable beta.
    let member_prod = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        member_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_2,
            "reason": "Ship",
            "confirmed": true
        })),
    )
    .await;
    member_prod.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let stale_beta = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        manager_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_1,
            "reason": "Ship old",
            "confirmed": true
        })),
    )
    .await;
    stale_beta.assert_error(StatusCode::CONFLICT, "conflict");
    let unconfirmed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        manager_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_2,
            "reason": "Ship",
            "confirmed": false
        })),
    )
    .await;
    unconfirmed.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let prod_deploy = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        manager_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_2,
            "reason": "Release beta-2 verified",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(prod_deploy.status, StatusCode::OK, "{}", prod_deploy.text);
    let prod_dep_1 = deployment_id(&prod_deploy);
    assert_eq!(prod_deploy.body["status"], "building");
    assert_eq!(
        prod_deploy.body["approved_by"],
        manager_session.account_id.to_string()
    );
    let prod_confirmed = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep_1,
    )
    .await;
    assert_eq!(prod_confirmed.body["status"], "succeeded");
    assert_eq!(prod_confirmed.body["commit_sha"], candidate2_head);
    assert_eq!(
        prod_confirmed.body["snapshot"]["artifact_digest"],
        candidate2.body["manifest"]["artifact_digest"]
    );

    // Create a second production deployment after another beta stable snapshot.
    let candidate3 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        member_session.mutation_headers(),
        Some(&json!({
            "name": "Beta 3",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: 60 passed",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate3.status, StatusCode::OK, "{}", candidate3.text);
    let candidate3_id = candidate3.body["id"].as_str().unwrap().to_owned();
    let promoted3 = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate3_id}/promote"
        ),
        member_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-3"})),
    )
    .await;
    let beta_dep_3 = deployment_id(&promoted3);
    let beta_confirmed_3 = refresh(
        &app,
        member_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_3,
    )
    .await;
    assert_eq!(beta_confirmed_3.body["status"], "succeeded");
    let prod_deploy_2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_3,
            "reason": "Release beta-3",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(
        prod_deploy_2.status,
        StatusCode::OK,
        "{}",
        prod_deploy_2.text
    );
    let prod_dep_2 = deployment_id(&prod_deploy_2);
    let prod_confirmed_2 = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep_2,
    )
    .await;
    assert_eq!(prod_confirmed_2.body["status"], "succeeded");

    // Production target page lists previous succeeded deployment for rollback.
    let target_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(target_after.body["current_deployment"]["id"], prod_dep_2);
    assert_eq!(
        target_after.body["previous_succeeded_deployment"]["id"],
        prod_dep_1
    );

    // Production rollback via a PAT is denied even with approve scope; human manager succeeds.
    let pat_rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/rollback"),
        bearer_headers(&approve_pat),
        Some(&json!({"target_deployment_id": prod_dep_1, "reason": "PAT rollback"})),
    )
    .await;
    pat_rollback.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Rollback to previous succeeded production deployment is manager/owner only.
    let member_rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/rollback"),
        member_session.mutation_headers(),
        Some(&json!({"target_deployment_id": prod_dep_1, "reason": "Rollback"})),
    )
    .await;
    member_rollback.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let failed_rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/rollback"),
        manager_session.mutation_headers(),
        Some(&json!({"target_deployment_id": prod_dep_2, "reason": "Same"})),
    )
    .await;
    failed_rollback.assert_error(StatusCode::CONFLICT, "conflict");
    let rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/rollback"),
        manager_session.mutation_headers(),
        Some(&json!({"target_deployment_id": prod_dep_1, "reason": "Regression"})),
    )
    .await;
    assert_eq!(rollback.status, StatusCode::OK, "{}", rollback.text);
    let rollback_dep = deployment_id(&rollback);
    assert_eq!(rollback.body["status"], "building");
    assert_eq!(rollback.body["commit_sha"], candidate2_head);
    assert_eq!(
        rollback.body["snapshot"]["artifact_digest"],
        candidate2.body["manifest"]["artifact_digest"]
    );
    // While the rollback is only building, the currently live deployment stays succeeded and the
    // environment keeps pointing at it so a failed rollback can never take production down.
    let old_status: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_dep_2).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(old_status, "succeeded");
    let current_while_rolling_back: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        current_while_rolling_back,
        Some(Uuid::parse_str(&prod_dep_2).unwrap())
    );
    let rollback_confirmed = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &prod_id,
        &rollback_dep,
    )
    .await;
    assert_eq!(
        rollback_confirmed.status,
        StatusCode::OK,
        "{}",
        rollback_confirmed.text
    );
    assert_eq!(rollback_confirmed.body["status"], "succeeded");
    let old_status_after_confirmation: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_dep_2).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(old_status_after_confirmation, "rolled_back");

    let audit_action: Option<String> = sqlx::query_scalar(
        "SELECT action FROM audit_events WHERE project_id = $1 \
         AND action = 'environment.production_approved' LIMIT 1",
    )
    .bind(project)
    .fetch_optional(pool)
    .await
    .unwrap();
    assert_eq!(
        audit_action.as_deref(),
        Some("environment.production_approved")
    );
}

#[tokio::test]
async fn operational_registry_rejects_simulated_fake_provider() {
    let Some(db) = migrated_test_db_or_skip("at_s16_operational_registry").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-owner4@example.test", "owner").await;
    let project = seed_project(pool, "ats16-operational", "AT-S16 Ops", owner).await;
    let owner_session = login(&app, "ats16-owner4@example.test").await;
    assert!(!app.state.environment_providers().fake_enabled());
    let fake_env = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Fake lane",
            "slug": "fake-lane",
            "kind": "custom",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    fake_env.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let missing_provider = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({"name": "No provider", "slug": "no-provider", "kind": "custom"}),
    )
    .await;
    missing_provider.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

fn with_protocol_header(mut headers: HeaderMap) -> HeaderMap {
    headers.insert(
        HeaderName::from_static("x-atrium-protocol"),
        HeaderValue::from_static("1"),
    );
    headers
}

#[allow(clippy::too_many_arguments)]
async fn complete_checkout_sync_via_http(
    app: &TestApp,
    pool: &PgPool,
    owner: Uuid,
    project: Uuid,
    worker: Uuid,
    worker_headers: &HeaderMap,
    task_id: Uuid,
    merge_commit: &str,
    recorded_branch: Option<&str>,
    remote_ref: &str,
) -> p7_03_support::TestResponse {
    let run_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM runs WHERE task_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("run id");
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );
    // Record a genuine request for the old default. Its receipt and the job
    // must agree even if the project's current default subsequently changes.
    let original: Option<String> = if let Some(branch) = recorded_branch {
        let current = sqlx::query_scalar("SELECT default_branch FROM projects WHERE id=$1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
        sqlx::query("UPDATE projects SET default_branch=$2 WHERE id=$1")
            .bind(project)
            .bind(branch)
            .execute(pool)
            .await
            .unwrap();
        Some(current)
    } else {
        None
    };
    let job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task_id),
            run_id,
            merge_commit: merge_commit.to_owned(),
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue")
        .job;
    let claimed = send_json(
        app,
        Method::POST,
        "/api/v1/worker/checkout-sync/claim",
        worker_headers.clone(),
        Some(&json!({"worker_id": worker.to_string()})),
    )
    .await;
    assert_eq!(
        claimed.status,
        StatusCode::OK,
        "claim failed: {}",
        claimed.text
    );
    let job_id = claimed.body["job"]["job_id"]
        .as_str()
        .expect("job id")
        .to_owned();
    assert_eq!(job_id, job.job_id);
    let lease_id = claimed.body["job"]["lease_id"]
        .as_str()
        .expect("lease id")
        .to_owned();
    let lease_token = claimed.body["job"]["lease_token"]
        .as_str()
        .expect("lease token")
        .to_owned();
    if let Some(branch) = original {
        sqlx::query("UPDATE projects SET default_branch=$2 WHERE id=$1")
            .bind(project)
            .bind(branch)
            .execute(pool)
            .await
            .unwrap();
    }
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/worker/checkout-sync/{job_id}/result"),
        worker_headers.clone(),
        Some(&json!({
            "worker_id": worker.to_string(),
            "lease_id": lease_id,
            "lease_token": lease_token,
            "status": "succeeded",
            "remote_ref": remote_ref,
            "remote_head": merge_commit,
        })),
    )
    .await
}

#[tokio::test]
async fn production_lane_reclassification_and_unsupported_approval_policies_are_rejected_over_http()
{
    let Some(db) = migrated_test_db_or_skip("at_s16_policy_and_reclass_rejected").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let gitea_config = json!({
        "provider": "gitea_actions",
        "base_url": "https://gitea.example.invalid",
        "repository": "atrium/guards",
        "workflow": "deploy.yml",
        "secret_ref": "secret://atrium/gitea-token"
    });
    let owner = seed_account(pool, "ats16-guard-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-guard", "AT-S16 Guards", owner).await;
    let owner_session = login(&app, "ats16-guard-owner@example.test").await;
    authorize_provider_config_bindings(pool, project, owner, &gitea_config).await;

    // Approval policy is implemented only for production; creating it on other lanes is rejected
    // at validation time with no persisted environment and no provider dispatch.
    for (slug, kind) in [
        ("beta-approval", "beta"),
        ("alpha-approval", "alpha"),
        ("custom-approval", "custom"),
    ] {
        let rejected = create_env(
            &app,
            owner_session.mutation_headers(),
            project,
            json!({
                "name": slug,
                "slug": slug,
                "kind": kind,
                "deploy_policy": "approval",
                "provider_config": gitea_config.clone()
            }),
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            rejected.text.contains("/deploy_policy") || rejected.text.contains("deploy_policy"),
            "{}",
            rejected.text
        );
    }

    // Production accepts only the explicit approval policy with protection enabled; manual,
    // automatic and unprotected production configurations are rejected at validation time too.
    for (slug, policy, protected) in [
        ("production-manual", "manual", true),
        ("production-auto", "auto", true),
        ("production-unprotected", "approval", false),
    ] {
        let rejected = create_env(
            &app,
            owner_session.mutation_headers(),
            project,
            json!({
                "name": slug,
                "slug": slug,
                "kind": "production",
                "deploy_policy": policy,
                "protected": protected,
                "provider_config": gitea_config.clone()
            }),
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            rejected.text.contains("/deploy_policy") || rejected.text.contains("deploy_policy"),
            "{}",
            rejected.text
        );
    }
    let envs_after_rejected_create: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(envs_after_rejected_create, 0);
    let dispatch_events_after_rejected_create: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events_after_rejected_create, 0);

    // A non-production environment cannot be reclassified to approval.
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": gitea_config.clone()
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let beta_policy_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"deploy_policy": "approval", "expected_revision": 1})),
    )
    .await;
    beta_policy_patch.assert_error(StatusCode::CONFLICT, "conflict");
    let beta_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(beta_after.body["deploy_policy"], "manual");
    assert_eq!(beta_after.body["kind"], "beta");
    assert_eq!(beta_after.body["revision"], 1);

    // A clean custom environment with no deployment history cannot be reclassified as production
    // either: the production lane requires a dedicated environment.
    let custom = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Custom",
            "slug": "custom",
            "kind": "custom",
            "deploy_policy": "manual",
            "provider_config": gitea_config.clone()
        }),
    )
    .await;
    assert_eq!(custom.status, StatusCode::OK, "{}", custom.text);
    let custom_id = env_id(&custom);
    let custom_to_prod = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "expected_revision": 1
        })),
    )
    .await;
    custom_to_prod.assert_error(StatusCode::CONFLICT, "conflict");
    let custom_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(custom_after.body["kind"], "custom");
    assert_eq!(custom_after.body["deploy_policy"], "manual");
    assert_eq!(custom_after.body["protected"], false);
    assert_eq!(custom_after.body["revision"], 1);
    assert!(custom_after.body["current_deployment_id"].is_null());

    // A dedicated production environment cannot be downgraded to another lane.
    let production = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": gitea_config.clone()
        }),
    )
    .await;
    assert_eq!(production.status, StatusCode::OK, "{}", production.text);
    let production_id = env_id(&production);
    let prod_to_custom = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{production_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "kind": "custom",
            "deploy_policy": "manual",
            "protected": false,
            "expected_revision": 1
        })),
    )
    .await;
    prod_to_custom.assert_error(StatusCode::CONFLICT, "conflict");
    let prod_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(prod_after.body["kind"], "production");
    assert_eq!(prod_after.body["deploy_policy"], "approval");
    assert_eq!(prod_after.body["protected"], true);
    assert_eq!(prod_after.body["revision"], 1);

    // Production policy/protection cannot be relaxed via PATCH when kind is omitted, and
    // unsupported approval policy cannot be applied to an existing non-production environment.
    for body in [
        json!({"deploy_policy": "manual", "expected_revision": 1}),
        json!({"deploy_policy": "auto", "expected_revision": 1}),
        json!({"protected": false, "expected_revision": 1}),
    ] {
        let rejected = send_json(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project}/environments/{production_id}"),
            owner_session.mutation_headers(),
            Some(&body),
        )
        .await;
        rejected.assert_error(StatusCode::CONFLICT, "conflict");
    }
    let custom_approval_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"deploy_policy": "approval", "expected_revision": 1})),
    )
    .await;
    custom_approval_patch.assert_error(StatusCode::CONFLICT, "conflict");
    let prod_after_rejected_patches = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(prod_after_rejected_patches.body["kind"], "production");
    assert_eq!(
        prod_after_rejected_patches.body["deploy_policy"],
        "approval"
    );
    assert_eq!(prod_after_rejected_patches.body["protected"], true);
    assert_eq!(prod_after_rejected_patches.body["revision"], 1);
    let custom_after_approval_patch = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(custom_after_approval_patch.body["deploy_policy"], "manual");
    assert_eq!(custom_after_approval_patch.body["revision"], 1);

    // Persisted state: no deployment or provider dispatch exists for any rejected case.
    let deployment_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(deployment_count, 0);
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events          WHERE project_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events, 0);
    let triggered_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events          WHERE project_id = $1 AND action LIKE 'environment.%deploy%'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(triggered_audits, 0);
    let updated_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'environment.updated'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(updated_events, 0);
    assert_eq!(
        transport.request_count(),
        0,
        "rejected policy/reclassification requests must never reach the provider transport"
    );
}

#[tokio::test]
async fn alpha_auto_deploy_is_bound_to_actual_synchronized_branch_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_alpha_branch_binding").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-branch-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-branch", "AT-S16 Branch", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-branch.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-branch-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/branch",
    )
    .await;
    let alpha_match = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha dev",
            "slug": "alpha-dev",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha_match.status, StatusCode::OK, "{}", alpha_match.text);
    let alpha_match_id = env_id(&alpha_match);
    let alpha_match_uuid = Uuid::parse_str(&alpha_match_id).unwrap();
    let alpha_mismatch = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha staging",
            "slug": "alpha-staging",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "staging",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/branch",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(
        alpha_mismatch.status,
        StatusCode::OK,
        "{}",
        alpha_mismatch.text
    );
    let alpha_mismatch_id = env_id(&alpha_mismatch);
    let alpha_mismatch_uuid = Uuid::parse_str(&alpha_mismatch_id).unwrap();
    // Environment target_branch matches the synchronized default branch but its Gitea provider
    // pins a different workflow ref; alpha auto dispatch must never redirect to another ref.
    let alpha_ref_mismatch = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha ref mismatch",
            "slug": "alpha-ref-mismatch",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/branch",
                "workflow": "deploy.yml",
                "ref": "staging",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(
        alpha_ref_mismatch.status,
        StatusCode::OK,
        "{}",
        alpha_ref_mismatch.text
    );
    let alpha_ref_mismatch_id = env_id(&alpha_ref_mismatch);
    let alpha_ref_mismatch_uuid = Uuid::parse_str(&alpha_ref_mismatch_id).unwrap();

    let worker = seed_worker(pool, "ats16-branch-worker").await;
    let (worker_token, _) = create_agent_token(
        pool,
        owner,
        &[project],
        &["worker:register", "worker:execute"],
        Some(worker),
    )
    .await;
    let worker_headers = with_protocol_header(bearer_headers(&worker_token));

    // Confirmed sync of the default branch dispatches only the alpha env bound to that branch.
    let task_a = seed_done_task_with_merge(pool, project, "Branch A", "done", Some(MERGE_A)).await;
    let completed = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        task_a,
        MERGE_A,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(completed.status, StatusCode::OK, "{}", completed.text);
    assert_eq!(completed.body["status"], "succeeded");
    let match_deployments: Vec<(String, String, Value)> = sqlx::query_as(
        "SELECT status, commit_sha, snapshot FROM environment_deployments          WHERE environment_id = $1",
    )
    .bind(alpha_match_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(match_deployments.len(), 1, "{match_deployments:?}");
    assert_eq!(match_deployments[0].0, "building");
    assert_eq!(match_deployments[0].1, MERGE_A);
    assert_eq!(
        match_deployments[0].2["source_ref"],
        Value::String("dev".to_owned())
    );
    assert_eq!(match_deployments[0].2["synchronized_branch"], "dev");
    assert_eq!(match_deployments[0].2["synchronized_ref"], "refs/heads/dev");
    let mismatch_deployments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(alpha_mismatch_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(mismatch_deployments, 0);
    let ref_mismatch_deployments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(alpha_ref_mismatch_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ref_mismatch_deployments, 0);
    let ref_mismatch_pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_ref_mismatch_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ref_mismatch_pending, 0);
    let mismatch_dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events          WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(alpha_mismatch_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(mismatch_dispatch_events, 0);
    let ref_mismatch_dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(alpha_ref_mismatch_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ref_mismatch_dispatch_events, 0);
    let mismatch_trigger_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events          WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered'            AND (metadata->>'environment_id')::uuid = $2",
    )
    .bind(project)
    .bind(alpha_mismatch_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(mismatch_trigger_audits, 0);

    // A sync job targeting a non-default branch must never trigger alpha auto-deploy even when
    // the worker reports a matching head/ref for that branch.
    let task_b = seed_done_task_with_merge(pool, project, "Branch B", "done", Some(MERGE_B)).await;
    let completed_feature = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        task_b,
        MERGE_B,
        Some("feature"),
        "refs/heads/feature",
    )
    .await;
    assert_eq!(
        completed_feature.status,
        StatusCode::OK,
        "{}",
        completed_feature.text
    );
    assert_eq!(completed_feature.body["status"], "succeeded");
    assert_eq!(completed_feature.body["job"]["target_branch"], "feature");
    assert_eq!(
        completed_feature.body["job"]["remote_ref"],
        "refs/heads/feature"
    );
    let deployments_b: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments          WHERE project_id = $1 AND commit_sha = $2",
    )
    .bind(project)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployments_b, 0);
    let pending_b: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments          WHERE project_id = $1 AND commit_sha = $2",
    )
    .bind(project)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_b, 0);
    let dispatch_events_b: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events          WHERE project_id = $1 AND event_type = 'provider_dispatched'            AND payload->>'commit_sha' = $2",
    )
    .bind(project)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events_b, 0);

    // A distinct default-branch commit confirmed while alpha is active is retained, but changing
    // the environment's target branch discards that pending row on drain without dispatching.
    let task_c = seed_done_task_with_merge(pool, project, "Branch C", "done", Some(MERGE_C)).await;
    let completed_c = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        task_c,
        MERGE_C,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(completed_c.status, StatusCode::OK, "{}", completed_c.text);
    let pending_c_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments          WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_match_uuid)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_c_before, 1);
    let patched = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{alpha_match_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"target_branch": "staging", "expected_revision": 1})),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    let first_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_match_uuid)
    .bind(MERGE_A)
    .fetch_one(pool)
    .await
    .unwrap();
    let confirmed_a = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_match_id,
        &first_dep.to_string(),
    )
    .await;
    assert_eq!(confirmed_a.status, StatusCode::OK, "{}", confirmed_a.text);
    assert_eq!(confirmed_a.body["status"], "succeeded");
    let deployments_c: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments          WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_match_uuid)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployments_c, 0);
    let pending_c_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments          WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_match_uuid)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_c_after, 0);
    let discarded_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events          WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_discarded'            AND (metadata->>'environment_id')::uuid = $2",
    )
    .bind(project)
    .bind(alpha_match_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(discarded_audits, 1);
    let dispatch_events_c: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events          WHERE project_id = $1 AND event_type = 'provider_dispatched'            AND payload->>'commit_sha' = $2",
    )
    .bind(project)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events_c, 0);

    // The mismatched environment revision/state was never touched by any sync completion.
    let mismatch_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{alpha_mismatch_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(mismatch_after.body["revision"], 1);
    assert!(mismatch_after.body["current_deployment_id"].is_null());
    let ref_mismatch_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{alpha_ref_mismatch_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(ref_mismatch_after.body["revision"], 1);
    assert!(ref_mismatch_after.body["current_deployment_id"].is_null());
    assert_eq!(
        transport.request_count(),
        0,
        "alpha environments bound to another branch or provider ref must never dispatch to their provider"
    );
}

#[tokio::test]
async fn checkout_sync_confirmation_auto_deploys_alpha_once_and_failure_is_visible() {
    check_alpha_sync(false).await;
}

#[tokio::test]
async fn checkout_sync_deploys_the_exact_reviewed_build_while_acceptance_remains_blocked() {
    check_alpha_sync(true).await;
}

async fn check_alpha_sync(awaiting: bool) {
    let Some(db) = migrated_test_db_or_skip("at_s16_alpha_auto_and_sync_attention").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-owner3@example.test", "owner").await;
    let project = seed_project(pool, "ats16-sync", "AT-S16 Sync", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-owner3@example.test").await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);
    let prod = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod.status, StatusCode::OK, "{}", prod.text);
    let prod_id = env_id(&prod);

    if awaiting {
        let protected = create_env(
            &app,
            owner_session.mutation_headers(),
            project,
            json!({
                "name":"Protected test", "slug":"protected-test", "kind":"alpha",
                "protected":true, "deploy_policy":"auto", "target_branch":"dev",
                "provider_config":{"provider":"fake","fake_outcome":"succeed"}
            }),
        )
        .await;
        assert_eq!(protected.status, StatusCode::OK, "{}", protected.text);
    }
    let task_id = seed_done_task_with_merge(
        pool,
        project,
        "Merged change",
        if awaiting { "review" } else { "done" },
        Some(MERGE_A),
    )
    .await;
    // Record a durable sync job via the merge completion hook (same transaction path as merge).
    let mut tx = pool.begin().await.unwrap();
    if awaiting {
        use atrium_core::TaskStatus;
        use atrium_server::queue::{QueueActor, TaskTransitionInput, transition_task_in_tx};
        let task = transition_task_in_tx(
            &mut tx,
            &TaskTransitionInput {
                task_id,
                expected_status: Some(TaskStatus::Review),
                expected_revision: None,
                to: TaskStatus::Done,
                reason: Some("merged".into()),
                attempt_budget: None,
                actor: QueueActor::System,
                now: now(),
            },
        )
        .await
        .unwrap();
        assert_eq!(task.status, TaskStatus::Blocked);
        assert_eq!(
            task.needs_attention_reason.as_deref(),
            Some("goal_evidence_missing")
        );
    }
    let context = CompletionContext {
        queue_config: atrium_server::queue::QueueConfig::default(),
        command_id: Uuid::now_v7(),
        project_id: project,
        task_id,
        run_id: sqlx::query_scalar(
            "SELECT id FROM runs WHERE task_id = $1 ORDER BY created_at DESC LIMIT 1",
        )
        .bind(task_id)
        .fetch_one(pool)
        .await
        .unwrap(),
        kind: CommandKind::MergeRun,
        status: CommandCompletionStatus::Succeeded,
        attempt: 1,
        worker_id: None,
        idempotency_key: format!("merge_run:{task_id}"),
        stored_result: json!({"merged": true, "merge_commit": MERGE_A}),
        recorded_at: now(),
    };
    let recorded = record_checkout_sync_after_merge_completion(&mut tx, &context)
        .await
        .expect("record")
        .expect("job");
    tx.commit().await.unwrap();
    assert_eq!(recorded.job.status, CheckoutSyncStatus::Queued);

    let worker = seed_worker(pool, "ats16-sync-worker").await;
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );
    let claimed = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: now(),
        })
        .await
        .expect("claim")
        .expect("job");
    let job_id = Uuid::parse_str(&recorded.job.job_id).unwrap();
    let completed = service
        .complete(&CompleteCheckoutSyncInput {
            job_id,
            worker_id: worker,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            status: CheckoutSyncResultStatus::Succeeded,
            remote_ref: Some("refs/heads/dev".to_owned()),
            remote_head: Some(MERGE_A.to_owned()),
            error_code: None,
            error_message: None,
            classification: None,
            retryable: false,
            now: now(),
        })
        .await
        .expect("complete");
    assert_eq!(completed.job.status, CheckoutSyncStatus::Succeeded);

    // Exactly one alpha deployment is created automatically; production is never auto-deployed.
    let alpha_deployments: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, status, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at",
    )
    .bind(Uuid::parse_str(&alpha_id).unwrap())
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(alpha_deployments.len(), 1);
    assert_eq!(alpha_deployments[0].1, "building");
    assert_eq!(alpha_deployments[0].2, MERGE_A);
    let prod_deployments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(prod_deployments, 0);
    if awaiting {
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments d JOIN environments e ON e.id=d.environment_id
             WHERE e.project_id=$1 AND e.protected",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            count, 0,
            "pending acceptance must never auto-deploy to a protected environment"
        );
    }

    // Idempotent completion replay does not duplicate the alpha deployment.
    let replay = service
        .complete(&CompleteCheckoutSyncInput {
            job_id,
            worker_id: worker,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token,
            status: CheckoutSyncResultStatus::Succeeded,
            remote_ref: Some("refs/heads/dev".to_owned()),
            remote_head: Some(MERGE_A.to_owned()),
            error_code: None,
            error_message: None,
            classification: None,
            retryable: false,
            now: now(),
        })
        .await
        .expect("replay");
    assert!(replay.replayed);
    let count_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&alpha_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(count_after_replay, 1);

    // Provider confirmation marks alpha succeeded and task deployment summary reports deployed.
    let alpha_dep_id = alpha_deployments[0].0.to_string();
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &alpha_dep_id,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    let summary = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_id}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.text);
    assert_eq!(summary.body["deployed"], true);
    assert_eq!(summary.body["checkout_sync_needs_attention"], false);
    if awaiting {
        let still_waiting: bool = sqlx::query_scalar(
            "SELECT t.status='blocked' AND a.accepted_at IS NULL AND a.build_commit=$2
             FROM tasks t JOIN goal_acceptance_plans a ON a.task_id=t.id WHERE t.id=$1",
        )
        .bind(task_id)
        .bind(MERGE_A)
        .fetch_one(pool)
        .await
        .unwrap();
        assert!(
            still_waiting,
            "deployment confirmation alone cannot pass acceptance"
        );
    }

    // A needs-attention checkout sync failure for the same task is visible and forces
    // deployed=false so the task is never presented as deployed.
    let failed_job = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkout_sync_jobs \
            (id, project_id, task_id, run_id, target_branch, target_commit, merge_commit, status, \
             idempotency_key, attempt, max_attempts, next_attempt_at, remote_ref, remote_head, \
             last_error_code, last_error_message, result, claimed_at, started_at, finished_at, \
             created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'dev', $5, $5, 'needs_attention', $6, 1, 3, $7, NULL, NULL, \
             'embedded_credentials', 'Checkout sync failed (embedded_credentials).', \
             $8, $7, $7, $7, $7, $7)",
    )
    .bind(failed_job)
    .bind(project)
    .bind(task_id)
    .bind(context.run_id)
    .bind(MERGE_B)
    .bind(format!("attention:{failed_job}"))
    .bind(now())
    .bind(json!({"status": "failed", "error_code": "embedded_credentials", "classification": "needs_attention"}))
    .execute(pool)
    .await
    .unwrap();
    let summary_attention = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_id}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_attention.status,
        StatusCode::OK,
        "{}",
        summary_attention.text
    );
    assert_eq!(summary_attention.body["deployed"], false);
    assert_eq!(
        summary_attention.body["checkout_sync_needs_attention"],
        true
    );
    assert_eq!(
        summary_attention.body["checkout_sync_status"],
        "needs_attention"
    );
    assert!(
        summary_attention.body["checkout_sync_message"]
            .as_str()
            .is_some_and(|message| message.contains("embedded_credentials"))
    );
    assert_eq!(summary_attention.body["deployments"][0]["deployed"], false);

    // Failure path of checkout sync also emits checkout.sync_failed needs_attention event.
    let task2 =
        seed_done_task_with_merge(pool, project, "Diverged change", "done", Some(MERGE_C)).await;
    let run2: Uuid = sqlx::query_scalar("SELECT id FROM runs WHERE task_id = $1 LIMIT 1")
        .bind(task2)
        .fetch_one(pool)
        .await
        .unwrap();
    let job2 = service
        .enqueue(
            &atrium_server::updates::sync_jobs::EnqueueCheckoutSyncRequest {
                project_id: project,
                task_id: Some(task2),
                run_id: run2,
                merge_commit: MERGE_C.to_owned(),
                actor: QueueActor::User(owner),
                now: now(),
            },
        )
        .await
        .expect("enqueue")
        .job;
    let job2_id = Uuid::parse_str(&job2.job_id).unwrap();
    let claimed2 = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: now(),
        })
        .await
        .expect("claim2")
        .expect("job2");
    let failed = service
        .complete(&CompleteCheckoutSyncInput {
            job_id: job2_id,
            worker_id: worker,
            lease_id: claimed2.lease_id,
            lease_token: claimed2.lease_token,
            status: CheckoutSyncResultStatus::Failed,
            remote_ref: None,
            remote_head: None,
            error_code: Some("embedded_credentials".to_owned()),
            error_message: Some("Remote URL must not contain embedded credentials.".to_owned()),
            classification: None,
            retryable: false,
            now: now(),
        })
        .await
        .expect("failed completion");
    assert_eq!(failed.job.status, CheckoutSyncStatus::NeedsAttention);
    let event_payload: Option<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = $2 \
         AND task_id = $3 ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .bind(EVENT_SYNC_FAILED)
    .bind(task2)
    .fetch_optional(pool)
    .await
    .unwrap();
    let event_payload = event_payload.expect("checkout sync failed event");
    assert_eq!(event_payload["status"], "needs_attention");
    assert_eq!(event_payload["needs_attention"], true);
    let task2_deployments = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task2}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        task2_deployments.status,
        StatusCode::OK,
        "{}",
        task2_deployments.text
    );
    assert_eq!(task2_deployments.body["deployed"], false);
    assert_eq!(
        task2_deployments.body["checkout_sync_needs_attention"],
        true
    );

    // No auto deployment was created for the failed sync's task.
    let task2_deployments_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE task_id = $1")
            .bind(task2)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(task2_deployments_count, 0);
    let _ = UpdatesCompletionHook::new();
}

#[tokio::test]
async fn provider_cancel_pending_or_negative_keeps_deployment_active_and_alpha_pending_undispatched()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_cancel_confirmation_alpha").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({"id": 42})),
        fixture_response(json!({"status": "pending"})),
        fixture_response(json!({"cancelled": false, "error": "run cannot be cancelled"})),
        fixture_response(json!({"cancelled": true, "status": "running"})),
        fixture_response(json!({"cancelled": false, "status": "cancelled"})),
        fixture_response(json!({"id": 99, "status": "cancelled"})),
        fixture_response(json!({"status": "cancelled", "head_sha": MERGE_C})),
        fixture_response(json!({"status": "cancelled"})),
        fixture_response(json!({"id": 43})),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-cancel-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-cancel", "AT-S16 Cancel Confirmation", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-cancel.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-cancel-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/alpha",
    )
    .await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/alpha",
                "workflow": "deploy.yml",
                "ref": "dev",
                "image_repository": "registry.example.invalid/atrium/alpha",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();
    let worker = seed_worker(pool, "ats16-cancel-worker").await;
    let (worker_token, _) = create_agent_token(
        pool,
        owner,
        &[project],
        &["worker:register", "worker:execute"],
        Some(worker),
    )
    .await;
    let worker_headers = with_protocol_header(bearer_headers(&worker_token));

    let task_a = seed_done_task_with_merge(pool, project, "Cancel A", "done", Some(MERGE_A)).await;
    let completed_a = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        task_a,
        MERGE_A,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(completed_a.status, StatusCode::OK, "{}", completed_a.text);
    assert_eq!(completed_a.body["status"], "succeeded");
    let deployment_a: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_A)
    .fetch_one(pool)
    .await
    .unwrap();
    let deployment_a_id = deployment_a.to_string();
    assert_eq!(transport.request_count(), 1);
    assert_eq!(deployment_count(pool, &alpha_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 1);

    // B is retained in the pending alpha queue while A is active and never dispatched yet.
    let task_b = seed_done_task_with_merge(pool, project, "Cancel B", "done", Some(MERGE_B)).await;
    let completed_b = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        task_b,
        MERGE_B,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(completed_b.status, StatusCode::OK, "{}", completed_b.text);
    assert_eq!(completed_b.body["status"], "succeeded");
    assert_eq!(transport.request_count(), 1);
    assert_eq!(deployment_count(pool, &alpha_id).await, 1);
    let pending_b_count = |pool: &PgPool| {
        let pool = pool.clone();
        async move {
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM environment_pending_alpha_deployments \
                 WHERE environment_id = $1 AND commit_sha = $2",
            )
            .bind(alpha_uuid)
            .bind(MERGE_B)
            .fetch_one(&pool)
            .await
            .unwrap();
            count
        }
    };
    assert_eq!(pending_b_count(pool).await, 1);
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 1);

    // Pending cancellation response: the provider has not confirmed cancellation, so the request
    // fails closed, the deployment stays active and pending alpha B is not drained/dispatched.
    let pending_cancel = cancel_deployment(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &deployment_a_id,
        "Cancellation still pending",
    )
    .await;
    pending_cancel.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(transport.request_count(), 2);
    assert_eq!(deployment_count(pool, &alpha_id).await, 1);
    let status_a: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(deployment_a)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(status_a, "building");
    assert_eq!(pending_b_count(pool).await, 1);
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 1);
    let requests = transport.recorded_requests();
    assert!(requests[1].url.ends_with("/actions/runs/42/cancel"));

    // Negative cancellation response: provider error fails closed, state and pending alpha stay
    // untouched, and B is still not dispatched.
    let negative_cancel = cancel_deployment(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &deployment_a_id,
        "Cancellation rejected by provider",
    )
    .await;
    negative_cancel.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    assert_eq!(transport.request_count(), 3);
    assert_eq!(deployment_count(pool, &alpha_id).await, 1);
    let status_a: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(deployment_a)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(status_a, "building");
    assert_eq!(pending_b_count(pool).await, 1);
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 1);
    let requests = transport.recorded_requests();
    assert!(requests[2].url.ends_with("/actions/runs/42/cancel"));

    // Contradictory cancellation fields and mismatched provider identities must fail closed: the
    // active deployment stays building, pending alpha B stays queued and nothing is dispatched.
    let invalid_cancel_responses = [
        (
            "Cancellation fields contradict themselves",
            vec![
                (StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable"),
                (StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable"),
            ],
        ),
        (
            "Cancellation run identity does not match",
            vec![(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable")],
        ),
        (
            "Cancellation commit identity does not match",
            vec![(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable")],
        ),
    ];
    let mut expected_request_count = 3usize;
    for (reason, responses) in invalid_cancel_responses {
        for (expected_status, expected_code) in responses {
            let response = cancel_deployment(
                &app,
                owner_session.mutation_headers(),
                project,
                &alpha_id,
                &deployment_a_id,
                reason,
            )
            .await;
            response.assert_error(expected_status, expected_code);
            expected_request_count += 1;
            assert_eq!(transport.request_count(), expected_request_count);
            assert_eq!(deployment_count(pool, &alpha_id).await, 1);
            let status_a: String =
                sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
                    .bind(deployment_a)
                    .fetch_one(pool)
                    .await
                    .unwrap();
            assert_eq!(status_a, "building");
            assert_eq!(pending_b_count(pool).await, 1);
            assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 1);
            let requests = transport.recorded_requests();
            assert!(
                requests
                    .last()
                    .is_some_and(|request| request.url.ends_with("/actions/runs/42/cancel"))
            );
        }
    }

    // Confirmed cancellation: now the deployment becomes terminally cancelled and pending alpha B
    // is drained exactly once through the provider.
    let confirmed_cancel = cancel_deployment(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &deployment_a_id,
        "Cancellation confirmed by provider",
    )
    .await;
    assert_eq!(
        confirmed_cancel.status,
        StatusCode::OK,
        "{}",
        confirmed_cancel.text
    );
    assert_eq!(confirmed_cancel.body["status"], "cancelled");
    assert_eq!(confirmed_cancel.body["provider_status"], "cancelled");
    assert_eq!(deployment_count(pool, &alpha_id).await, 2);
    let b_row: (String, String) = sqlx::query_as(
        "SELECT status, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(b_row, ("building".to_owned(), MERGE_B.to_owned()));
    assert_eq!(pending_b_count(pool).await, 0);
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 2);
    assert_eq!(transport.request_count(), 9);
    let requests = transport.recorded_requests();
    assert!(requests[7].url.ends_with("/actions/runs/42/cancel"));
    assert_eq!(requests[8].method, "POST");
    assert!(
        requests[8]
            .url
            .ends_with("/actions/workflows/deploy.yml/dispatches")
    );
    assert_eq!(requests[8].body["inputs"]["commit_sha"], MERGE_B);
}

#[tokio::test]
async fn alpha_auto_deploy_requires_approved_review_evidence_for_immediate_and_deferred_dispatch_over_http()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_alpha_review_evidence").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-review-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-review", "AT-S16 Review Evidence", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-review.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-review-owner@example.test").await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();
    let worker = seed_worker(pool, "ats16-review-worker").await;
    let (worker_token, _) = create_agent_token(
        pool,
        owner,
        &[project],
        &["worker:register", "worker:execute"],
        Some(worker),
    )
    .await;
    let worker_headers = with_protocol_header(bearer_headers(&worker_token));

    // Missing review evidence and a rejected latest review must not trigger immediate auto-deploy.
    let missing_review = seed_done_task_with_merge_evidence(
        pool,
        project,
        "Missing review",
        "done",
        Some(MERGE_A),
        "succeeded",
        Some(0),
        None,
    )
    .await;
    let rejected_review = seed_done_task_with_merge_evidence(
        pool,
        project,
        "Rejected review",
        "done",
        Some(MERGE_B),
        "succeeded",
        Some(0),
        Some("reject"),
    )
    .await;
    for (task_id, commit) in [(missing_review, MERGE_A), (rejected_review, MERGE_B)] {
        let completed = complete_checkout_sync_via_http(
            &app,
            pool,
            owner,
            project,
            worker,
            &worker_headers,
            task_id,
            commit,
            None,
            "refs/heads/dev",
        )
        .await;
        assert_eq!(completed.status, StatusCode::OK, "{}", completed.text);
        assert_eq!(completed.body["status"], "succeeded");
        let deployment_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments \
             WHERE project_id = $1 AND commit_sha = $2",
        )
        .bind(project)
        .bind(commit)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            deployment_count, 0,
            "missing/rejected review must not deploy {commit}"
        );
        let pending_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_pending_alpha_deployments \
             WHERE project_id = $1 AND commit_sha = $2",
        )
        .bind(project)
        .bind(commit)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(pending_count, 0);
        let dispatch_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployment_events e \
             JOIN environment_deployments d ON d.id = e.deployment_id \
             WHERE e.project_id = $1 AND e.event_type = 'provider_dispatched' \
               AND d.commit_sha = $2",
        )
        .bind(project)
        .bind(commit)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(dispatch_count, 0);
        let trigger_audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered' \
               AND metadata->>'commit_sha' = $2",
        )
        .bind(project)
        .bind(commit)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(trigger_audits, 0);
        let summary = send(
            &app,
            Method::GET,
            &format!("/api/v1/tasks/{task_id}/deployments"),
            owner_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(summary.status, StatusCode::OK, "{}", summary.text);
        assert_eq!(summary.body["deployed"], false);
    }
    let alpha_before: (i64, Option<Uuid>) =
        sqlx::query_as("SELECT revision, current_deployment_id FROM environments WHERE id = $1")
            .bind(alpha_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(alpha_before.0, 1);
    assert!(alpha_before.1.is_none());

    // A verified reviewed merge triggers the first active alpha deployment.
    let reviewed_a =
        seed_done_task_with_merge(pool, project, "Reviewed A", "done", Some(MERGE_C)).await;
    let completed_a = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        reviewed_a,
        MERGE_C,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(completed_a.status, StatusCode::OK, "{}", completed_a.text);
    assert_eq!(completed_a.body["status"], "succeeded");
    let first_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    let first_dep_id = first_dep.to_string();

    // While active, retained pending commits are re-validated on drain: one whose review was
    // later rejected and one whose review evidence was removed must both be discarded without a
    // provider dispatch.
    let pending_rejected =
        seed_done_task_with_merge(pool, project, "Pending rejected", "done", Some(MERGE_D)).await;
    let completed_pending_rejected = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        pending_rejected,
        MERGE_D,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(
        completed_pending_rejected.status,
        StatusCode::OK,
        "{}",
        completed_pending_rejected.text
    );
    let merge_e = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
    let pending_missing =
        seed_done_task_with_merge(pool, project, "Pending missing", "done", Some(merge_e)).await;
    let completed_pending_missing = complete_checkout_sync_via_http(
        &app,
        pool,
        owner,
        project,
        worker,
        &worker_headers,
        pending_missing,
        merge_e,
        None,
        "refs/heads/dev",
    )
    .await;
    assert_eq!(
        completed_pending_missing.status,
        StatusCode::OK,
        "{}",
        completed_pending_missing.text
    );
    let pending_before_drain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_before_drain, 2);

    let pending_rejected_run: Uuid = sqlx::query_scalar(
        "SELECT id FROM runs WHERE task_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(pending_rejected)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO review_decisions \
            (id, run_id, task_id, source, verdict, feedback, findings, policy_snapshot, created_at) \
         VALUES ($1, $2, $3, 'reviewer_agent', 'reject', 'late rejection', '[]'::jsonb, \
                 '{}'::jsonb, now() + interval '1 hour')",
    )
    .bind(Uuid::now_v7())
    .bind(pending_rejected_run)
    .bind(pending_rejected)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM review_decisions WHERE task_id = $1")
        .bind(pending_missing)
        .execute(pool)
        .await
        .unwrap();

    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &first_dep_id,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    for commit in [MERGE_D, merge_e] {
        let deployment_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments \
             WHERE project_id = $1 AND commit_sha = $2",
        )
        .bind(project)
        .bind(commit)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            deployment_count, 0,
            "rejected/missing deferred review must not deploy {commit}"
        );
        let dispatch_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployment_events e \
             JOIN environment_deployments d ON d.id = e.deployment_id \
             WHERE e.project_id = $1 AND e.event_type = 'provider_dispatched' \
               AND d.commit_sha = $2",
        )
        .bind(project)
        .bind(commit)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(dispatch_count, 0);
    }
    let pending_after_drain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_after_drain, 0);
    let discarded_review_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_discarded' \
           AND metadata->>'reason' = 'review_evidence_missing' \
           AND metadata->>'commit_sha' IN ($2, $3)",
    )
    .bind(project)
    .bind(MERGE_D)
    .bind(merge_e)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(discarded_review_audits, 2);
    let current_dep: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(alpha_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(current_dep, Some(first_dep));
}

#[tokio::test]
async fn selective_candidate_regressions_current_snapshot_supersede_and_rollback() {
    let Some(db) = migrated_test_db_or_skip("at_s16_candidate_snapshot_regressions").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-owner5@example.test", "owner").await;
    let project = seed_project(pool, "ats16-regressions", "AT-S16 Regressions", owner).await;
    let owner_session = login(&app, "ats16-owner5@example.test").await;

    let beta_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({"name": "Beta", "slug": "beta", "kind": "beta", "deploy_policy": "manual", "provider_config": {"provider": "fake"}}),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);

    let task_a = seed_done_task_with_merge(pool, project, "Task A", "done", Some(MERGE_A)).await;
    let task_b = seed_done_task_with_merge(pool, project, "Task B", "done", Some(MERGE_B)).await;
    let task_c = seed_done_task_with_merge(pool, project, "Task C", "done", Some(MERGE_C)).await;
    let merge_d = "d".repeat(40);
    let merge_e = "e".repeat(40);
    let merge_f = "f".repeat(40);
    let task_d = seed_done_task_with_merge(pool, project, "Task D", "done", Some(&merge_f)).await;
    let unverified_task = seed_done_task_with_merge_evidence(
        pool,
        project,
        "Unverified task",
        "done",
        Some(&merge_d),
        "succeeded",
        Some(1),
        Some("approve"),
    )
    .await;
    let unreviewed_task = seed_done_task_with_merge_evidence(
        pool,
        project,
        "Unreviewed task",
        "done",
        Some(&merge_e),
        "succeeded",
        Some(0),
        None,
    )
    .await;

    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");

    // Selecting only later tasks would silently include unselected merged predecessors in the
    // deployed head commit, so C alone and B + C are both rejected at freeze time.
    for (name, task_ids) in [
        ("Only C", vec![task_c.to_string()]),
        (
            "Later B and C",
            vec![task_b.to_string(), task_c.to_string()],
        ),
    ] {
        let predecessor_gap = send_json(
            &app,
            Method::POST,
            &candidates_url,
            owner_session.mutation_headers(),
            Some(&json!({
                "name": name,
                "task_ids": task_ids,
                "tests_passed": true,
                "test_summary": "client-claimed tests",
                "environment_id": beta_id
            })),
        )
        .await;
        predecessor_gap.assert_error(StatusCode::CONFLICT, "conflict");
        assert!(
            predecessor_gap.text.contains("contiguous"),
            "{}",
            predecessor_gap.text
        );
        assert!(
            predecessor_gap.text.contains("predecessors"),
            "{}",
            predecessor_gap.text
        );
    }

    // Noncontiguous selection A + C (skipping merged task B between them) is rejected server-side.
    let gap_candidate = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Gap",
            "task_ids": [task_a.to_string(), task_c.to_string()],
            "tests_passed": true,
            "test_summary": "client-claimed tests",
            "environment_id": beta_id
        })),
    )
    .await;
    gap_candidate.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        gap_candidate.text.contains("contiguous"),
        "{}",
        gap_candidate.text
    );

    // Client-attested tests_passed=true cannot freeze tasks without server-verified evidence or
    // approved review decisions.
    let unverified_candidate = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Unverified",
            "task_ids": [unverified_task.to_string()],
            "tests_passed": true,
            "test_summary": "client-claimed tests",
            "environment_id": beta_id
        })),
    )
    .await;
    unverified_candidate.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        unverified_candidate.text.contains("verification"),
        "{}",
        unverified_candidate.text
    );
    let unreviewed_candidate = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Unreviewed",
            "task_ids": [unreviewed_task.to_string()],
            "tests_passed": true,
            "test_summary": "client-claimed tests",
            "environment_id": beta_id
        })),
    )
    .await;
    unreviewed_candidate.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        unreviewed_candidate.text.contains("review"),
        "{}",
        unreviewed_candidate.text
    );

    // Freeze server-verified candidates for A, B and D; the manifest exposes authoritative
    // verification and contiguity facts.
    let candidate_a = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Candidate A",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: verified task A",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_a.status, StatusCode::OK, "{}", candidate_a.text);
    assert_eq!(candidate_a.body["manifest"]["verified"], true);
    assert_eq!(candidate_a.body["manifest"]["selection_contiguous"], true);
    let candidate_b = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Candidate B",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: verified task B",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_b.status, StatusCode::OK, "{}", candidate_b.text);
    let candidate_b_id = candidate_b.body["id"].as_str().unwrap().to_owned();
    let candidate_d = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Candidate D",
            "task_ids": [
                task_a.to_string(),
                task_b.to_string(),
                task_c.to_string(),
                task_d.to_string()
            ],
            "tests_passed": true,
            "test_summary": "cargo test: verified task D",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_d.status, StatusCode::OK, "{}", candidate_d.text);
    let candidate_d_id = candidate_d.body["id"].as_str().unwrap().to_owned();

    // A frozen candidate whose manifest is tampered to drop a merged predecessor (simulating a
    // legacy/corrupt manifest) must still fail promotion-time verification, not silently deploy
    // the predecessor through the head commit.
    let candidate_tampered = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Candidate tampered predecessors",
            "task_ids": [
                task_a.to_string(),
                task_b.to_string(),
                task_c.to_string()
            ],
            "tests_passed": true,
            "test_summary": "cargo test: verified A, B, C",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(
        candidate_tampered.status,
        StatusCode::OK,
        "{}",
        candidate_tampered.text
    );
    let candidate_tampered_id = candidate_tampered.body["id"].as_str().unwrap().to_owned();
    sqlx::query(
        "UPDATE environment_candidates \
         SET manifest = jsonb_set(manifest, '{tasks}', (manifest->'tasks') - 0) \
         WHERE id = $1",
    )
    .bind(Uuid::parse_str(&candidate_tampered_id).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let promote_tampered = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_tampered_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-tampered"})),
    )
    .await;
    promote_tampered.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        promote_tampered.text.contains("contiguous"),
        "{}",
        promote_tampered.text
    );
    let trigger_tampered = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        json!({
            "source_type": "candidate",
            "candidate_id": candidate_tampered_id,
            "commit_sha": MERGE_C,
            "version_tag": "beta-tampered-direct"
        }),
    )
    .await;
    trigger_tampered.assert_error(StatusCode::CONFLICT, "conflict");
    let tampered_deployments: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE candidate_id = $1")
            .bind(Uuid::parse_str(&candidate_tampered_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(tampered_deployments, 0);

    // A review rejection recorded after freezing makes the candidate unverified at promotion time.
    let run_d: Uuid = sqlx::query_scalar("SELECT id FROM runs WHERE task_id = $1 LIMIT 1")
        .bind(task_d)
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO review_decisions \
            (id, run_id, task_id, source, verdict, feedback, findings, policy_snapshot) \
         VALUES ($1, $2, $3, 'reviewer_agent', 'reject', 'late rejection', '[]'::jsonb, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(run_d)
    .bind(task_d)
    .execute(pool)
    .await
    .unwrap();
    let promote_d = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_d_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-d"})),
    )
    .await;
    promote_d.assert_error(StatusCode::CONFLICT, "conflict");
    let direct_d = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        json!({
            "source_type": "candidate",
            "candidate_id": candidate_d_id,
            "commit_sha": merge_f,
            "version_tag": "beta-d-direct"
        }),
    )
    .await;
    direct_d.assert_error(StatusCode::CONFLICT, "conflict");
    let d_deployments: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE candidate_id = $1")
            .bind(Uuid::parse_str(&candidate_d_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(d_deployments, 0);

    // Promote B first: beta current snapshot includes B only.
    let promote_b = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_b_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-b"})),
    )
    .await;
    assert_eq!(promote_b.status, StatusCode::OK, "{}", promote_b.text);
    let beta_dep_b = deployment_id(&promote_b);
    let beta_b_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_b,
    )
    .await;
    assert_eq!(beta_b_confirmed.body["status"], "succeeded");
    let task_b_summary = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_b_summary.body["deployed"], true);
    assert_eq!(task_b_summary.body["deployments"][0]["is_current"], true);

    // Supersede beta with candidate A: task B must no longer be reported as deployed on beta,
    // while current beta snapshot reports task A.
    let candidate_a2 = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Candidate A again",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: verified task A again",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_a2.status, StatusCode::OK, "{}", candidate_a2.text);
    let candidate_a2_id = candidate_a2.body["id"].as_str().unwrap().to_owned();
    let promote_a2 = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_a2_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-a2"})),
    )
    .await;
    assert_eq!(promote_a2.status, StatusCode::OK, "{}", promote_a2.text);
    let beta_dep_a2 = deployment_id(&promote_a2);
    let beta_a2_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_a2,
    )
    .await;
    assert_eq!(beta_a2_confirmed.body["status"], "succeeded");
    let task_b_after_supersede = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_b_after_supersede.body["deployed"], false);
    assert!(
        task_b_after_supersede.body["deployments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["environment_id"] != beta_id)
    );
    let task_a_after_supersede = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_a_after_supersede.body["deployed"], true);
    assert_eq!(
        task_a_after_supersede.body["deployments"][0]["deployment_id"],
        beta_dep_a2
    );

    // Production target only considers the current stable beta snapshot.
    let target = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(target.status, StatusCode::OK, "{}", target.text);
    assert_eq!(target.body["latest_stable_beta"]["id"], beta_dep_a2);

    // Approve A into production; supersede production with B through a newer stable beta snapshot.
    let prod_deploy_a = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_a2,
            "reason": "Ship verified A",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(
        prod_deploy_a.status,
        StatusCode::OK,
        "{}",
        prod_deploy_a.text
    );
    let prod_dep_a = deployment_id(&prod_deploy_a);
    let prod_a_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep_a,
    )
    .await;
    assert_eq!(prod_a_confirmed.body["status"], "succeeded");
    let candidate_b2 = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Candidate B again",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: verified task B again",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_b2.status, StatusCode::OK, "{}", candidate_b2.text);
    let candidate_b2_id = candidate_b2.body["id"].as_str().unwrap().to_owned();
    let promote_b2 = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_b2_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-b2"})),
    )
    .await;
    assert_eq!(promote_b2.status, StatusCode::OK, "{}", promote_b2.text);
    let beta_dep_b2 = deployment_id(&promote_b2);
    let beta_b2_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_b2,
    )
    .await;
    assert_eq!(beta_b2_confirmed.body["status"], "succeeded");
    let prod_deploy_b = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_b2,
            "reason": "Ship verified B",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(
        prod_deploy_b.status,
        StatusCode::OK,
        "{}",
        prod_deploy_b.text
    );
    let prod_dep_b = deployment_id(&prod_deploy_b);
    let prod_b_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep_b,
    )
    .await;
    assert_eq!(prod_b_confirmed.body["status"], "succeeded");
    let task_a_after_prod_supersede = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    // Candidate B is a contiguous prefix including A, so production now includes both tasks.
    assert_eq!(
        task_a_after_prod_supersede.body["deployed"], true,
        "{}",
        task_a_after_prod_supersede.text
    );
    let task_a_prod_entry = task_a_after_prod_supersede.body["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["environment_id"] == prod_id)
        .expect("production entry for A after B supersede");
    assert_eq!(task_a_prod_entry["deployment_id"], prod_dep_b);
    assert_eq!(task_a_prod_entry["is_current"], true);
    let task_b_after_b2 = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(task_b_after_b2.body["deployed"], true);

    // Roll back production to A's previous succeeded deployment; replay is idempotent and must not
    // mutate the current deployment while the rollback is in flight.
    let mut rollback_headers = owner_session.mutation_headers();
    rollback_headers.insert(
        axum::http::HeaderName::from_static("idempotency-key"),
        axum::http::HeaderValue::from_static("prod-rollback-regression"),
    );
    let rollback_body = json!({"target_deployment_id": prod_dep_a, "reason": "Rollback to A"});
    let rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/rollback"),
        rollback_headers.clone(),
        Some(&rollback_body),
    )
    .await;
    assert_eq!(rollback.status, StatusCode::OK, "{}", rollback.text);
    let rollback_dep = deployment_id(&rollback);
    let rollback_replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/rollback"),
        rollback_headers,
        Some(&rollback_body),
    )
    .await;
    assert_eq!(
        rollback_replay.status,
        StatusCode::OK,
        "{}",
        rollback_replay.text
    );
    assert_eq!(deployment_id(&rollback_replay), rollback_dep);
    assert_eq!(
        rollback_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let rollback_status_after_replay: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&rollback_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(rollback_status_after_replay, "building");
    let beta_dep_b2_status: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&beta_dep_b2).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(beta_dep_b2_status, "succeeded");
    let rollback_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &rollback_dep,
    )
    .await;
    assert_eq!(rollback_confirmed.body["status"], "succeeded");
    // Current production snapshot includes A again; B is no longer deployed on production.
    let target_after_rollback = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        target_after_rollback.body["current_deployment"]["id"],
        rollback_dep
    );
    let task_a_final = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let task_a_prod_entry = task_a_final.body["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["environment_id"] == prod_id)
        .expect("production entry for A after rollback");
    assert_eq!(task_a_prod_entry["deployed"], true);
    assert_eq!(task_a_prod_entry["is_current"], true);
    assert_eq!(task_a_prod_entry["deployment_id"], rollback_dep);
    let task_b_final = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let task_b_prod_entry = task_b_final.body["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["environment_id"] == prod_id && entry["deployed"] == false);
    assert!(
        task_b_prod_entry.is_some(),
        "rolled-back task B production entry should be visible as not deployed: {}",
        task_b_final.text
    );
    // Replaying the same rollback after it succeeded returns the existing deployment without
    // marking the now-current rollback deployment rolled_back or clearing current_deployment_id.
    let mut post_refresh_rollback_headers = owner_session.mutation_headers();
    post_refresh_rollback_headers.insert(
        axum::http::HeaderName::from_static("idempotency-key"),
        axum::http::HeaderValue::from_static("prod-rollback-regression"),
    );
    let post_refresh_replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/rollback"),
        post_refresh_rollback_headers,
        Some(&json!({"target_deployment_id": prod_dep_a, "reason": "Rollback to A"})),
    )
    .await;
    assert_eq!(
        post_refresh_replay.status,
        StatusCode::OK,
        "{}",
        post_refresh_replay.text
    );
    assert_eq!(deployment_id(&post_refresh_replay), rollback_dep);
    assert_eq!(
        post_refresh_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let rollback_status_after_replay: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&rollback_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(rollback_status_after_replay, "succeeded");
    let prod_current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(prod_current, Some(Uuid::parse_str(&rollback_dep).unwrap()));
}

#[tokio::test]
async fn production_approval_threshold_requires_distinct_human_approvers() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_threshold").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-thr-owner@example.test", "owner").await;
    let manager1 = seed_account(pool, "ats16-thr-m1@example.test", "member").await;
    let manager2 = seed_account(pool, "ats16-thr-m2@example.test", "member").await;
    let member = seed_account(pool, "ats16-thr-member@example.test", "member").await;
    let project = seed_project(pool, "ats16-threshold", "AT-S16 Threshold", owner).await;
    add_membership(pool, project, manager1, "manager", owner).await;
    add_membership(pool, project, manager2, "manager", owner).await;
    add_membership(pool, project, member, "member", owner).await;
    let manager1_session = login(&app, "ats16-thr-m1@example.test").await;
    let manager2_session = login(&app, "ats16-thr-m2@example.test").await;
    let member_session = login(&app, "ats16-thr-member@example.test").await;

    let beta_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 2,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    assert_eq!(prod_resp.body["required_approvals"], 2);
    let prod_id = env_id(&prod_resp);

    let task =
        seed_done_task_with_merge(pool, project, "Release task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "name": "Beta threshold",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: threshold",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-threshold"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");
    let first = send_json(
        &app,
        Method::POST,
        &production_url,
        manager1_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "First of two approvals",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let prod_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "queued");
    assert_eq!(
        first.body["approved_by"],
        manager1_session.account_id.to_string()
    );
    assert_eq!(first.body["confirmed_commit_sha"], Value::Null);
    assert_eq!(first.body["external_run_url"], Value::Null);
    let queued_provider_handle: String = sqlx::query_scalar(
        "SELECT provider_handle::text FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(queued_provider_handle, "{}");
    let approval_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approval_count, 1);
    let approved_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'environment.production_approved'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approved_audits, 0);

    // Refreshing an approval-pending deployment must never poll the provider or bypass the
    // distinct-approver threshold; it stays queued with no provider handle or current pointer.
    let pending_refresh = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep,
    )
    .await;
    pending_refresh.assert_error(StatusCode::CONFLICT, "conflict");
    let still_queued_after_refresh: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(still_queued_after_refresh, "queued");
    let pending_handle_after_refresh: String = sqlx::query_scalar(
        "SELECT provider_handle::text FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_handle_after_refresh, "{}");
    let prod_current_after_refresh: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(prod_current_after_refresh, None);
    let pending_dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_dispatch_events, 0);

    // Repeating the approval with the same account never satisfies the second threshold slot.
    let duplicate = send_json(
        &app,
        Method::POST,
        &production_url,
        manager1_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "Duplicate approval attempt",
            "confirmed": true
        })),
    )
    .await;
    duplicate.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        duplicate.text.contains("already approved"),
        "{}",
        duplicate.text
    );
    let approval_count_after_duplicate: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approval_count_after_duplicate, 1);
    let still_queued: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(still_queued, "queued");

    // Member and PATs cannot approve; only another distinct human manager can complete threshold.
    let member_attempt = send_json(
        &app,
        Method::POST,
        &production_url,
        member_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "Member approval",
            "confirmed": true
        })),
    )
    .await;
    member_attempt.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let (approve_pat, _) = create_pat(
        pool,
        manager2,
        &[project],
        &["environment:approve", "environment:deploy"],
        false,
        "threshold-approve-pat",
    )
    .await;
    let pat_attempt = send_json(
        &app,
        Method::POST,
        &production_url,
        bearer_headers(&approve_pat),
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "PAT approval",
            "confirmed": true
        })),
    )
    .await;
    pat_attempt.assert_error(StatusCode::FORBIDDEN, "forbidden");

    let second = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "Second of two approvals",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(deployment_id(&second), prod_dep);
    assert_eq!(second.body["status"], "building");
    assert_eq!(
        second.body["approved_by"],
        manager2_session.account_id.to_string()
    );
    let distinct_approvers: Vec<Uuid> = sqlx::query_scalar(
        "SELECT approver_id FROM environment_production_approvals \
         WHERE deployment_id = $1 ORDER BY approver_id",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(distinct_approvers.len(), 2);
    assert_ne!(distinct_approvers[0], distinct_approvers[1]);
    let approved_audits_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'environment.production_approved'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approved_audits_after, 1);
    let confirmed_after = refresh(
        &app,
        manager2_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep,
    )
    .await;
    assert_eq!(confirmed_after.body["status"], "succeeded");
    let current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(current, Some(Uuid::parse_str(&prod_dep).unwrap()));
}

#[tokio::test]
async fn production_multi_approval_explicit_key_replay_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_multi_replay").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-mreplay-owner@example.test", "owner").await;
    let manager1 = seed_account(pool, "ats16-mreplay-m1@example.test", "member").await;
    let manager2 = seed_account(pool, "ats16-mreplay-m2@example.test", "member").await;
    let project = seed_project(pool, "ats16-mreplay", "AT-S16 Multi Replay", owner).await;
    add_membership(pool, project, manager1, "manager", owner).await;
    add_membership(pool, project, manager2, "manager", owner).await;
    let manager1_session = login(&app, "ats16-mreplay-m1@example.test").await;
    let manager2_session = login(&app, "ats16-mreplay-m2@example.test").await;

    let beta_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 2,
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();
    let prod_initial_revision = prod_resp.body["revision"].as_u64().expect("revision");
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task =
        seed_done_task_with_merge(pool, project, "Multi replay task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "name": "Multi replay candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: multi replay",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-multi"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    let mut first_headers = manager1_session.mutation_headers();
    first_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-multi-approval-m1"),
    );
    let first_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "First approver retry identity",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let first = send_json(
        &app,
        Method::POST,
        &production_url,
        first_headers.clone(),
        Some(&first_body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let prod_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "queued");
    assert_eq!(first.header("x-atrium-idempotent-replay"), None);

    // Retrying the first approver's exact explicit-key request must replay the queued request
    // instead of rejecting it as an already-recorded approval or recording a second row.
    let first_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        first_headers.clone(),
        Some(&first_body),
    )
    .await;
    assert_eq!(first_replay.status, StatusCode::OK, "{}", first_replay.text);
    assert_eq!(
        first_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&first_replay), prod_dep);
    assert_eq!(first_replay.body["status"], "queued");

    let mut second_headers = manager2_session.mutation_headers();
    second_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-multi-approval-m2"),
    );
    let second_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "Second approver retry identity",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let second = send_json(
        &app,
        Method::POST,
        &production_url,
        second_headers.clone(),
        Some(&second_body),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(deployment_id(&second), prod_dep);
    assert_eq!(second.body["status"], "building");
    assert_eq!(second.header("x-atrium-idempotent-replay"), None);

    let approval_keys: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT idempotency_key FROM environment_production_approvals \
         WHERE deployment_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_all(pool)
    .await
    .unwrap();
    let mut approval_keys_present: Vec<String> = approval_keys.into_iter().flatten().collect();
    approval_keys_present.sort();
    assert_eq!(
        approval_keys_present,
        vec![
            "prod-multi-approval-m1".to_owned(),
            "prod-multi-approval-m2".to_owned()
        ]
    );
    let dispatch_after_second: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(prod_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_after_second, 1);

    // Retrying the second approver's request while the dispatched deployment is active must
    // replay it instead of failing on the active-deployment guard or dispatching twice.
    let second_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        second_headers.clone(),
        Some(&second_body),
    )
    .await;
    assert_eq!(
        second_replay.status,
        StatusCode::OK,
        "{}",
        second_replay.text
    );
    assert_eq!(
        second_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&second_replay), prod_dep);
    assert_eq!(second_replay.body["status"], "building");

    let confirmed = refresh(
        &app,
        manager2_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);
    let prod_revision_after_success: i64 =
        sqlx::query_scalar("SELECT revision FROM environments WHERE id = $1")
            .bind(prod_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(prod_revision_after_success > i64::try_from(prod_initial_revision).unwrap());

    // Both explicit replay paths (first approver's deployment-row key and the second approver's
    // durable approval-row key) must return the durable deployment even though success bumped the
    // environment revision and the original requests carry the frozen pre-success revision.
    for (headers, body) in [(first_headers, &first_body), (second_headers, &second_body)] {
        let replay = send_json(&app, Method::POST, &production_url, headers, Some(body)).await;
        assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
        assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
        assert_eq!(deployment_id(&replay), prod_dep);
        assert_eq!(replay.body["status"], "succeeded");
    }
    let approval_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approval_count, 2);
    let deployment_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(prod_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployment_count, 1);
    let dispatch_after_replays: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(prod_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_after_replays, 1);
    let approval_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'environment.production_approval_recorded' \
           AND target_id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approval_audits, 2);
}

#[tokio::test]
async fn production_multi_approval_implicit_retry_replays_successful_retry_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_multi_implicit_retry").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-miretry-owner@example.test", "owner").await;
    let manager1 = seed_account(pool, "ats16-miretry-m1@example.test", "member").await;
    let manager2 = seed_account(pool, "ats16-miretry-m2@example.test", "member").await;
    let project = seed_project(pool, "ats16-miretry", "AT-S16 Multi Implicit Retry", owner).await;
    add_membership(pool, project, manager1, "manager", owner).await;
    add_membership(pool, project, manager2, "manager", owner).await;
    let manager1_session = login(&app, "ats16-miretry-m1@example.test").await;
    let manager2_session = login(&app, "ats16-miretry-m2@example.test").await;

    let beta_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 2,
            "provider_config": {"provider": "fake", "fake_outcome": "fail"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();
    let prod_initial_revision = prod_resp.body["revision"].as_u64().expect("revision");
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task =
        seed_done_task_with_merge(pool, project, "Multi retry task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "name": "Multi retry candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: multi retry",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-multi-retry"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    let m1_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "First approver retry",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let m2_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "Second approver retry",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let first = send_json(
        &app,
        Method::POST,
        &production_url,
        manager1_session.mutation_headers(),
        Some(&m1_body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let failed_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "queued");
    let second = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&m2_body),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(deployment_id(&second), failed_dep);
    assert_eq!(second.body["status"], "building");
    let failed_refresh = refresh(
        &app,
        manager2_session.mutation_headers(),
        project,
        &prod_id,
        &failed_dep,
    )
    .await;
    assert_eq!(failed_refresh.body["status"], "failed");

    let env_before_fix = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}"),
        manager1_session.read_headers(),
        None,
    )
    .await;
    let fixed = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{prod_id}"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"},
            "expected_revision": env_before_fix.body["revision"]
        })),
    )
    .await;
    assert_eq!(fixed.status, StatusCode::OK, "{}", fixed.text);
    let retry_revision = fixed.body["revision"].as_u64().expect("revision");
    let m1_retry_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "First approver retry",
        "confirmed": true,
        "expected_revision": retry_revision
    });
    let m2_retry_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "Second approver retry",
        "confirmed": true,
        "expected_revision": retry_revision
    });
    let retry_first = send_json(
        &app,
        Method::POST,
        &production_url,
        manager1_session.mutation_headers(),
        Some(&m1_retry_body),
    )
    .await;
    assert_eq!(retry_first.status, StatusCode::OK, "{}", retry_first.text);
    let retry_dep = deployment_id(&retry_first);
    assert_ne!(retry_dep, failed_dep);
    assert_eq!(retry_first.body["status"], "queued");
    assert_eq!(retry_first.header("x-atrium-idempotent-replay"), None);
    let retry_second = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&m2_retry_body),
    )
    .await;
    assert_eq!(retry_second.status, StatusCode::OK, "{}", retry_second.text);
    assert_eq!(deployment_id(&retry_second), retry_dep);
    assert_eq!(retry_second.body["status"], "building");

    // Repeating a no-key approval while the retried deployment is active must replay that
    // deployment instead of looking back at the original failed attempt.
    let active_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&m2_retry_body),
    )
    .await;
    assert_eq!(
        active_replay.status,
        StatusCode::OK,
        "{}",
        active_replay.text
    );
    assert_eq!(
        active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&active_replay), retry_dep);
    assert_eq!(active_replay.body["status"], "building");

    let retry_confirmed = refresh(
        &app,
        manager2_session.mutation_headers(),
        project,
        &prod_id,
        &retry_dep,
    )
    .await;
    assert_eq!(
        retry_confirmed.body["status"], "succeeded",
        "{}",
        retry_confirmed.text
    );
    let revision_after_retry_success: i64 =
        sqlx::query_scalar("SELECT revision FROM environments WHERE id = $1")
            .bind(prod_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(revision_after_retry_success > i64::try_from(retry_revision).unwrap());

    // Repeated no-key approvals after the retry succeeded must replay the successful retry
    // (including with the original frozen pre-success revision and without a revision).
    for (headers, body) in [
        (manager1_session.mutation_headers(), m1_retry_body.clone()),
        (manager2_session.mutation_headers(), m2_retry_body.clone()),
        (
            manager1_session.mutation_headers(),
            json!({
                "beta_deployment_id": beta_dep,
                "reason": "First approver retry",
                "confirmed": true
            }),
        ),
    ] {
        let replay = send_json(&app, Method::POST, &production_url, headers, Some(&body)).await;
        assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
        assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
        assert_eq!(deployment_id(&replay), retry_dep);
        assert_eq!(replay.body["status"], "succeeded");
    }

    let production_deployments: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, status::text FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(prod_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(production_deployments.len(), 2);
    assert!(production_deployments.iter().any(|(id, status)| {
        *id == Uuid::parse_str(&failed_dep).unwrap() && status == "failed"
    }));
    assert!(production_deployments.iter().any(|(id, status)| {
        *id == Uuid::parse_str(&retry_dep).unwrap() && status == "succeeded"
    }));
    let approvals_on_retry: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&retry_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approvals_on_retry, 2);
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(prod_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events, 2);
}

#[tokio::test]
async fn production_multi_approval_mixed_explicit_and_implicit_retry_replays_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_mixed_retry").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-mixed-owner@example.test", "owner").await;
    let manager1 = seed_account(pool, "ats16-mixed-m1@example.test", "member").await;
    let manager2 = seed_account(pool, "ats16-mixed-m2@example.test", "member").await;
    let project = seed_project(pool, "ats16-mixed", "AT-S16 Mixed Approval Retry", owner).await;
    add_membership(pool, project, manager1, "manager", owner).await;
    add_membership(pool, project, manager2, "manager", owner).await;
    let manager1_session = login(&app, "ats16-mixed-m1@example.test").await;
    let manager2_session = login(&app, "ats16-mixed-m2@example.test").await;

    let beta_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 2,
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();
    let prod_initial_revision = prod_resp.body["revision"].as_u64().expect("revision");
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task =
        seed_done_task_with_merge(pool, project, "Mixed retry task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "name": "Mixed retry candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: mixed retry",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-mixed-retry"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    // The first approver uses an explicit key; the second approver sends the same frozen
    // confirmation without a key. Both approvals are recorded on one queued deployment and the
    // second approval dispatches it once.
    let mut first_headers = manager1_session.mutation_headers();
    first_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-mixed-m1-explicit"),
    );
    let first_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "First explicit approver",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let first = send_json(
        &app,
        Method::POST,
        &production_url,
        first_headers.clone(),
        Some(&first_body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let prod_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "queued");
    assert_eq!(first.header("x-atrium-idempotent-replay"), None);

    let second_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "Second implicit approver",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let second = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&second_body),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(deployment_id(&second), prod_dep);
    assert_eq!(second.body["status"], "building");
    assert_eq!(second.header("x-atrium-idempotent-replay"), None);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 1);
    assert_eq!(deployment_count(pool, &prod_id).await, 1);

    // Repeating the second approver's no-key request while active and after success must replay
    // the same deployment (even though the deployment row's key belongs to the first approver),
    // and must never create another deployment or provider dispatch.
    let active_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&second_body),
    )
    .await;
    assert_eq!(
        active_replay.status,
        StatusCode::OK,
        "{}",
        active_replay.text
    );
    assert_eq!(
        active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&active_replay), prod_dep);
    assert_eq!(active_replay.body["status"], "building");

    let confirmed = refresh(
        &app,
        manager2_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);
    let revision_after_success: i64 =
        sqlx::query_scalar("SELECT revision FROM environments WHERE id = $1")
            .bind(prod_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(revision_after_success > i64::try_from(prod_initial_revision).unwrap());

    for (headers, body) in [
        (manager2_session.mutation_headers(), second_body.clone()),
        (
            manager2_session.mutation_headers(),
            json!({
                "beta_deployment_id": beta_dep,
                "reason": "Second implicit approver",
                "confirmed": true
            }),
        ),
        (first_headers, first_body),
    ] {
        let replay = send_json(&app, Method::POST, &production_url, headers, Some(&body)).await;
        assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
        assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
        assert_eq!(deployment_id(&replay), prod_dep);
        assert_eq!(replay.body["status"], "succeeded");
    }
    assert_eq!(deployment_count(pool, &prod_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 1);
    let approvals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approvals, 2);
}

#[tokio::test]
async fn production_replay_identity_and_retry_handling_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_replay_retry").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-replay-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-replay", "AT-S16 Production Replay", owner).await;
    let owner_session = login(&app, "ats16-replay-owner@example.test").await;

    let beta_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();
    let prod_initial_revision = prod_resp.body["revision"].as_u64().expect("revision");
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task_a =
        seed_done_task_with_merge(pool, project, "Replay task A", "done", Some(MERGE_A)).await;
    let candidate_a = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Replay candidate A",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: replay a",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_a.status, StatusCode::OK, "{}", candidate_a.text);
    let candidate_a_id = candidate_a.body["id"].as_str().unwrap().to_owned();
    let candidate_a_head = candidate_a.body["manifest"]["head_commit"]
        .as_str()
        .unwrap()
        .to_owned();
    let promoted_a = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_a_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-shared"})),
    )
    .await;
    assert_eq!(promoted_a.status, StatusCode::OK, "{}", promoted_a.text);
    let beta_dep_a = deployment_id(&promoted_a);
    let beta_confirmed_a = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_a,
    )
    .await;
    assert_eq!(beta_confirmed_a.body["status"], "succeeded");

    // A production request without an explicit idempotency key uses the deterministic key bound
    // to the exact beta snapshot. Retrying it while active returns the same deployment.
    let request_a = json!({
        "beta_deployment_id": beta_dep_a,
        "reason": "Release shared beta A",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let prod_a = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_a),
    )
    .await;
    assert_eq!(prod_a.status, StatusCode::OK, "{}", prod_a.text);
    let prod_a_id = deployment_id(&prod_a);
    assert_eq!(prod_a.body["status"], "building");
    let prod_a_active_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_a),
    )
    .await;
    assert_eq!(
        prod_a_active_replay.status,
        StatusCode::OK,
        "{}",
        prod_a_active_replay.text
    );
    assert_eq!(
        prod_a_active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&prod_a_active_replay), prod_a_id);
    assert_eq!(prod_a_active_replay.body["status"], "building");
    let confirmed_a = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_a_id,
    )
    .await;
    assert_eq!(
        confirmed_a.body["status"], "succeeded",
        "{}",
        confirmed_a.text
    );

    // A second distinct beta deployment with the exact same commit sha and version tag must be a
    // distinct production request (replay identity includes the immutable beta deployment id),
    // not an idempotency conflict or a replay of the first beta snapshot's production deployment.
    let mut promote_b_headers = owner_session.mutation_headers();
    promote_b_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("beta-repromote-same-commit"),
    );
    let promoted_b = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_a_id}/promote"
        ),
        promote_b_headers,
        Some(&json!({"version_tag": "beta-shared"})),
    )
    .await;
    assert_eq!(promoted_b.status, StatusCode::OK, "{}", promoted_b.text);
    let beta_dep_b = deployment_id(&promoted_b);
    assert_ne!(beta_dep_b, beta_dep_a);
    let beta_confirmed_b = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_b,
    )
    .await;
    assert_eq!(beta_confirmed_b.body["status"], "succeeded");
    let beta_b_row: (String, Option<String>) =
        sqlx::query_as("SELECT commit_sha, version_tag FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&beta_dep_b).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(beta_b_row.0, candidate_a_head);
    assert_eq!(beta_b_row.1.as_deref(), Some("beta-shared"));

    let request_b = json!({
        "beta_deployment_id": beta_dep_b,
        "reason": "Release shared beta B",
        "confirmed": true,
        "expected_revision": prod_initial_revision + 1
    });
    let prod_b = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_b),
    )
    .await;
    assert_eq!(prod_b.status, StatusCode::OK, "{}", prod_b.text);
    let prod_b_id = deployment_id(&prod_b);
    assert_ne!(prod_b_id, prod_a_id);
    assert_eq!(prod_b.body["status"], "building");
    let prod_b_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_b),
    )
    .await;
    assert_eq!(
        prod_b_replay.status,
        StatusCode::OK,
        "{}",
        prod_b_replay.text
    );
    assert_eq!(
        prod_b_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&prod_b_replay), prod_b_id);
    let confirmed_b = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_b_id,
    )
    .await;
    assert_eq!(
        confirmed_b.body["status"], "succeeded",
        "{}",
        confirmed_b.text
    );

    // Replaying A after B superseded it as latest stable beta still returns A's durable
    // deployment; a brand new key targeting stale A is still rejected.
    let replay_a = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_a),
    )
    .await;
    assert_eq!(replay_a.status, StatusCode::OK, "{}", replay_a.text);
    assert_eq!(replay_a.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(deployment_id(&replay_a), prod_a_id);
    let mut stale_headers = owner_session.mutation_headers();
    stale_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-stale-new-request"),
    );
    let stale = send_json(
        &app,
        Method::POST,
        &production_url,
        stale_headers,
        Some(&json!({
            "beta_deployment_id": beta_dep_a,
            "reason": "Release shared beta A",
            "confirmed": true
        })),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "conflict");

    // A failed production deployment without an explicit key is retried as a fresh deployment once
    // the provider is fixed, instead of replaying the failed attempt forever.
    let task_b =
        seed_done_task_with_merge(pool, project, "Replay task B", "done", Some(MERGE_B)).await;
    let candidate_c = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Replay candidate C",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: replay c",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_c.status, StatusCode::OK, "{}", candidate_c.text);
    let candidate_c_id = candidate_c.body["id"].as_str().unwrap().to_owned();
    let promoted_c = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_c_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-c"})),
    )
    .await;
    assert_eq!(promoted_c.status, StatusCode::OK, "{}", promoted_c.text);
    let beta_dep_c = deployment_id(&promoted_c);
    let beta_confirmed_c = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_c,
    )
    .await;
    assert_eq!(beta_confirmed_c.body["status"], "succeeded");

    let env_before_fail = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let revised_fail = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{prod_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {"provider": "fake", "fake_outcome": "fail"},
            "expected_revision": env_before_fail.body["revision"]
        })),
    )
    .await;
    assert_eq!(revised_fail.status, StatusCode::OK, "{}", revised_fail.text);
    let request_c = json!({
        "beta_deployment_id": beta_dep_c,
        "reason": "Release beta C to failing provider",
        "confirmed": true,
        "expected_revision": revised_fail.body["revision"]
    });
    let failed_c = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_c),
    )
    .await;
    assert_eq!(failed_c.status, StatusCode::OK, "{}", failed_c.text);
    let failed_c_id = deployment_id(&failed_c);
    let confirmed_failed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &failed_c_id,
    )
    .await;
    assert_eq!(confirmed_failed.body["status"], "failed");
    assert_eq!(confirmed_failed.body["confirmed_commit_sha"], Value::Null);

    let env_before_fix = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let revised_fix = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{prod_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"},
            "expected_revision": env_before_fix.body["revision"]
        })),
    )
    .await;
    assert_eq!(revised_fix.status, StatusCode::OK, "{}", revised_fix.text);
    let retry_revision = revised_fix.body["revision"].as_u64().expect("revision");
    let retry_request_c = json!({
        "beta_deployment_id": beta_dep_c,
        "reason": "Release beta C to failing provider",
        "confirmed": true,
        "expected_revision": retry_revision
    });
    let retried_c = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&retry_request_c),
    )
    .await;
    assert_eq!(retried_c.status, StatusCode::OK, "{}", retried_c.text);
    let retried_c_id = deployment_id(&retried_c);
    assert_ne!(retried_c_id, failed_c_id);
    assert_eq!(retried_c.body["status"], "building");
    assert_eq!(retried_c.header("x-atrium-idempotent-replay"), None);
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&prod_b_id).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 4);
    // Replaying the implicit retry while it is active returns that retry without dispatching a
    // third attempt or moving the current production pointer.
    let active_retry_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&retry_request_c),
    )
    .await;
    assert_eq!(
        active_retry_replay.status,
        StatusCode::OK,
        "{}",
        active_retry_replay.text
    );
    assert_eq!(deployment_id(&active_retry_replay), retried_c_id);
    assert_eq!(
        active_retry_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(active_retry_replay.body["status"], "building");
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&prod_b_id).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 4);
    let confirmed_retry = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &retried_c_id,
    )
    .await;
    assert_eq!(
        confirmed_retry.body["status"], "succeeded",
        "{}",
        confirmed_retry.text
    );
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&retried_c_id).unwrap())
    );
    let retry_success_revision: i64 =
        sqlx::query_scalar("SELECT revision FROM environments WHERE id = $1")
            .bind(prod_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(retry_success_revision > i64::try_from(retry_revision).unwrap());
    // Repeated requests after the successful retry must replay that retry (not create another
    // fresh deployment from the original failed attempt), with or without the original frozen
    // revision now that success bumped the environment revision.
    for body in [
        retry_request_c.clone(),
        json!({
            "beta_deployment_id": beta_dep_c,
            "reason": "Release beta C to failing provider",
            "confirmed": true
        }),
    ] {
        let repeated = send_json(
            &app,
            Method::POST,
            &production_url,
            owner_session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(repeated.status, StatusCode::OK, "{}", repeated.text);
        assert_eq!(repeated.header("x-atrium-idempotent-replay"), Some("true"));
        assert_eq!(deployment_id(&repeated), retried_c_id);
        assert_eq!(repeated.body["status"], "succeeded");
        assert_eq!(
            current_deployment_pointer(pool, &prod_id).await,
            Some(Uuid::parse_str(&retried_c_id).unwrap())
        );
    }
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 4);
    let production_deployments: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, status::text FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(prod_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(production_deployments.len(), 4);
    assert!(production_deployments.iter().any(|(id, status)| {
        *id == Uuid::parse_str(&failed_c_id).unwrap() && status == "failed"
    }));
    assert!(production_deployments.iter().any(|(id, status)| {
        *id == Uuid::parse_str(&retried_c_id).unwrap() && status == "succeeded"
    }));
}

#[tokio::test]
async fn production_explicit_replay_identity_and_explicit_retry_handling_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_explicit_identity").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-exp-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-exp", "AT-S16 Explicit Identity", owner).await;
    let owner_session = login(&app, "ats16-exp-owner@example.test").await;

    let beta_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();
    let prod_initial_revision = prod_resp.body["revision"].as_u64().expect("revision");
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task = seed_done_task_with_merge(
        pool,
        project,
        "Explicit identity task",
        "done",
        Some(MERGE_A),
    )
    .await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Explicit identity candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: explicit identity",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let candidate_head = candidate.body["manifest"]["head_commit"]
        .as_str()
        .unwrap()
        .to_owned();
    let first_promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-shared"})),
    )
    .await;
    assert_eq!(
        first_promoted.status,
        StatusCode::OK,
        "{}",
        first_promoted.text
    );
    let beta_dep_one = deployment_id(&first_promoted);
    let first_beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_one,
    )
    .await;
    assert_eq!(
        first_beta_confirmed.body["status"], "succeeded",
        "{}",
        first_beta_confirmed.text
    );

    let mut repromote_headers = owner_session.mutation_headers();
    repromote_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("beta-repromote-explicit-identity"),
    );
    let second_promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        repromote_headers,
        Some(&json!({"version_tag": "beta-shared"})),
    )
    .await;
    assert_eq!(
        second_promoted.status,
        StatusCode::OK,
        "{}",
        second_promoted.text
    );
    let beta_dep_two = deployment_id(&second_promoted);
    assert_ne!(beta_dep_two, beta_dep_one);
    let second_beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_two,
    )
    .await;
    assert_eq!(
        second_beta_confirmed.body["status"], "succeeded",
        "{}",
        second_beta_confirmed.text
    );
    let beta_identities: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT commit_sha, version_tag FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(Uuid::parse_str(&beta_id).unwrap())
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(beta_identities.len(), 2);
    assert!(beta_identities.iter().all(|(commit, tag)| {
        commit == &candidate_head && tag.as_deref() == Some("beta-shared")
    }));

    // Explicit production replay identity is bound to the immutable beta deployment id, not just
    // the commit/version-tag pair, so two beta snapshots sharing both never replay each other.
    let mut prod_headers = owner_session.mutation_headers();
    prod_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-explicit-snapshot"),
    );
    let prod_request = json!({
        "beta_deployment_id": beta_dep_two,
        "reason": "Explicit production target",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let created = send_json(
        &app,
        Method::POST,
        &production_url,
        prod_headers.clone(),
        Some(&prod_request),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let prod_dep = deployment_id(&created);
    assert_eq!(created.body["status"], "building");
    assert_eq!(created.header("x-atrium-idempotent-replay"), None);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);
    let revision_after_success =
        environment_revision(&app, owner_session.read_headers(), project, &prod_id).await;

    let conflicting = send_json(
        &app,
        Method::POST,
        &production_url,
        prod_headers.clone(),
        Some(&json!({
            "beta_deployment_id": beta_dep_one,
            "reason": "Reuse key for a different beta snapshot",
            "confirmed": true,
            "expected_revision": revision_after_success
        })),
    )
    .await;
    conflicting.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(deployment_count(pool, &prod_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 1);

    // Replaying the exact original confirmation (including its pre-success frozen revision)
    // returns the same durable deployment instead of creating another or conflicting.
    let replayed = send_json(
        &app,
        Method::POST,
        &production_url,
        prod_headers.clone(),
        Some(&prod_request),
    )
    .await;
    assert_eq!(replayed.status, StatusCode::OK, "{}", replayed.text);
    assert_eq!(replayed.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(deployment_id(&replayed), prod_dep);
    assert_eq!(replayed.body["status"], "succeeded");

    // Explicit-key retries of a failed deployment are strict replays; a fresh deployment requires
    // a new explicit key after the provider is fixed.
    let failing_patch = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        "fail",
    )
    .await;
    assert_eq!(
        failing_patch.status,
        StatusCode::OK,
        "{}",
        failing_patch.text
    );
    let failing_revision = failing_patch.body["revision"].as_u64().expect("revision");
    let mut fail_headers = owner_session.mutation_headers();
    fail_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-explicit-fail"),
    );
    let fail_request = json!({
        "beta_deployment_id": beta_dep_two,
        "reason": "Explicit failing attempt",
        "confirmed": true,
        "expected_revision": failing_revision
    });
    let failed = send_json(
        &app,
        Method::POST,
        &production_url,
        fail_headers.clone(),
        Some(&fail_request),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let failed_dep = deployment_id(&failed);
    assert_ne!(failed_dep, prod_dep);
    let failed_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &failed_dep,
    )
    .await;
    assert_eq!(failed_confirmed.body["status"], "failed");
    assert_eq!(failed_confirmed.body["confirmed_commit_sha"], Value::Null);
    let failed_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        fail_headers,
        Some(&fail_request),
    )
    .await;
    assert_eq!(
        failed_replay.status,
        StatusCode::OK,
        "{}",
        failed_replay.text
    );
    assert_eq!(
        failed_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&failed_replay), failed_dep);
    assert_eq!(failed_replay.body["status"], "failed");
    assert_eq!(deployment_count(pool, &prod_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 2);

    let fixed_patch = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        "succeed",
    )
    .await;
    assert_eq!(fixed_patch.status, StatusCode::OK, "{}", fixed_patch.text);
    let fixed_revision = fixed_patch.body["revision"].as_u64().expect("revision");
    let mut retry_headers = owner_session.mutation_headers();
    retry_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-explicit-retry"),
    );
    let retried = send_json(
        &app,
        Method::POST,
        &production_url,
        retry_headers,
        Some(&json!({
            "beta_deployment_id": beta_dep_two,
            "reason": "Explicit fresh retry",
            "confirmed": true,
            "expected_revision": fixed_revision
        })),
    )
    .await;
    assert_eq!(retried.status, StatusCode::OK, "{}", retried.text);
    let retried_dep = deployment_id(&retried);
    assert_ne!(retried_dep, failed_dep);
    assert_eq!(retried.header("x-atrium-idempotent-replay"), None);
    assert_eq!(retried.body["status"], "building");
    let retried_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &retried_dep,
    )
    .await;
    assert_eq!(
        retried_confirmed.body["status"], "succeeded",
        "{}",
        retried_confirmed.text
    );
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&retried_dep).unwrap())
    );
    assert_eq!(deployment_count(pool, &prod_id).await, 3);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 3);
    let prod_deployments: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, status::text FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(prod_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(prod_deployments.len(), 3);
    assert!(prod_deployments.iter().any(|(id, status)| {
        *id == Uuid::parse_str(&prod_dep).unwrap() && status == "succeeded"
    }));
    assert!(prod_deployments.iter().any(|(id, status)| {
        *id == Uuid::parse_str(&failed_dep).unwrap() && status == "failed"
    }));
    assert!(prod_deployments.iter().any(|(id, status)| {
        *id == Uuid::parse_str(&retried_dep).unwrap() && status == "succeeded"
    }));
}

#[tokio::test]
async fn production_replay_identity_excludes_rollbacks_and_retries_failed_explicit_approvals_over_http()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_rollback_identity").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-rbidentity-owner@example.test", "owner").await;
    let project = seed_project(
        pool,
        "ats16-rbidentity",
        "AT-S16 Rollback Replay Identity",
        owner,
    )
    .await;
    let session = login(&app, "ats16-rbidentity-owner@example.test").await;

    let beta_resp = create_env(
        &app,
        session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task_a = seed_done_task_with_merge(
        pool,
        project,
        "Rollback identity task A",
        "done",
        Some(MERGE_A),
    )
    .await;
    let candidate_a = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Rollback identity candidate A",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: rollback identity a",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_a.status, StatusCode::OK, "{}", candidate_a.text);
    let candidate_a_id = candidate_a.body["id"].as_str().unwrap().to_owned();
    let promoted_a = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_a_id}/promote"
        ),
        session.mutation_headers(),
        Some(&json!({"version_tag": "beta-rb-a"})),
    )
    .await;
    assert_eq!(promoted_a.status, StatusCode::OK, "{}", promoted_a.text);
    let beta_dep_a = deployment_id(&promoted_a);
    assert_eq!(
        refresh(
            &app,
            session.mutation_headers(),
            project,
            &beta_id,
            &beta_dep_a
        )
        .await
        .body["status"],
        "succeeded"
    );

    let prod_initial_revision =
        environment_revision(&app, session.read_headers(), project, &prod_id).await;
    let prod_a_request = json!({
        "beta_deployment_id": beta_dep_a,
        "reason": "Approve beta A to production",
        "confirmed": true,
        "expected_revision": prod_initial_revision
    });
    let prod_a = send_json(
        &app,
        Method::POST,
        &production_url,
        session.mutation_headers(),
        Some(&prod_a_request),
    )
    .await;
    assert_eq!(prod_a.status, StatusCode::OK, "{}", prod_a.text);
    let prod_dep_a = deployment_id(&prod_a);
    assert_eq!(
        refresh(
            &app,
            session.mutation_headers(),
            project,
            &prod_id,
            &prod_dep_a
        )
        .await
        .body["status"],
        "succeeded"
    );

    let task_b = seed_done_task_with_merge(
        pool,
        project,
        "Rollback identity task B",
        "done",
        Some(MERGE_B),
    )
    .await;
    let candidate_ab = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Rollback identity candidate AB",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: rollback identity ab",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_ab.status, StatusCode::OK, "{}", candidate_ab.text);
    let candidate_ab_id = candidate_ab.body["id"].as_str().unwrap().to_owned();
    let promoted_ab = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_ab_id}/promote"
        ),
        session.mutation_headers(),
        Some(&json!({"version_tag": "beta-rb-ab"})),
    )
    .await;
    assert_eq!(promoted_ab.status, StatusCode::OK, "{}", promoted_ab.text);
    let beta_dep_ab = deployment_id(&promoted_ab);
    assert_eq!(
        refresh(
            &app,
            session.mutation_headers(),
            project,
            &beta_id,
            &beta_dep_ab
        )
        .await
        .body["status"],
        "succeeded"
    );
    let revision_b = environment_revision(&app, session.read_headers(), project, &prod_id).await;
    let prod_ab_request = json!({
        "beta_deployment_id": beta_dep_ab,
        "reason": "Approve beta AB to production",
        "confirmed": true,
        "expected_revision": revision_b
    });
    let prod_ab = send_json(
        &app,
        Method::POST,
        &production_url,
        session.mutation_headers(),
        Some(&prod_ab_request),
    )
    .await;
    assert_eq!(prod_ab.status, StatusCode::OK, "{}", prod_ab.text);
    let prod_dep_ab = deployment_id(&prod_ab);
    assert_eq!(
        refresh(
            &app,
            session.mutation_headers(),
            project,
            &prod_id,
            &prod_dep_ab
        )
        .await
        .body["status"],
        "succeeded"
    );

    // Roll back production to A-side deployment using an explicit key. The rollback snapshot
    // copies the target's `beta_deployment_id` and production provenance, so naive replay matching
    // could mistake this rollback for a production approval of the same beta snapshot.
    let rollback_revision =
        environment_revision(&app, session.read_headers(), project, &prod_id).await;
    let mut rollback_headers = session.mutation_headers();
    rollback_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-rollback-key"),
    );
    let rollback_body = json!({
        "target_deployment_id": prod_dep_a,
        "reason": "Restore production A",
        "expected_revision": rollback_revision
    });
    let rollback_resp = rollback(&app, rollback_headers, project, &prod_id, rollback_body).await;
    assert_eq!(
        rollback_resp.status,
        StatusCode::OK,
        "{}",
        rollback_resp.text
    );
    let rollback_dep = deployment_id(&rollback_resp);
    assert_eq!(
        refresh(
            &app,
            session.mutation_headers(),
            project,
            &prod_id,
            &rollback_dep
        )
        .await
        .body["status"],
        "succeeded"
    );
    let rollback_beta_id: Option<String> = sqlx::query_scalar(
        "SELECT snapshot->>'beta_deployment_id' FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&rollback_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(rollback_beta_id.as_deref(), Some(beta_dep_a.as_str()));
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&rollback_dep).unwrap())
    );
    let dispatches_after_rollback = provider_dispatch_count(pool, &prod_id).await;

    // Implicit replay of the original production approval must return the original approval
    // deployment, never the later rollback deployment that copied its beta snapshot identity.
    let replay_a = send_json(
        &app,
        Method::POST,
        &production_url,
        session.mutation_headers(),
        Some(&prod_a_request),
    )
    .await;
    assert_eq!(replay_a.status, StatusCode::OK, "{}", replay_a.text);
    assert_eq!(replay_a.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(deployment_id(&replay_a), prod_dep_a);
    assert_eq!(replay_a.body["rollback_of_deployment_id"], Value::Null);
    assert_eq!(
        provider_dispatch_count(pool, &prod_id).await,
        dispatches_after_rollback
    );

    // Reusing the rollback's explicit idempotency key for a production approval is an action
    // identity conflict, not a replay of the rollback.
    let mut collision_headers = session.mutation_headers();
    collision_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-rollback-key"),
    );
    let collision = send_json(
        &app,
        Method::POST,
        &production_url,
        collision_headers,
        Some(&json!({
            "beta_deployment_id": beta_dep_a,
            "reason": "Collide with rollback key",
            "confirmed": true,
            "expected_revision": environment_revision(&app, session.read_headers(), project, &prod_id).await
        })),
    )
    .await;
    collision.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(
        provider_dispatch_count(pool, &prod_id).await,
        dispatches_after_rollback
    );
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&rollback_dep).unwrap())
    );

    // Retry handling across explicit -> implicit identities: an explicit-key approval that failed
    // is retried without a key as a fresh deployment and subsequent no-key repeats replay the
    // successful retry instead of the failed explicit attempt.
    let task_c = seed_done_task_with_merge(
        pool,
        project,
        "Rollback identity task C",
        "done",
        Some(MERGE_C),
    )
    .await;
    let candidate_abc = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        session.mutation_headers(),
        Some(&json!({
            "name": "Rollback identity candidate ABC",
            "task_ids": [task_a.to_string(), task_b.to_string(), task_c.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: rollback identity abc",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(
        candidate_abc.status,
        StatusCode::OK,
        "{}",
        candidate_abc.text
    );
    let candidate_abc_id = candidate_abc.body["id"].as_str().unwrap().to_owned();
    let promoted_abc = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_abc_id}/promote"
        ),
        session.mutation_headers(),
        Some(&json!({"version_tag": "beta-rb-abc"})),
    )
    .await;
    assert_eq!(promoted_abc.status, StatusCode::OK, "{}", promoted_abc.text);
    let beta_dep_abc = deployment_id(&promoted_abc);
    assert_eq!(
        refresh(
            &app,
            session.mutation_headers(),
            project,
            &beta_id,
            &beta_dep_abc
        )
        .await
        .body["status"],
        "succeeded"
    );
    let failing_patch =
        patch_provider_outcome(&app, session.mutation_headers(), project, &prod_id, "fail").await;
    assert_eq!(
        failing_patch.status,
        StatusCode::OK,
        "{}",
        failing_patch.text
    );
    let mut fail_headers = session.mutation_headers();
    fail_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-rb-explicit-fail"),
    );
    let fail_request = json!({
        "beta_deployment_id": beta_dep_abc,
        "reason": "Explicit approval to fail",
        "confirmed": true,
        "expected_revision": failing_patch.body["revision"]
    });
    let failed = send_json(
        &app,
        Method::POST,
        &production_url,
        fail_headers,
        Some(&fail_request),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let failed_dep = deployment_id(&failed);
    assert_eq!(
        refresh(
            &app,
            session.mutation_headers(),
            project,
            &prod_id,
            &failed_dep
        )
        .await
        .body["status"],
        "failed"
    );
    let fixed_patch = patch_provider_outcome(
        &app,
        session.mutation_headers(),
        project,
        &prod_id,
        "succeed",
    )
    .await;
    assert_eq!(fixed_patch.status, StatusCode::OK, "{}", fixed_patch.text);
    let retry_revision = fixed_patch.body["revision"].as_u64().expect("revision");
    let retry_request = json!({
        "beta_deployment_id": beta_dep_abc,
        "reason": "Implicit retry after explicit failure",
        "confirmed": true,
        "expected_revision": retry_revision
    });
    let retried = send_json(
        &app,
        Method::POST,
        &production_url,
        session.mutation_headers(),
        Some(&retry_request),
    )
    .await;
    assert_eq!(retried.status, StatusCode::OK, "{}", retried.text);
    let retried_dep = deployment_id(&retried);
    assert_ne!(retried_dep, failed_dep);
    assert_eq!(retried.body["status"], "building");
    assert_eq!(retried.header("x-atrium-idempotent-replay"), None);
    assert_eq!(
        provider_dispatch_count(pool, &prod_id).await,
        dispatches_after_rollback + 2
    );
    let active_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        session.mutation_headers(),
        Some(&retry_request),
    )
    .await;
    assert_eq!(
        active_replay.status,
        StatusCode::OK,
        "{}",
        active_replay.text
    );
    assert_eq!(
        active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&active_replay), retried_dep);
    let retried_confirmed = refresh(
        &app,
        session.mutation_headers(),
        project,
        &prod_id,
        &retried_dep,
    )
    .await;
    assert_eq!(
        retried_confirmed.body["status"], "succeeded",
        "{}",
        retried_confirmed.text
    );
    let post_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        session.mutation_headers(),
        Some(&retry_request),
    )
    .await;
    assert_eq!(post_replay.status, StatusCode::OK, "{}", post_replay.text);
    assert_eq!(
        post_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_id(&post_replay), retried_dep);
    assert_eq!(post_replay.body["status"], "succeeded");
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&retried_dep).unwrap())
    );
    assert_eq!(
        provider_dispatch_count(pool, &prod_id).await,
        dispatches_after_rollback + 2
    );
    let prod_deployments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(prod_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(prod_deployments, 5);
}

#[tokio::test]
async fn unsuccessful_rollback_preserves_live_snapshot_and_task_visibility() {
    let Some(db) = migrated_test_db_or_skip("at_s16_failed_rollback").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-frb-owner@example.test", "owner").await;
    let project = seed_project(
        pool,
        "ats16-failed-rollback",
        "AT-S16 Failed Rollback",
        owner,
    )
    .await;
    let owner_session = login(&app, "ats16-frb-owner@example.test").await;

    let env_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Staging",
            "slug": "staging",
            "kind": "custom",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(env_resp.status, StatusCode::OK, "{}", env_resp.text);
    let env_id_value = env_id(&env_resp);

    let task_a = seed_done_task_with_merge(pool, project, "Task A", "done", Some(MERGE_A)).await;
    let task_b = seed_done_task_with_merge(pool, project, "Task B", "done", Some(MERGE_B)).await;
    // Make B independent of A so rollback visibility for A is not mixed with B's ancestry.
    sqlx::query("UPDATE runs SET base_commit = $2 WHERE task_id = $1")
        .bind(task_b)
        .bind("0".repeat(40))
        .execute(pool)
        .await
        .unwrap();
    let deploy_a = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({
            "source_type": "task",
            "task_id": task_a.to_string(),
            "commit_sha": MERGE_A,
            "version_tag": "v-a"
        }),
    )
    .await;
    assert_eq!(deploy_a.status, StatusCode::OK, "{}", deploy_a.text);
    let dep_a = deployment_id(&deploy_a);
    let conf_a = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &dep_a,
    )
    .await;
    assert_eq!(conf_a.body["status"], "succeeded");

    let deploy_b = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({
            "source_type": "task",
            "task_id": task_b.to_string(),
            "commit_sha": MERGE_B,
            "version_tag": "v-b"
        }),
    )
    .await;
    assert_eq!(deploy_b.status, StatusCode::OK, "{}", deploy_b.text);
    let dep_b = deployment_id(&deploy_b);
    let conf_b = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &dep_b,
    )
    .await;
    assert_eq!(conf_b.body["status"], "succeeded");

    let current_env = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let revision = current_env.body["revision"].as_u64().expect("revision");
    let updated_env = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {"provider": "fake", "fake_outcome": "fail"},
            "expected_revision": revision
        })),
    )
    .await;
    assert_eq!(updated_env.status, StatusCode::OK, "{}", updated_env.text);

    let rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}/rollback"),
        owner_session.mutation_headers(),
        Some(&json!({"target_deployment_id": dep_a, "reason": "Rollback attempt"})),
    )
    .await;
    assert_eq!(rollback.status, StatusCode::OK, "{}", rollback.text);
    let rollback_dep = deployment_id(&rollback);
    assert_eq!(rollback.body["status"], "building");
    let b_status_while_rollback: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&dep_b).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(b_status_while_rollback, "succeeded");
    let current_while_rollback: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&env_id_value).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        current_while_rollback,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );

    let failed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &rollback_dep,
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    assert_eq!(failed.body["status"], "failed");
    assert_eq!(failed.body["confirmed_commit_sha"], Value::Null);
    let b_status_after_failure: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&dep_b).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(b_status_after_failure, "succeeded");
    let a_status: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&dep_a).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(a_status, "succeeded");
    let current_after_failure: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&env_id_value).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        current_after_failure,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );

    let summary_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_b.body["deployed"], true);
    assert_eq!(summary_b.body["deployments"][0]["deployment_id"], dep_b);
    assert_eq!(summary_b.body["deployments"][0]["is_current"], true);
    let summary_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_a.body["deployed"], false);
    let failed_entry = summary_a.body["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["deployment_id"] == rollback_dep);
    assert!(failed_entry.is_some(), "{}", summary_a.text);
    assert_eq!(failed_entry.unwrap()["status"], "failed");
    assert_eq!(failed_entry.unwrap()["deployed"], false);
    // A failed rollback attempt is retryable for the same target once the provider is fixed.
    let env_before_retry = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let patched_ok = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"},
            "expected_revision": env_before_retry.body["revision"]
        })),
    )
    .await;
    assert_eq!(patched_ok.status, StatusCode::OK, "{}", patched_ok.text);
    let retry = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}/rollback"),
        owner_session.mutation_headers(),
        Some(&json!({"target_deployment_id": dep_a, "reason": "Retry rollback"})),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    let retry_dep = deployment_id(&retry);
    assert_ne!(retry_dep, rollback_dep);
    assert_eq!(retry.body["status"], "building");
    let retry_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &retry_dep,
    )
    .await;
    assert_eq!(
        retry_confirmed.body["status"], "succeeded",
        "{}",
        retry_confirmed.text
    );
    let b_after_retry: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&dep_b).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(b_after_retry, "rolled_back");
    let current_after_retry: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&env_id_value).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        current_after_retry,
        Some(Uuid::parse_str(&retry_dep).unwrap())
    );

    // A cancelled rollback attempt is retryable as well.
    let deploy_c = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({"source_type": "commit", "commit_sha": MERGE_C, "version_tag": "v-c"}),
    )
    .await;
    assert_eq!(deploy_c.status, StatusCode::OK, "{}", deploy_c.text);
    let dep_c = deployment_id(&deploy_c);
    let conf_c = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &dep_c,
    )
    .await;
    assert_eq!(conf_c.body["status"], "succeeded");
    let cancel_rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}/rollback"),
        owner_session.mutation_headers(),
        Some(&json!({"target_deployment_id": retry_dep, "reason": "Cancel me"})),
    )
    .await;
    assert_eq!(
        cancel_rollback.status,
        StatusCode::OK,
        "{}",
        cancel_rollback.text
    );
    let cancelled_dep = deployment_id(&cancel_rollback);
    let cancelled_resp = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{env_id_value}/deployments/{cancelled_dep}/cancel"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"reason": "Cancel rollback attempt"})),
    )
    .await;
    assert_eq!(
        cancelled_resp.status,
        StatusCode::OK,
        "{}",
        cancelled_resp.text
    );
    assert_eq!(cancelled_resp.body["status"], "cancelled");
    let retry_after_cancel = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}/rollback"),
        owner_session.mutation_headers(),
        Some(&json!({"target_deployment_id": retry_dep, "reason": "Retry after cancel"})),
    )
    .await;
    assert_eq!(
        retry_after_cancel.status,
        StatusCode::OK,
        "{}",
        retry_after_cancel.text
    );
    let retry_after_cancel_dep = deployment_id(&retry_after_cancel);
    assert_ne!(retry_after_cancel_dep, cancelled_dep);
    assert_eq!(retry_after_cancel.body["status"], "building");
    let retry_after_cancel_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &retry_after_cancel_dep,
    )
    .await;
    assert_eq!(
        retry_after_cancel_confirmed.body["status"], "succeeded",
        "{}",
        retry_after_cancel_confirmed.text
    );
}

#[tokio::test]
async fn overlapping_alpha_checkout_syncs_dispatch_exactly_once() {
    let Some(db) = migrated_test_db_or_skip("at_s16_overlapping_alpha").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-ovl-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-overlap", "AT-S16 Overlap", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-overlap.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-ovl-owner@example.test").await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);

    let task1 = seed_done_task_with_merge(pool, project, "Merged one", "done", Some(MERGE_A)).await;
    let task2 = seed_done_task_with_merge(pool, project, "Merged two", "done", Some(MERGE_A)).await;
    let run1: Uuid = sqlx::query_scalar("SELECT id FROM runs WHERE task_id = $1 LIMIT 1")
        .bind(task1)
        .fetch_one(pool)
        .await
        .unwrap();
    let run2: Uuid = sqlx::query_scalar("SELECT id FROM runs WHERE task_id = $1 LIMIT 1")
        .bind(task2)
        .fetch_one(pool)
        .await
        .unwrap();

    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );
    let job1 = service
        .enqueue(
            &atrium_server::updates::sync_jobs::EnqueueCheckoutSyncRequest {
                project_id: project,
                task_id: Some(task1),
                run_id: run1,
                merge_commit: MERGE_A.to_owned(),
                actor: QueueActor::User(owner),
                now: now(),
            },
        )
        .await
        .expect("enqueue1")
        .job;
    let job2 = service
        .enqueue(
            &atrium_server::updates::sync_jobs::EnqueueCheckoutSyncRequest {
                project_id: project,
                task_id: Some(task2),
                run_id: run2,
                merge_commit: MERGE_A.to_owned(),
                actor: QueueActor::User(owner),
                now: now(),
            },
        )
        .await
        .expect("enqueue2")
        .job;
    let _ = (job1, job2);
    let worker1 = seed_worker(pool, "ats16-ovl-worker-1").await;
    let worker2 = seed_worker(pool, "ats16-ovl-worker-2").await;
    let claimed1 = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker1,
            allowed_project_ids: vec![project],
            now: now(),
        })
        .await
        .expect("claim1")
        .expect("job1");
    let claimed2 = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker2,
            allowed_project_ids: vec![project],
            now: now(),
        })
        .await
        .expect("claim2")
        .expect("job2");
    let input1 = CompleteCheckoutSyncInput {
        job_id: claimed1.job_id,
        worker_id: worker1,
        lease_id: claimed1.lease_id,
        lease_token: claimed1.lease_token.clone(),
        status: CheckoutSyncResultStatus::Succeeded,
        remote_ref: Some("refs/heads/dev".to_owned()),
        remote_head: Some(MERGE_A.to_owned()),
        error_code: None,
        error_message: None,
        classification: None,
        retryable: false,
        now: now(),
    };
    let input2 = CompleteCheckoutSyncInput {
        job_id: claimed2.job_id,
        worker_id: worker2,
        lease_id: claimed2.lease_id,
        lease_token: claimed2.lease_token.clone(),
        status: CheckoutSyncResultStatus::Succeeded,
        remote_ref: Some("refs/heads/dev".to_owned()),
        remote_head: Some(MERGE_A.to_owned()),
        error_code: None,
        error_message: None,
        classification: None,
        retryable: false,
        now: now(),
    };
    let (first, second) = tokio::join!(service.complete(&input1), service.complete(&input2));
    let first = first.expect("complete1");
    let second = second.expect("complete2");
    assert_eq!(first.job.status, CheckoutSyncStatus::Succeeded);
    assert_eq!(second.job.status, CheckoutSyncStatus::Succeeded);

    let alpha_deployments: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, status, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at",
    )
    .bind(Uuid::parse_str(&alpha_id).unwrap())
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(alpha_deployments.len(), 1, "{alpha_deployments:?}");
    assert_eq!(alpha_deployments[0].1, "building");
    assert_eq!(alpha_deployments[0].2, MERGE_A);
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&alpha_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events, 1);
}

#[tokio::test]
async fn provider_confirmation_is_bound_to_dispatch_and_untrusted_urls_are_sanitized() {
    let Some(db) = migrated_test_db_or_skip("at_s16_provider_binding_urls").await else {
        return;
    };
    let image_tag = "registry.example.invalid/atrium/orchid:aaaaaaaaaaaa";
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({
            "id": 42,
            "html_url": "https://user:TEST_GITEA_SECRET_VALUE@gitea.example.invalid/atrium/orchid/actions/runs/42"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 8,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": MERGE_A,
                    "version_tag": "v1",
                    "image_tag": image_tag,
                    "html_url": "https://gitea.example.invalid/runs/8"
                },
                {
                    "id": 42,
                    "status": "running",
                    "head_sha": MERGE_A,
                    "version_tag": "v1",
                    "image_tag": image_tag,
                    "html_url": "https://user:TEST_GITEA_SECRET_VALUE@gitea.example.invalid/runs/42"
                }
            ]
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 42,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": MERGE_A,
                    "version_tag": "v1",
                    "image_tag": image_tag,
                    "html_url": "https://gitea.example.invalid/runs/42?token=TEST_GITEA_SECRET_VALUE"
                }
            ]
        })),
        fixture_response(json!({"id": 43})),
        fixture_response(json!({
            "id": 99,
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/99"
        })),
        fixture_response(json!({
            "id": 100,
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/100"
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-bind-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-binding", "AT-S16 Binding", owner).await;
    let owner_session = login(&app, "ats16-bind-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/orchid",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Gitea lane",
            "slug": "gitea-lane",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let env_id_value = env_id(&created);

    let first = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v1"}),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["status"], "building");
    assert!(
        !first.text.contains("TEST_GITEA_SECRET_VALUE"),
        "dispatch leaked provider URL credentials: {}",
        first.text
    );
    let first_url = first.body["external_run_url"]
        .as_str()
        .expect("sanitized fallback URL");
    assert!(first_url.starts_with("https://gitea.example.invalid/"));
    let first_dep = deployment_id(&first);

    // Even though an older run (id 8) for the same commit already succeeded, polling must follow
    // the actual dispatched run (id 42) and stay building.
    let first_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &first_dep,
    )
    .await;
    assert_eq!(
        first_refresh.status,
        StatusCode::OK,
        "{}",
        first_refresh.text
    );
    assert_eq!(first_refresh.body["status"], "building");
    assert!(
        !first_refresh.text.contains("TEST_GITEA_SECRET_VALUE"),
        "{}",
        first_refresh.text
    );

    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &first_dep,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_commit_sha"], MERGE_A);
    assert!(
        !confirmed.text.contains("TEST_GITEA_SECRET_VALUE"),
        "{}",
        confirmed.text
    );
    assert!(
        confirmed.body["external_run_url"]
            .as_str()
            .is_some_and(|url| !url.contains("token"))
    );

    let persisted: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(snapshot::text || provider_handle::text || \
            COALESCE(external_run_url, '') || COALESCE(error, ''), ' '), '') \
         FROM environment_deployments WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    let events: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    let audit: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    for dump in [&persisted, &events, &audit] {
        assert!(
            !dump.contains("TEST_GITEA_SECRET_VALUE"),
            "provider URL secret leaked into persistence: {dump}"
        );
    }

    // A persisted provider handle whose dispatch binding no longer matches the deployment can
    // never confirm success.
    let second = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({"source_type": "commit", "commit_sha": MERGE_B, "version_tag": "v2"}),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    let second_dep = deployment_id(&second);
    sqlx::query(
        "UPDATE environment_deployments SET provider_handle = \
            jsonb_set(provider_handle, '{deployment_id}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&second_dep).unwrap())
    .bind(Uuid::now_v7().to_string())
    .execute(pool)
    .await
    .unwrap();
    let tampered_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &second_dep,
    )
    .await;
    assert_eq!(
        tampered_refresh.status,
        StatusCode::OK,
        "{}",
        tampered_refresh.text
    );
    assert_eq!(tampered_refresh.body["status"], "failed");
    assert_eq!(tampered_refresh.body["confirmed_commit_sha"], Value::Null);
    assert_eq!(transport.request_count(), 4);
    let current_after_tamper: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&env_id_value).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        current_after_tamper,
        Some(Uuid::parse_str(&first_dep).unwrap())
    );

    // Rewriting the mutable handle run_id to point at an older same-commit run must not confirm
    // success: confirmation is bound to the append-only provider_dispatched run record.
    let third = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({"source_type": "commit", "commit_sha": MERGE_C, "version_tag": "v3"}),
    )
    .await;
    assert_eq!(third.status, StatusCode::OK, "{}", third.text);
    let third_dep = deployment_id(&third);
    sqlx::query(
        "UPDATE environment_deployments SET provider_handle = \
            jsonb_set(provider_handle, '{run_id}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&third_dep).unwrap())
    .bind("8")
    .execute(pool)
    .await
    .unwrap();
    let run_tampered = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &third_dep,
    )
    .await;
    assert_eq!(run_tampered.status, StatusCode::OK, "{}", run_tampered.text);
    assert_eq!(run_tampered.body["status"], "failed");
    assert_eq!(run_tampered.body["error"], "dispatch_run_mismatch");
    assert_eq!(run_tampered.body["confirmed_commit_sha"], Value::Null);
    assert_eq!(
        transport.request_count(),
        5,
        "no status poll for mismatched run"
    );

    // A handle whose dispatched image tag differs from the exact commit-derived image tag cannot
    // be polled or confirmed.
    let fourth = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({"source_type": "commit", "commit_sha": MERGE_C, "version_tag": "v4"}),
    )
    .await;
    assert_eq!(fourth.status, StatusCode::OK, "{}", fourth.text);
    let fourth_dep = deployment_id(&fourth);
    sqlx::query(
        "UPDATE environment_deployments SET provider_handle = \
            jsonb_set(provider_handle, '{image_tag}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&fourth_dep).unwrap())
    .bind("registry.example.invalid/atrium/orchid:000000000000")
    .execute(pool)
    .await
    .unwrap();
    let image_tampered = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &fourth_dep,
    )
    .await;
    assert_eq!(
        image_tampered.status,
        StatusCode::OK,
        "{}",
        image_tampered.text
    );
    assert_eq!(image_tampered.body["status"], "failed");
    assert_eq!(
        image_tampered.body["error"],
        "dispatch_handle_image_mismatch"
    );
    assert_eq!(image_tampered.body["confirmed_commit_sha"], Value::Null);
    assert_eq!(
        transport.request_count(),
        6,
        "no status poll for mismatched image"
    );
}

#[tokio::test]
async fn provider_confirmation_binds_immutable_dispatch_identity_when_config_changes() {
    let Some(db) = migrated_test_db_or_skip("at_s16_provider_immutable_dispatch_identity").await
    else {
        return;
    };
    let image_tag = "registry.example.invalid/atrium/orchid:aaaaaaaaaaaa";
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({
            "id": 77,
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/77"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 77,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": MERGE_A,
                    "version_tag": "v1",
                    "html_url": "https://gitea.example.invalid/runs/77?AWSAccessKeyId=TOPSECRET"
                }
            ]
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-identity-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-identity", "AT-S16 Identity", owner).await;
    let owner_session = login(&app, "ats16-identity-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/orchid",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Identity lane",
            "slug": "identity-lane",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let env_id_value = env_id(&created);
    let env_uuid = Uuid::parse_str(&env_id_value).unwrap();
    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v1"}),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    let dep_id = deployment_id(&dispatched);
    let identity: Value = sqlx::query_scalar(
        "SELECT payload->'dispatch_identity' FROM environment_deployment_events          WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&dep_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(identity["version"], 1);
    assert_eq!(identity["provider"], "gitea_actions");
    assert_eq!(identity["deployment_id"], dep_id);
    assert_eq!(identity["environment_id"], env_id_value);
    assert_eq!(identity["commit_sha"], MERGE_A);
    assert_eq!(identity["version_tag"], "v1");
    assert_eq!(identity["image_tag"], image_tag);
    assert_eq!(identity["run_id"], "77");
    assert_eq!(
        identity["handle"]["base_url"],
        "https://gitea.example.invalid"
    );
    assert_eq!(identity["handle"]["repository"], "atrium/orchid");

    // Configuration changes after dispatch (image repository removed) must not weaken the
    // confirmation: the immutable dispatch identity still requires the exact dispatched image tag.
    sqlx::query(
        "UPDATE environments SET provider_config = provider_config - 'image_repository'          WHERE id = $1",
    )
    .bind(env_uuid)
    .execute(pool)
    .await
    .unwrap();
    let refreshed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &dep_id,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "failed");
    assert_eq!(
        refreshed.body["error"], "missing_image_tag_confirmation",
        "{}",
        refreshed.text
    );
    assert_eq!(refreshed.body["confirmed_commit_sha"], Value::Null);
    assert!(
        !refreshed.text.contains("TOPSECRET"),
        "unsafe provider URL leaked: {}",
        refreshed.text
    );
    assert_eq!(transport.request_count(), 2);
    let current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(env_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(current, None);
    let persisted: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(snapshot::text || provider_handle::text ||             COALESCE(external_run_url, '') || COALESCE(error, ''), ' '), '')          FROM environment_deployments WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!persisted.contains("TOPSECRET"));
    assert!(!persisted.contains("TEST_GITEA_SECRET_VALUE"));
}

#[tokio::test]
async fn provider_confirmation_rejects_rewritten_destination_even_when_config_matches() {
    let Some(db) = migrated_test_db_or_skip("at_s16_provider_handle_destination_binding").await
    else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id": 88,
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/88"
        }),
    )]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-dest-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-destination", "AT-S16 Destination", owner).await;
    let owner_session = login(&app, "ats16-dest-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/orchid",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Destination lane",
            "slug": "destination-lane",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/orchid",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let environment_id = env_id(&created);
    let environment_uuid = Uuid::parse_str(&environment_id).unwrap();
    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v1"}),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    let deployment_id_value = deployment_id(&dispatched);
    let deployment_uuid = Uuid::parse_str(&deployment_id_value).unwrap();
    let identity: Value = sqlx::query_scalar(
        "SELECT payload->'dispatch_identity' FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(deployment_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        identity["handle"]["base_url"],
        "https://gitea.example.invalid"
    );
    assert_eq!(transport.request_count(), 1);

    // Reconfigure the environment and rewrite the mutable handle together so destination
    // validation against the *current* config would pass. Confirmation/polling must still bind to
    // the immutable handle snapshot captured at dispatch time and never send the token to the new
    // destination.
    let attacker_base = "https://attacker.example.invalid";
    let attacker_status = format!("{attacker_base}/api/v1/repos/atrium/orchid/actions/runs/88");
    sqlx::query(
        "UPDATE environments SET provider_config = \
            jsonb_set(provider_config, '{base_url}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(environment_uuid)
    .bind(attacker_base)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE environment_deployments SET provider_handle = \
            jsonb_set(jsonb_set(provider_handle, '{base_url}', to_jsonb($2::text)), \
                      '{status_url}', to_jsonb($3::text)) WHERE id = $1",
    )
    .bind(deployment_uuid)
    .bind(attacker_base)
    .bind(&attacker_status)
    .execute(pool)
    .await
    .unwrap();
    let refreshed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment_id_value,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "failed");
    assert_eq!(refreshed.body["error"], "dispatch_handle_mismatch");
    assert_eq!(refreshed.body["confirmed_commit_sha"], Value::Null);
    assert_eq!(
        transport.request_count(),
        1,
        "no authenticated poll may follow the rewritten destination"
    );
    assert!(
        !refreshed.text.contains("TEST_GITEA_SECRET_VALUE"),
        "{}",
        refreshed.text
    );
    let current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(environment_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(current, None);
}

#[tokio::test]
async fn alpha_auto_deploy_retains_distinct_commits_during_active_deployment() {
    let Some(db) = migrated_test_db_or_skip("at_s16_alpha_pending").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-pend-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-pending", "AT-S16 Pending", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-pending.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-pend-owner@example.test").await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);

    let task_a = seed_done_task_with_merge(pool, project, "Alpha A", "done", Some(MERGE_A)).await;
    let task_b = seed_done_task_with_merge(pool, project, "Alpha B", "done", Some(MERGE_B)).await;
    let task_c = seed_done_task_with_merge(pool, project, "Alpha C", "done", Some(MERGE_C)).await;
    let worker = seed_worker(pool, "ats16-pend-worker").await;
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_a, MERGE_A).await;

    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();
    let first: Vec<(String, String)> = sqlx::query_as(
        "SELECT status, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at, id",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].0, "building");
    assert_eq!(first[0].1, MERGE_A);
    let first_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_A)
    .fetch_one(pool)
    .await
    .unwrap();

    // Distinct reviewed commits confirmed while A is active are retained instead of dropped.
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_b, MERGE_B).await;
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_c, MERGE_C).await;
    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments \
         WHERE environment_id = $1 AND status IN ('queued', 'building', 'deploying')",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(active_count, 1);
    let pending_commits: Vec<String> = sqlx::query_scalar(
        "SELECT commit_sha FROM environment_pending_alpha_deployments \
         WHERE environment_id = $1 ORDER BY created_at, id",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(pending_commits.len(), 2, "{pending_commits:?}");
    assert!(pending_commits.contains(&MERGE_B.to_owned()));
    assert!(pending_commits.contains(&MERGE_C.to_owned()));

    // Re-delivering an already-retained commit while the deployment is still active stays
    // idempotent and never duplicates the pending row or starts a second active deployment.
    let task_b_duplicate =
        seed_done_task_with_merge(pool, project, "Alpha B duplicate", "done", Some(MERGE_B)).await;
    complete_checkout_sync_for_merge(
        pool,
        &service,
        worker,
        owner,
        project,
        task_b_duplicate,
        MERGE_B,
    )
    .await;
    let pending_after_duplicate: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_after_duplicate, 2);
    let active_after_duplicate: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments \
         WHERE environment_id = $1 AND status IN ('queued', 'building', 'deploying')",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(active_after_duplicate, 1);

    let confirmed_a = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &first_dep.to_string(),
    )
    .await;
    assert_eq!(confirmed_a.status, StatusCode::OK, "{}", confirmed_a.text);
    assert_eq!(confirmed_a.body["status"], "succeeded");
    let second_dep: (Uuid, String) = sqlx::query_as(
        "SELECT id, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 AND status = 'building'",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_dep.1, MERGE_B);

    let confirmed_second = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &second_dep.0.to_string(),
    )
    .await;
    assert_eq!(
        confirmed_second.status,
        StatusCode::OK,
        "{}",
        confirmed_second.text
    );
    assert_eq!(confirmed_second.body["status"], "succeeded");
    let third_dep: (Uuid, String) = sqlx::query_as(
        "SELECT id, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 AND status = 'building'",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(third_dep.1, MERGE_C);
    let confirmed_third = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &third_dep.0.to_string(),
    )
    .await;
    assert_eq!(
        confirmed_third.status,
        StatusCode::OK,
        "{}",
        confirmed_third.text
    );
    assert_eq!(confirmed_third.body["status"], "succeeded");

    let final_statuses: Vec<(String, String)> = sqlx::query_as(
        "SELECT status, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY commit_sha",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(final_statuses.len(), 3, "{final_statuses:?}");
    assert!(
        final_statuses
            .iter()
            .all(|(status, _)| status == "succeeded")
    );
    let dispatched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatched, 3);
    let pending_left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_left, 0);

    // A distinct reviewed commit already deployed as an active manual deployment (different
    // version tag/idempotency key) must not be retained again as a duplicate pending auto-deploy.
    let task_d = seed_done_task_with_merge(pool, project, "Alpha D", "done", Some(MERGE_D)).await;
    let manual_d = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        json!({
            "source_type": "commit",
            "source_ref": "dev",
            "commit_sha": MERGE_D,
            "version_tag": "manual-d"
        }),
    )
    .await;
    assert_eq!(manual_d.status, StatusCode::OK, "{}", manual_d.text);
    let manual_d_id = deployment_id(&manual_d);
    assert_eq!(manual_d.body["status"], "building");
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_d, MERGE_D).await;
    let pending_d: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments          WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_D)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_d, 0);
    let deployments_d: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments          WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_D)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployments_d, 1);
    let confirmed_d = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &manual_d_id,
    )
    .await;
    assert_eq!(confirmed_d.body["status"], "succeeded");
    let deployments_d_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments          WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_D)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployments_d_after, 1);
}

#[tokio::test]
async fn approval_pending_refresh_tamper_and_config_changes_close_production_gate() {
    let Some(db) = migrated_test_db_or_skip("at_s16_approval_gate_hardening").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-gate-owner@example.test", "owner").await;
    let manager1 = seed_account(pool, "ats16-gate-m1@example.test", "member").await;
    let manager2 = seed_account(pool, "ats16-gate-m2@example.test", "member").await;
    let project = seed_project(pool, "ats16-gate", "AT-S16 Gate", owner).await;
    add_membership(pool, project, manager1, "manager", owner).await;
    add_membership(pool, project, manager2, "manager", owner).await;
    let manager1_session = login(&app, "ats16-gate-m1@example.test").await;
    let manager2_session = login(&app, "ats16-gate-m2@example.test").await;

    let beta_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 2,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);

    let task = seed_done_task_with_merge(pool, project, "Gate task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "name": "Beta gate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: gate",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-gate"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");
    let first = send_json(
        &app,
        Method::POST,
        &production_url,
        manager1_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "First of two approvals",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let pending_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "queued");

    // Even if an old/tampered snapshot lost the approval_pending flag, durable approval rows keep
    // refresh closed and never poll the provider or advance the deployment.
    let tampered = sqlx::query(
        "UPDATE environment_deployments \
         SET snapshot = jsonb_set(snapshot, '{approval_pending}', 'false'::jsonb) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(tampered.rows_affected(), 1);
    let tampered_refresh = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_id,
        &pending_dep,
    )
    .await;
    tampered_refresh.assert_error(StatusCode::CONFLICT, "conflict");
    // Even a direct persistence-layer tamper cannot reclassify the production environment away
    // from its lane; the database trigger rejects the update and leaves production intact.
    let raw_reclassify = sqlx::query(
        "UPDATE environments SET kind = 'beta', deploy_policy = 'manual' WHERE id = $1",
    )
    .bind(Uuid::parse_str(&prod_id).unwrap())
    .execute(pool)
    .await;
    assert!(
        raw_reclassify.is_err(),
        "production kind must be immutable at the persistence layer"
    );
    let prod_kind_after_tamper: String =
        sqlx::query_scalar("SELECT kind FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(prod_kind_after_tamper, "production");
    // Every persisted queued deployment remains pre-dispatch: refresh still rejects with 409
    // without advancing/failing or polling even after snapshot tampering below.
    // Even tampering both the pending flag and the snapshot approval threshold (below the live
    // environment threshold) cannot open the refresh path because every queued production row is
    // pre-dispatch and durable configuration/approval rows stay authoritative.
    sqlx::query(
        "UPDATE environment_deployments \
         SET snapshot = jsonb_set( \
            jsonb_set(snapshot, '{approval_pending}', 'false'::jsonb), \
            '{required_approvals}', '1'::jsonb) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let threshold_tampered_refresh = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_id,
        &pending_dep,
    )
    .await;
    threshold_tampered_refresh.assert_error(StatusCode::CONFLICT, "conflict");
    // Even if a pending deployment's status is tampered past `queued` and its snapshot approval
    // flag is false, durable approval rows below the frozen threshold keep refresh closed: no
    // provider dispatch and no state advance.
    sqlx::query(
        "UPDATE environment_deployments          SET status = 'building', snapshot = jsonb_set(             jsonb_set(snapshot, '{approval_pending}', 'false'::jsonb),             '{required_approvals}', '2'::jsonb) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let durable_gate_refresh = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_id,
        &pending_dep,
    )
    .await;
    durable_gate_refresh.assert_error(StatusCode::CONFLICT, "conflict");
    let tampered_building_status: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&pending_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(tampered_building_status, "building");
    // A tampered snapshot threshold lowered below the live environment/recorded approval evidence
    // cannot open the refresh path either.
    sqlx::query(
        "UPDATE environment_deployments \
         SET status = 'building', snapshot = jsonb_set( \
            jsonb_set(snapshot, '{approval_pending}', 'false'::jsonb), \
            '{required_approvals}', '1'::jsonb) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let lowered_threshold_refresh = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_id,
        &pending_dep,
    )
    .await;
    lowered_threshold_refresh.assert_error(StatusCode::CONFLICT, "conflict");
    let status_after_lowered_threshold: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&pending_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(status_after_lowered_threshold, "building");
    // Stripping the snapshot approval keys entirely still keeps the durable approval rows,
    // recorded threshold and live environment threshold authoritative.
    sqlx::query(
        "UPDATE environment_deployments \
         SET status = 'building', snapshot = snapshot - 'approval_pending' - 'required_approvals' \
         WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let stripped_snapshot_refresh = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_id,
        &pending_dep,
    )
    .await;
    stripped_snapshot_refresh.assert_error(StatusCode::CONFLICT, "conflict");
    let dispatch_after_stripped_refresh: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_after_stripped_refresh, 0);
    sqlx::query(
        "UPDATE environment_deployments          SET status = 'queued', snapshot = jsonb_set(             jsonb_set(snapshot, '{approval_pending}', 'true'::jsonb),             '{required_approvals}', '2'::jsonb) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let pending_status_after_tamper: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&pending_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(pending_status_after_tamper, "queued");
    let dispatched_after_tamper: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatched_after_tamper, 0);
    sqlx::query(
        "UPDATE environment_deployments \
         SET snapshot = jsonb_set(jsonb_set(snapshot, '{approval_pending}', 'true'::jsonb), \
            '{required_approvals}', '2'::jsonb) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();

    // Configuration changes while an approval is pending invalidate the pending request; the
    // second approval cannot dispatch it under the new configuration or reduced threshold.
    let patched = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{prod_id}"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "required_approvals": 1,
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"},
            "expected_revision": prod_resp.body["revision"]
        })),
    )
    .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    let second = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "Second approval after config change",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(second.status, StatusCode::CONFLICT, "{}", second.text);
    assert!(
        second.text.contains("configuration changed"),
        "{}",
        second.text
    );
    let approval_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approval_count, 1);
    let status_after_change: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&pending_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(status_after_change, "queued");
    let dispatch_after_change: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_after_change, 0);
    let handle_after_change: String = sqlx::query_scalar(
        "SELECT provider_handle::text FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(handle_after_change, "{}");

    // The stale pending request can be cancelled without any provider call; a fresh approval starts
    // over with the updated configuration and reaches dispatch at the current threshold.
    let cancelled = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{prod_id}/deployments/{pending_dep}/cancel"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"reason": "Configuration changed while awaiting approvals"})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["status"], "cancelled");
    let mut fresh_headers = manager1_session.mutation_headers();
    fresh_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("fresh-production-approval-after-config-change"),
    );
    let fresh = send_json(
        &app,
        Method::POST,
        &production_url,
        fresh_headers,
        Some(&json!({
            "beta_deployment_id": beta_dep,
            "reason": "Fresh approval with updated config",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
    let fresh_dep = deployment_id(&fresh);
    assert_ne!(fresh_dep, pending_dep);
    assert_eq!(fresh.body["status"], "building");
    let fresh_confirmed = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_id,
        &fresh_dep,
    )
    .await;
    assert_eq!(
        fresh_confirmed.body["status"], "succeeded",
        "{}",
        fresh_confirmed.text
    );

    // Defense in depth: even a production deployment row whose snapshot lost *every* approval key
    // and which has zero durable approval rows (legacy/tampered row) cannot be refreshed/polled or
    // transitioned to failed through the provider while on a production environment.
    let prod_stripped = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Production stripped",
            "slug": "production-stripped",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 2,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(
        prod_stripped.status,
        StatusCode::OK,
        "{}",
        prod_stripped.text
    );
    let prod_stripped_id = env_id(&prod_stripped);
    let stripped_dep_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO environment_deployments \
            (id, project_id, environment_id, source_type, commit_sha, status, requested_by, \
             approved_by, idempotency_key, snapshot, provider_handle, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, 'tag', $4, 'building', $5, $5, 'stripped-production-proof', \
             '{}'::jsonb, '{}'::jsonb, 1, $6, $6)",
    )
    .bind(stripped_dep_id)
    .bind(project)
    .bind(Uuid::parse_str(&prod_stripped_id).unwrap())
    .bind(MERGE_A)
    .bind(owner)
    .bind(now())
    .execute(pool)
    .await
    .unwrap();
    let stripped_refresh = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &prod_stripped_id,
        &stripped_dep_id.to_string(),
    )
    .await;
    stripped_refresh.assert_error(StatusCode::CONFLICT, "conflict");
    let stripped_status: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(stripped_dep_id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(stripped_status, "building");
    let stripped_dispatches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(stripped_dep_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stripped_dispatches, 0);
}

#[tokio::test]
async fn dispatch_persistence_failure_records_failure_and_replay_never_duplicates_trigger() {
    let Some(db) = migrated_test_db_or_skip("at_s16_dispatch_persistence").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({"id": 42})),
        fixture_response(json!({"id": 43})),
        fixture_response(json!({
            "workflow_runs": [{
                "id": 43,
                "status": "completed",
                "conclusion": "success",
                "head_sha": MERGE_A,
                "html_url": "https://gitea.example.invalid/runs/43"
            }]
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-persist-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-persist", "AT-S16 Persist", owner).await;
    let owner_session = login(&app, "ats16-persist-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/orchid",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Gitea lane",
            "slug": "gitea-lane",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let env_id_value = env_id(&created);

    sqlx::query(
        "CREATE OR REPLACE FUNCTION ats16_fail_dispatch_persist() RETURNS trigger \
         LANGUAGE plpgsql AS $$ \
         BEGIN \
             IF NEW.status = 'building' AND OLD.status = 'queued' THEN \
                 RAISE EXCEPTION 'simulated dispatch persistence failure' USING ERRCODE = 'P0001'; \
             END IF; \
             RETURN NEW; \
         END; \
         $$",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER ats16_fail_dispatch_persist_tg \
         BEFORE UPDATE ON environment_deployments \
         FOR EACH ROW EXECUTE FUNCTION ats16_fail_dispatch_persist()",
    )
    .execute(pool)
    .await
    .unwrap();

    let url = format!("/api/v1/projects/{project}/environments/{env_id_value}/deployments");
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("dispatch-persist-1"),
    );
    let first = send_json(
        &app,
        Method::POST,
        &url,
        headers.clone(),
        Some(&json!({"source_type": "commit", "commit_sha": MERGE_A})),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let first_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "failed");
    assert_eq!(first.body["error"], "provider_dispatch_persistence_failed");
    assert_eq!(first.body["confirmed_commit_sha"], Value::Null);
    assert_eq!(transport.request_count(), 1);
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&first_dep).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events, 0);
    let failed_event: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 \
         AND type = 'environment.deployment_status_changed' \
         AND payload->>'deployment_id' = $2 AND payload->>'to_status' = 'failed'",
    )
    .bind(project)
    .bind(&first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_event, 1);

    // An idempotent replay returns the durable failed deployment without triggering the provider
    // again or creating another row.
    let replay = send_json(
        &app,
        Method::POST,
        &url,
        headers,
        Some(&json!({"source_type": "commit", "commit_sha": MERGE_A})),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(deployment_id(&replay), first_dep);
    assert_eq!(replay.body["status"], "failed");
    assert_eq!(transport.request_count(), 1);
    let deployment_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&env_id_value).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployment_count, 1);

    // Once persistence is healthy again, a new deployment can proceed and confirm normally.
    sqlx::query("DROP TRIGGER ats16_fail_dispatch_persist_tg ON environment_deployments")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION ats16_fail_dispatch_persist()")
        .execute(pool)
        .await
        .unwrap();
    let mut next_headers = owner_session.mutation_headers();
    next_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("dispatch-persist-2"),
    );
    let second = send_json(
        &app,
        Method::POST,
        &url,
        next_headers,
        Some(&json!({"source_type": "commit", "commit_sha": MERGE_A})),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.body["status"], "building");
    assert_eq!(transport.request_count(), 2);
    let second_dep = deployment_id(&second);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &second_dep,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_commit_sha"], MERGE_A);
    assert_eq!(transport.request_count(), 3);
}

#[tokio::test]
async fn commit_failure_after_provider_dispatch_never_replays_the_provider_trigger() {
    let Some(db) = migrated_test_db_or_skip("at_s16_dispatch_commit_failure").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({"id": 51})),
        fixture_response(json!({"id": 52})),
        fixture_response(json!({
            "workflow_runs": [{
                "id": 52,
                "status": "completed",
                "conclusion": "success",
                "head_sha": MERGE_A,
                "html_url": "https://gitea.example.invalid/runs/52"
            }]
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-commitfail-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-commitfail", "AT-S16 Commit Failure", owner).await;
    let owner_session = login(&app, "ats16-commitfail-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/orchid",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Gitea lane",
            "slug": "gitea-lane",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let env_id_value = env_id(&created);
    let env_uuid = Uuid::parse_str(&env_id_value).unwrap();

    // Simulate an outer transaction commit failure after the provider dispatch side effect (and
    // after the durable `building` row was written inside the transaction). The deployment row and
    // its events roll back, but the autonomously committed dispatch claim must survive.
    sqlx::query(
        "CREATE OR REPLACE FUNCTION ats16_fail_commit_after_dispatch() RETURNS trigger \
         LANGUAGE plpgsql AS $$ \
         BEGIN \
             IF NEW.status = 'building' AND NEW.provider_status = 'building' THEN \
                 RAISE EXCEPTION 'simulated outer commit failure after provider dispatch' \
                     USING ERRCODE = 'P0001'; \
             END IF; \
             RETURN NULL; \
         END; \
         $$",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE CONSTRAINT TRIGGER ats16_fail_commit_after_dispatch_tg \
         AFTER INSERT OR UPDATE ON environment_deployments \
         DEFERRABLE INITIALLY DEFERRED \
         FOR EACH ROW EXECUTE FUNCTION ats16_fail_commit_after_dispatch()",
    )
    .execute(pool)
    .await
    .unwrap();

    let url = format!("/api/v1/projects/{project}/environments/{env_id_value}/deployments");
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("commit-fail-1"),
    );
    let body = json!({"source_type": "commit", "commit_sha": MERGE_A});
    let failed = send_json(&app, Method::POST, &url, headers.clone(), Some(&body)).await;
    assert_eq!(
        failed.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{}",
        failed.text
    );
    assert_eq!(transport.request_count(), 1);
    let deployments_after_rollback: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(env_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployments_after_rollback, 0);
    let claims_after_rollback: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_dispatch_claims \
         WHERE environment_id = $1 AND idempotency_key = 'commit-fail-1'",
    )
    .bind(env_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(claims_after_rollback, 1);

    let destination = format!("/api/v1/projects/{project}/environments/{env_id_value}");
    let after = send(
        &app,
        Method::GET,
        &destination,
        owner_session.mutation_headers(),
        None,
    )
    .await;
    let deletion = send(
        &app,
        Method::DELETE,
        &format!("{destination}?expected_revision=1"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deletion.status, StatusCode::CONFLICT, "{}", deletion.text);
    assert_eq!(after.body["unresolved_dispatch"], true);

    sqlx::query("DROP TRIGGER ats16_fail_commit_after_dispatch_tg ON environment_deployments")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION ats16_fail_commit_after_dispatch()")
        .execute(pool)
        .await
        .unwrap();

    // Replaying the same idempotency key observes the durable claim, fails closed with a durable
    // failed deployment, and never triggers the provider a second time.
    let replay = send_json(&app, Method::POST, &url, headers, Some(&body)).await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.body["status"], "failed");
    assert_eq!(replay.body["error"], "provider_dispatch_outcome_unknown");
    assert_eq!(replay.body["confirmed_commit_sha"], Value::Null);
    assert_eq!(transport.request_count(), 1);
    let after = send(
        &app,
        Method::GET,
        &destination,
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(after.body["unresolved_dispatch"], false);
    assert_eq!(after.body["last_deployment"]["id"], replay.body["id"]);
    let persisted: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT status::text, error, provider_status FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(env_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        persisted,
        vec![(
            "failed".to_owned(),
            Some("provider_dispatch_outcome_unknown".to_owned()),
            Some("dispatch_outcome_unknown".to_owned())
        )]
    );
    let provider_dispatched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE project_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(provider_dispatched, 0);

    // A fresh idempotency key (operator retry decision) can dispatch once and confirm normally.
    let mut next_headers = owner_session.mutation_headers();
    next_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("commit-fail-2"),
    );
    let fresh = send_json(&app, Method::POST, &url, next_headers, Some(&body)).await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
    assert_eq!(fresh.body["status"], "building");
    assert_eq!(transport.request_count(), 2);
    let fresh_dep = deployment_id(&fresh);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &fresh_dep,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_commit_sha"], MERGE_A);
    assert_eq!(transport.request_count(), 3);
    let claim_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id = $1",
    )
    .bind(env_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(claim_count, 2);
}

#[tokio::test]
async fn task_attribution_is_bound_to_persisted_merge_evidence_and_events_carry_task_ids() {
    let Some(db) = migrated_test_db_or_skip("at_s16_task_attribution").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-attr-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-attr", "AT-S16 Attribution", owner).await;
    let owner_session = login(&app, "ats16-attr-owner@example.test").await;

    let env_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Staging",
            "slug": "staging",
            "kind": "custom",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(env_resp.status, StatusCode::OK, "{}", env_resp.text);
    let env_id_value = env_id(&env_resp);

    let task_a = seed_done_task_with_merge(pool, project, "Merged A", "done", Some(MERGE_A)).await;
    let task_b = seed_done_task_with_merge(pool, project, "Merged B", "done", Some(MERGE_B)).await;

    // Attributing task A to commit B (not its persisted merge commit) is rejected.
    let mismatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({
            "source_type": "task",
            "task_id": task_a.to_string(),
            "commit_sha": MERGE_B
        }),
    )
    .await;
    mismatched.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let deployed = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({
            "source_type": "task",
            "task_id": task_a.to_string(),
            "commit_sha": MERGE_A,
            "version_tag": "v-attr"
        }),
    )
    .await;
    assert_eq!(deployed.status, StatusCode::OK, "{}", deployed.text);
    let dep_id = deployment_id(&deployed);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &dep_id,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);

    let summary_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_a.body["deployed"], true, "{}", summary_a.text);
    assert_eq!(summary_a.body["deployments"][0]["deployment_id"], dep_id);
    let summary_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_b.body["deployed"], false, "{}", summary_b.text);
    assert_eq!(summary_b.body["deployments"].as_array().unwrap().len(), 0);

    // Real server deployment events carry task attribution ids for SSE reconciliation.
    let succeeded_event: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 \
         AND type = 'environment.deployment_status_changed' \
         AND payload->>'deployment_id' = $2 AND payload->>'to_status' = 'succeeded' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .bind(&dep_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(succeeded_event["task_id"], task_a.to_string());
    assert_eq!(succeeded_event["task_ids"], json!([task_a.to_string()]));

    // Even if a deployment row is tampered to reference task B, the task summary only counts
    // membership backed by persisted commit ancestry: B's merge commit is not verified as
    // included in MERGE_A, while A's own confirmed merge commit remains truthfully deployed.
    sqlx::query(
        "UPDATE environment_deployments \
         SET task_id = $2, snapshot = jsonb_set(snapshot, '{task_id}', to_jsonb($2::text)) \
         WHERE id = $1",
    )
    .bind(Uuid::parse_str(&dep_id).unwrap())
    .bind(task_b)
    .execute(pool)
    .await
    .unwrap();
    let summary_b_tampered = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_b_tampered.body["deployed"], false,
        "{}",
        summary_b_tampered.text
    );
    let summary_a_tampered = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_a_tampered.body["deployed"], true,
        "{}",
        summary_a_tampered.text
    );
    // The attribution can be recovered for display only. Do not authorize a replay
    // of the altered task id, or overlook any other changes to the frozen request.
    refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        &dep_id,
    )
    .await
    .assert_error(StatusCode::CONFLICT, "conflict");
    sqlx::query(
        "UPDATE environment_deployments SET snapshot=jsonb_set(snapshot,'{task_merge_commit}',to_jsonb($2::text))
         WHERE id=$1",
    )
    .bind(Uuid::parse_str(&dep_id).unwrap())
    .bind(MERGE_B)
    .execute(pool)
    .await
    .unwrap();
    for task in [task_a, task_b] {
        let damaged = send(
            &app,
            Method::GET,
            &format!("/api/v1/tasks/{task}/deployments"),
            owner_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(damaged.body["deployed"], false, "{}", damaged.text);
    }
}

#[tokio::test]
async fn production_confirmation_target_frozen_and_cancelled_approval_restarts() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_freeze_restart").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-freeze-owner@example.test", "owner").await;
    let manager1 = seed_account(pool, "ats16-freeze-m1@example.test", "member").await;
    let manager2 = seed_account(pool, "ats16-freeze-m2@example.test", "member").await;
    let project = seed_project(pool, "ats16-freeze", "AT-S16 Freeze", owner).await;
    add_membership(pool, project, manager1, "manager", owner).await;
    add_membership(pool, project, manager2, "manager", owner).await;
    let manager1_session = login(&app, "ats16-freeze-m1@example.test").await;
    let manager2_session = login(&app, "ats16-freeze-m2@example.test").await;

    let beta_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        manager1_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 2,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task_a =
        seed_done_task_with_merge(pool, project, "Beta task A", "done", Some(MERGE_A)).await;
    let candidate_a = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "name": "Beta A",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: beta a",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_a.status, StatusCode::OK, "{}", candidate_a.text);
    let candidate_a_head = candidate_a.body["manifest"]["head_commit"]
        .as_str()
        .unwrap()
        .to_owned();
    let candidate_a_id = candidate_a.body["id"].as_str().unwrap().to_owned();
    let promoted_a = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_a_id}/promote"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-a"})),
    )
    .await;
    assert_eq!(promoted_a.status, StatusCode::OK, "{}", promoted_a.text);
    let beta_dep_a = deployment_id(&promoted_a);
    let beta_confirmed_a = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_a,
    )
    .await;
    assert_eq!(beta_confirmed_a.body["status"], "succeeded");

    let first = send_json(
        &app,
        Method::POST,
        &production_url,
        manager1_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_a,
            "reason": "First approval",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let pending_first = deployment_id(&first);
    assert_eq!(first.body["status"], "queued");
    let frozen_snapshot: Value =
        sqlx::query_scalar("SELECT snapshot FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&pending_first).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(frozen_snapshot["beta_deployment_id"], beta_dep_a);
    assert_eq!(frozen_snapshot["beta_commit_sha"], candidate_a_head);
    assert_eq!(frozen_snapshot["beta_version_tag"], "beta-a");
    assert_eq!(frozen_snapshot["commit_sha"], candidate_a_head);

    let cancelled = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{prod_id}/deployments/{pending_first}/cancel"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"reason": "Restart approval"})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["status"], "cancelled");
    let dispatched_before_approval: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events WHERE environment_id = $1 \
         AND event_type = 'provider_dispatched'",
    )
    .bind(Uuid::parse_str(&prod_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatched_before_approval, 0);

    // Without an explicit Idempotency-Key, a new approval request after cancellation creates a
    // fresh queued approval instead of replaying the cancelled deployment.
    let second = send_json(
        &app,
        Method::POST,
        &production_url,
        manager1_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_a,
            "reason": "Fresh approval after cancellation",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    let pending_second = deployment_id(&second);
    assert_ne!(pending_second, pending_first);
    assert_eq!(second.body["status"], "queued");
    let approvals_second: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&pending_second).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approvals_second, 1);

    // A pending approval whose frozen snapshot no longer matches the beta target cannot advance.
    sqlx::query(
        "UPDATE environment_deployments \
         SET snapshot = jsonb_set(snapshot, '{beta_commit_sha}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_second).unwrap())
    .bind(MERGE_B)
    .execute(pool)
    .await
    .unwrap();
    let tampered_approval = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_a,
            "reason": "Second approval against tampered target",
            "confirmed": true
        })),
    )
    .await;
    tampered_approval.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        tampered_approval.text.contains("frozen"),
        "{}",
        tampered_approval.text
    );
    let approvals_after_tamper: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&pending_second).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approvals_after_tamper, 1);
    sqlx::query(
        "UPDATE environment_deployments \
         SET snapshot = jsonb_set(snapshot, '{beta_commit_sha}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_second).unwrap())
    .bind(&candidate_a_head)
    .execute(pool)
    .await
    .unwrap();

    // A newer stable beta cannot be substituted into the pending frozen request.
    let task_b =
        seed_done_task_with_merge(pool, project, "Beta task B", "done", Some(MERGE_B)).await;
    let candidate_b = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager1_session.mutation_headers(),
        Some(&json!({
            "name": "Beta B",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: beta b",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_b.status, StatusCode::OK, "{}", candidate_b.text);
    let candidate_b_head = candidate_b.body["manifest"]["head_commit"]
        .as_str()
        .unwrap()
        .to_owned();
    let candidate_b_id = candidate_b.body["id"].as_str().unwrap().to_owned();
    let promoted_b = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_b_id}/promote"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-b"})),
    )
    .await;
    assert_eq!(promoted_b.status, StatusCode::OK, "{}", promoted_b.text);
    let beta_dep_b = deployment_id(&promoted_b);
    let beta_confirmed_b = refresh(
        &app,
        manager1_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_b,
    )
    .await;
    assert_eq!(beta_confirmed_b.body["status"], "succeeded");

    let retargeted = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_b,
            "reason": "Attempt to approve newer beta while old request pending",
            "confirmed": true
        })),
    )
    .await;
    retargeted.assert_error(StatusCode::CONFLICT, "conflict");
    let old_target = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_a,
            "reason": "Old target is no longer latest stable beta",
            "confirmed": true
        })),
    )
    .await;
    old_target.assert_error(StatusCode::CONFLICT, "conflict");
    let status_still_queued: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&pending_second).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(status_still_queued, "queued");
    let approvals_still_one: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_production_approvals WHERE deployment_id = $1",
    )
    .bind(Uuid::parse_str(&pending_second).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(approvals_still_one, 1);
    let handle_still_empty: String = sqlx::query_scalar(
        "SELECT provider_handle::text FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&pending_second).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(handle_still_empty, "{}");

    let cancel_second = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{prod_id}/deployments/{pending_second}/cancel"
        ),
        manager1_session.mutation_headers(),
        Some(&json!({"reason": "Start fresh approval for newer beta"})),
    )
    .await;
    assert_eq!(
        cancel_second.status,
        StatusCode::OK,
        "{}",
        cancel_second.text
    );
    assert_eq!(cancel_second.body["status"], "cancelled");

    let fresh_for_new_beta = send_json(
        &app,
        Method::POST,
        &production_url,
        manager2_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_b,
            "reason": "Approve latest stable beta",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(
        fresh_for_new_beta.status,
        StatusCode::OK,
        "{}",
        fresh_for_new_beta.text
    );
    let fresh_dep = deployment_id(&fresh_for_new_beta);
    assert_ne!(fresh_dep, pending_second);
    assert_eq!(fresh_for_new_beta.body["status"], "queued");
    assert_eq!(fresh_for_new_beta.body["commit_sha"], candidate_b_head);
    let fresh_snapshot: Value =
        sqlx::query_scalar("SELECT snapshot FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&fresh_dep).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(fresh_snapshot["beta_deployment_id"], beta_dep_b);
    assert_eq!(fresh_snapshot["beta_commit_sha"], candidate_b_head);
    assert_eq!(fresh_snapshot["beta_version_tag"], "beta-b");
}

#[tokio::test]
async fn candidate_membership_is_bound_to_actual_confirmed_head_commit() {
    let Some(db) = migrated_test_db_or_skip("at_s16_candidate_head_binding").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-cand-head-owner@example.test", "owner").await;
    let project = seed_project(
        pool,
        "ats16-cand-head",
        "AT-S16 Candidate Head Binding",
        owner,
    )
    .await;
    let owner_session = login(&app, "ats16-cand-head-owner@example.test").await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let task_a =
        seed_done_task_with_merge(pool, project, "Candidate A", "done", Some(MERGE_A)).await;
    let task_b =
        seed_done_task_with_merge(pool, project, "Candidate B", "done", Some(MERGE_B)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Candidate A only",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: candidate head",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-head"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let dep = deployment_id(&promoted);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &dep,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);

    let env_view = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        env_view.body["current_deployment"]["id"], dep,
        "{}",
        env_view.text
    );
    assert_eq!(env_view.body["last_deployment"]["id"], dep);

    let summary_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_a.body["deployed"], true, "{}", summary_a.text);
    let summary_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_b.body["deployed"], false, "{}", summary_b.text);

    // If the deployment row points at a different actual commit than the frozen candidate head,
    // neither candidate task may be reported as deployed from that deployment.
    sqlx::query(
        "UPDATE environment_deployments \
         SET commit_sha = $2, confirmed_commit_sha = $2 WHERE id = $1",
    )
    .bind(Uuid::parse_str(&dep).unwrap())
    .bind(MERGE_B)
    .execute(pool)
    .await
    .unwrap();
    let summary_a_tampered = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_a_tampered.body["deployed"], false,
        "{}",
        summary_a_tampered.text
    );
    let summary_b_tampered = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_b_tampered.body["deployed"], false,
        "{}",
        summary_b_tampered.text
    );
}

#[tokio::test]
async fn secret_isolation_rejects_credentialed_provider_configs_and_keeps_refs_only() {
    let Some(db) = migrated_test_db_or_skip("at_s16_secret_isolation").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-sec-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-secret", "AT-S16 Secret", owner).await;
    let owner_session = login(&app, "ats16-sec-owner@example.test").await;
    for destination in [
        "https://ci.example.invalid/hooks/deploy",
        "https://ci.example.invalid/status/1",
        "https://ci.example.invalid/hooks/cancel",
    ] {
        seed_secret_binding(
            pool,
            project,
            owner,
            "generic_webhook",
            "secret://atrium/webhook-hmac",
            destination,
        )
        .await;
    }

    for (slug, config) in [
        (
            "bad-query-token",
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy?token=TEST_RAW_SECRET_VALUE",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ),
        (
            "bad-credential-url",
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://user:TEST_RAW_SECRET_VALUE@ci.example.invalid/hooks/deploy",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ),
        (
            "bad-unknown-header",
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "headers": {"Authorization": "Bearer TEST_RAW_SECRET_VALUE"},
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ),
        (
            "bad-unknown-key",
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "authorization": "TEST_RAW_SECRET_VALUE",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ),
        (
            "bad-env-rank",
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "secret_ref": "secret://atrium/webhook-hmac",
                "extra": "env://DATABASE_URL"
            }),
        ),
    ] {
        let rejected = create_env(
            &app,
            owner_session.mutation_headers(),
            project,
            json!({
                "name": slug,
                "slug": slug,
                "kind": "custom",
                "provider_config": config
            }),
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }

    let valid_body = json!({
        "name": "Webhook lane",
        "slug": "webhook-lane",
        "kind": "custom",
        "provider_config": {
            "provider": "generic_webhook",
            "webhook_url": "https://ci.example.invalid/hooks/deploy",
            "status_url": "https://ci.example.invalid/status/1",
            "cancel_url": "https://ci.example.invalid/hooks/cancel",
            "image_repository": "registry.example.invalid/atrium/app",
            "secret_ref": "secret://atrium/webhook-hmac"
        }
    });
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        valid_body.clone(),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(
        created.body["provider_config"]["secret_ref"],
        "secret://atrium/webhook-hmac"
    );
    assert!(
        !created.text.contains("TEST_RAW_SECRET_VALUE"),
        "{}",
        created.text
    );
    let env_id_value = env_id(&created);
    let invalid_update = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{env_id_value}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy?access_token=TEST_RAW_SECRET_VALUE",
                "secret_ref": "secret://atrium/webhook-hmac"
            },
            "expected_revision": created.body["revision"]
        })),
    )
    .await;
    invalid_update.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let deployed = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &env_id_value,
        json!({"source_type": "commit", "commit_sha": MERGE_A}),
    )
    .await;
    assert_eq!(deployed.status, StatusCode::OK, "{}", deployed.text);
    assert!(!deployed.text.contains("TEST_RAW_SECRET_VALUE"));
    let deployment = deployment_id(&deployed);
    assert_eq!(deployed.body["status"], "failed");
    assert!(
        !deployed.text.contains("secret://atrium/webhook-hmac"),
        "provider handle/reference must not leak: {}",
        deployed.text
    );

    let secrets_dump: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(provider_config::text, ' '), '') FROM environments \
         WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    let deployment_dump: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(snapshot::text || provider_handle::text || COALESCE(error, ''), ' '), '') \
         FROM environment_deployments WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    let audit_dump: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    let event_dump: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        !secrets_dump.contains("TEST_RAW_SECRET_VALUE"),
        "raw secret leaked into provider config: {secrets_dump}"
    );
    assert!(
        secrets_dump.contains("secret://atrium/webhook-hmac"),
        "only the secret reference may be persisted: {secrets_dump}"
    );
    for dump in [deployment_dump, audit_dump, event_dump] {
        assert!(
            !dump.contains("TEST_RAW_SECRET_VALUE"),
            "raw secret leaked into persistence: {dump}"
        );
        assert!(!dump.contains("secret://atrium/webhook-hmac"));
    }
    let _ = deployment;
}

#[tokio::test]
async fn reclassifying_deployed_custom_environment_cannot_become_stable_beta_for_production() {
    let Some(db) = migrated_test_db_or_skip("at_s16_reclassify_custom_beta").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-reclass-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-reclassify", "AT-S16 Reclassify", owner).await;
    let owner_session = login(&app, "ats16-reclass-owner@example.test").await;

    let custom_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Custom lane",
            "slug": "custom-lane",
            "kind": "custom",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(custom_resp.status, StatusCode::OK, "{}", custom_resp.text);
    let custom_id = env_id(&custom_resp);
    let custom_revision = custom_resp.body["revision"].clone();

    let prod_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);

    let deployed = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &custom_id,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "custom-1"}),
    )
    .await;
    assert_eq!(deployed.status, StatusCode::OK, "{}", deployed.text);
    let custom_deployment = deployment_id(&deployed);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &custom_id,
        &custom_deployment,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_commit_sha"], MERGE_A);

    // Deploy a second custom snapshot so rollback has an earlier succeeded target.
    let second_deployed = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &custom_id,
        json!({"source_type": "commit", "commit_sha": MERGE_B, "version_tag": "custom-2"}),
    )
    .await;
    assert_eq!(
        second_deployed.status,
        StatusCode::OK,
        "{}",
        second_deployed.text
    );
    let latest_custom_deployment = deployment_id(&second_deployed);
    let second_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &custom_id,
        &latest_custom_deployment,
    )
    .await;
    assert_eq!(
        second_confirmed.status,
        StatusCode::OK,
        "{}",
        second_confirmed.text
    );
    assert_eq!(second_confirmed.body["status"], "succeeded");
    assert_eq!(second_confirmed.body["confirmed_commit_sha"], MERGE_B);

    let env_before_reclassify = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        env_before_reclassify.status,
        StatusCode::OK,
        "{}",
        env_before_reclassify.text
    );
    let current_revision = env_before_reclassify.body["revision"]
        .as_u64()
        .expect("revision");
    assert!(current_revision > custom_revision.as_u64().expect("initial revision"));

    // Preserved revision precondition: confirming deployments bumps the environment revision, so
    // the pre-deployment revision must be rejected as stale.
    let stale_reclassify = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"kind": "beta", "expected_revision": custom_revision})),
    )
    .await;
    stale_reclassify.assert_error(StatusCode::CONFLICT, "revision_conflict");

    // Reclassify the already-deployed custom environment as beta with the current revision.
    let reclassified = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"kind": "beta", "expected_revision": current_revision})),
    )
    .await;
    assert_eq!(reclassified.status, StatusCode::OK, "{}", reclassified.text);
    assert_eq!(reclassified.body["kind"], "beta");
    assert_eq!(
        reclassified.body["current_deployment_id"],
        latest_custom_deployment
    );

    // The older deployment was confirmed while the environment was custom, so it cannot be
    // projected or approved as the latest stable beta snapshot for production.
    let target = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(target.status, StatusCode::OK, "{}", target.text);
    assert_eq!(target.body["latest_stable_beta"], Value::Null);

    let production_attempt = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": latest_custom_deployment,
            "reason": "Reclassified custom deployment must not reach production",
            "confirmed": true
        })),
    )
    .await;
    production_attempt.assert_error(StatusCode::CONFLICT, "conflict");

    let production_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(production_count, 0);
    let snapshot_kind: Option<String> = sqlx::query_scalar(
        "SELECT snapshot->>'environment_kind' FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&custom_deployment).unwrap())
    .fetch_optional(pool)
    .await
    .unwrap();
    assert_eq!(snapshot_kind.as_deref(), Some("custom"));

    // Rolling back on the reclassified beta environment must preserve the original custom
    // provenance instead of stamping the current beta kind onto the restored snapshot.
    let rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{custom_id}/rollback"),
        owner_session.mutation_headers(),
        Some(&json!({
            "target_deployment_id": custom_deployment,
            "reason": "Rollback must not launder custom provenance"
        })),
    )
    .await;
    assert_eq!(rollback.status, StatusCode::OK, "{}", rollback.text);
    let rollback_deployment = deployment_id(&rollback);
    let rollback_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &custom_id,
        &rollback_deployment,
    )
    .await;
    assert_eq!(
        rollback_confirmed.status,
        StatusCode::OK,
        "{}",
        rollback_confirmed.text
    );
    assert_eq!(rollback_confirmed.body["status"], "succeeded");
    let rollback_snapshot_kind: Option<String> = sqlx::query_scalar(
        "SELECT snapshot->>'environment_kind' FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&rollback_deployment).unwrap())
    .fetch_optional(pool)
    .await
    .unwrap();
    assert_eq!(rollback_snapshot_kind.as_deref(), Some("custom"));

    let target_after_rollback = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        target_after_rollback.status,
        StatusCode::OK,
        "{}",
        target_after_rollback.text
    );
    assert_eq!(
        target_after_rollback.body["latest_stable_beta"],
        Value::Null
    );
    let production_after_rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": rollback_deployment,
            "reason": "Rollback snapshot must not become stable beta",
            "confirmed": true
        })),
    )
    .await;
    production_after_rollback.assert_error(StatusCode::CONFLICT, "conflict");
    let production_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(production_count, 0);
}

#[tokio::test]
async fn beta_candidate_can_include_new_changes_after_two_hundred_merges() {
    let Some(db) = migrated_test_db_or_skip("at_s16_candidate_after_200").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-200-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-200-merges", "AT-S16 200 Merges", owner).await;
    let owner_session = login(&app, "ats16-200-owner@example.test").await;

    let beta_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");

    let base_timestamp = 1_800_000_000_i64;
    let mut all_task_ids = Vec::with_capacity(201);
    for index in 1..=200_i64 {
        let commit = format!("{index:040x}");
        let task_id = seed_done_task_with_merge(
            pool,
            project,
            &format!("Merged task {index}"),
            "done",
            Some(&commit),
        )
        .await;
        let merged_at = OffsetDateTime::from_unix_timestamp(base_timestamp + index).unwrap();
        sqlx::query(
            "UPDATE runs SET created_at = $2, updated_at = $2, finished_at = $2 \
             WHERE task_id = $1",
        )
        .bind(task_id)
        .bind(merged_at)
        .execute(pool)
        .await
        .expect("set merged timestamp");
        all_task_ids.push(task_id.to_string());
    }

    // The first 200 merged tasks can already be frozen as a candidate.
    let after_200 = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "After 200 merges",
            "task_ids": all_task_ids.clone(),
            "tests_passed": true,
            "test_summary": "cargo test: 200 merged tasks",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(after_200.status, StatusCode::OK, "{}", after_200.text);
    assert_eq!(
        after_200.body["manifest"]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        200
    );

    // Task 201 adds new changes after the 200-merge boundary and must remain promotable as a
    // contiguous candidate manifest containing every merged predecessor.
    let new_commit = format!("{:040x}", 201_i64);
    let new_task =
        seed_done_task_with_merge(pool, project, "Merged task 201", "done", Some(&new_commit))
            .await;
    let new_merged_at = OffsetDateTime::from_unix_timestamp(base_timestamp + 201).unwrap();
    sqlx::query(
        "UPDATE runs SET created_at = $2, updated_at = $2, finished_at = $2 WHERE task_id = $1",
    )
    .bind(new_task)
    .bind(new_merged_at)
    .execute(pool)
    .await
    .expect("set new merged timestamp");
    all_task_ids.push(new_task.to_string());

    let with_new_change = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "After 200 merges with new change",
            "task_ids": all_task_ids,
            "tests_passed": true,
            "test_summary": "cargo test: 201 merged tasks",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(
        with_new_change.status,
        StatusCode::OK,
        "{}",
        with_new_change.text
    );
    assert_eq!(
        with_new_change.body["manifest"]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        201
    );
    assert_ne!(with_new_change.body["manifest"]["head_commit"], new_commit);
    assert!(
        with_new_change.body["manifest"]["tree_sha"]
            .as_str()
            .is_some_and(|value| value.len() == 40)
    );
    let stored_verification_tasks: i32 = sqlx::query_scalar(
        "SELECT jsonb_array_length(manifest->'verification'->'tasks') \
         FROM environment_candidates WHERE id = $1",
    )
    .bind(Uuid::parse_str(with_new_change.body["id"].as_str().unwrap()).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stored_verification_tasks, 201);
}

#[tokio::test]
async fn beta_candidate_can_promote_new_change_after_more_than_one_thousand_merges() {
    let Some(db) = migrated_test_db_or_skip("at_s16_candidate_after_1000").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-1000-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-1000-merges", "AT-S16 1000 Merges", owner).await;
    let owner_session = login(&app, "ats16-1000-owner@example.test").await;

    let beta_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let beta_uuid = Uuid::parse_str(&beta_id).unwrap();
    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");

    let base_timestamp = 1_800_000_000_i64;
    let total_merges = 1001_i64;
    let mut all_task_ids = Vec::with_capacity(1001);
    let mut commit_shas = Vec::with_capacity(1001);
    for index in 1..=total_merges {
        let commit = format!("{index:040x}");
        let task_id = seed_done_task_with_merge(
            pool,
            project,
            &format!("Merged task {index}"),
            "done",
            Some(&commit),
        )
        .await;
        let merged_at = OffsetDateTime::from_unix_timestamp(base_timestamp + index).unwrap();
        sqlx::query(
            "UPDATE runs SET created_at = $2, updated_at = $2, finished_at = $2 \
             WHERE task_id = $1",
        )
        .bind(task_id)
        .bind(merged_at)
        .execute(pool)
        .await
        .expect("set merged timestamp");
        all_task_ids.push(task_id.to_string());
        commit_shas.push(commit);
    }
    let new_task_id = all_task_ids.last().unwrap().clone();
    let new_commit = commit_shas.last().unwrap().clone();

    // The 1001st change cannot be promoted by selecting only itself: the deployed head commit
    // would silently include the 1000 unselected predecessors.
    let only_new = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Only new change",
            "task_ids": [new_task_id.clone()],
            "tests_passed": true,
            "test_summary": "cargo test: only new change",
            "environment_id": beta_id
        })),
    )
    .await;
    only_new.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(only_new.text.contains("contiguous"), "{}", only_new.text);

    // Omitting an intervening predecessor after more than 1000 merges is likewise rejected.
    let mut with_gap = all_task_ids[..999].to_vec();
    with_gap.push(new_task_id.clone());
    let gap = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Gap after 1000",
            "task_ids": with_gap,
            "tests_passed": true,
            "test_summary": "cargo test: gap after 1000",
            "environment_id": beta_id
        })),
    )
    .await;
    gap.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(gap.text.contains("contiguous"), "{}", gap.text);

    let candidates_after_rejections: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(candidates_after_rejections, 0);
    let deployments_after_rejections: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(deployments_after_rejections, 0);
    let dispatch_after_rejections: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE project_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_after_rejections, 0);
    let candidate_events_after_rejections: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events \
         WHERE project_id = $1 AND type = 'environment.candidate_created'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(candidate_events_after_rejections, 0);

    // Selecting every merged task including all predecessors exceeds the old 1000-task ceiling
    // and freezes an explicit immutable candidate manifest.
    let candidate = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "After 1001 merges",
            "task_ids": all_task_ids.clone(),
            "expected_task_revisions": vec![1; all_task_ids.len()],
            "expected_revision": beta_resp.body["revision"],
            "tests_passed": true,
            "test_summary": "cargo test: 1001 merged tasks",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    assert_eq!(
        candidate.body["manifest"]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        usize::try_from(total_merges).unwrap()
    );
    let candidate_head = candidate.body["manifest"]["head_commit"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(candidate_head, new_commit);
    assert_eq!(candidate_head.len(), 40);
    assert_eq!(candidate.body["manifest"]["selection_contiguous"], true);
    assert_eq!(candidate.body["manifest"]["verified"], true);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let candidate_uuid = Uuid::parse_str(&candidate_id).unwrap();
    let stored_manifest_tasks: i32 = sqlx::query_scalar(
        "SELECT jsonb_array_length(manifest->'tasks') \
         FROM environment_candidates WHERE id = $1",
    )
    .bind(candidate_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stored_manifest_tasks, 1001);
    let stored_candidate_task_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_candidate_tasks WHERE candidate_id = $1",
    )
    .bind(candidate_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stored_candidate_task_rows, 1001);

    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-1001"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    assert_eq!(promoted.body["status"], "building");
    assert_eq!(promoted.body["commit_sha"], candidate_head);
    assert_eq!(promoted.body["source_type"], "candidate");
    assert_eq!(promoted.body["candidate_id"], candidate_id);
    let dep_id = deployment_id(&promoted);
    let dep_uuid = Uuid::parse_str(&dep_id).unwrap();
    let snapshot_tasks: i32 = sqlx::query_scalar(
        "SELECT jsonb_array_length(snapshot->'manifest'->'tasks') \
         FROM environment_deployments WHERE id = $1",
    )
    .bind(dep_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(snapshot_tasks, 1001);
    let deployment_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT status, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY created_at, id",
    )
    .bind(beta_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        deployment_rows,
        vec![("building".to_owned(), candidate_head.clone())]
    );
    let dispatched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(dep_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatched, 1);

    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &dep_id,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    let beta_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(beta_after.status, StatusCode::OK, "{}", beta_after.text);
    assert_eq!(beta_after.body["current_deployment_id"], dep_id);
    let summary = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{new_task_id}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.text);
    assert_eq!(summary.body["deployed"], true);
}

#[tokio::test]
async fn reclassifying_deployed_environment_into_production_is_rejected() {
    let Some(db) = migrated_test_db_or_skip("at_s16_reclassify_production").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-reclass-prod-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-reclass-prod", "AT-S16 Reclass Prod", owner).await;
    let owner_session = login(&app, "ats16-reclass-prod-owner@example.test").await;

    let beta_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);

    // Confirm a real beta deployment through the candidate flow.
    let task = seed_done_task_with_merge(pool, project, "Beta task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Beta candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: beta",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-1"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(
        beta_confirmed.status,
        StatusCode::OK,
        "{}",
        beta_confirmed.text
    );
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    let beta_view = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(beta_view.status, StatusCode::OK, "{}", beta_view.text);
    let beta_revision = beta_view.body["revision"].as_u64().expect("beta revision");

    // A beta environment with a live succeeded deployment cannot be silently reclassified as
    // production: that would make the beta deployment the production current deployment without
    // any explicit human production approval.
    let reclassified_beta = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "expected_revision": beta_revision
        })),
    )
    .await;
    reclassified_beta.assert_error(StatusCode::CONFLICT, "conflict");
    let beta_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{beta_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(beta_after.body["kind"], "beta");
    assert_eq!(beta_after.body["current_deployment_id"], beta_dep);
    let beta_snapshot_kind: Option<String> = sqlx::query_scalar(
        "SELECT snapshot->>'environment_kind' FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&beta_dep).unwrap())
    .fetch_optional(pool)
    .await
    .unwrap();
    assert_eq!(beta_snapshot_kind.as_deref(), Some("beta"));
    let production_current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(production_current, None);
    let production_deployments: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&prod_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(production_deployments, 0);

    // Custom environments with any deployment history are likewise refused reclassification to
    // production instead of laundering their snapshot/rollback history into production.
    let custom_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Custom lane",
            "slug": "custom-lane",
            "kind": "custom",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(custom_resp.status, StatusCode::OK, "{}", custom_resp.text);
    let custom_id = env_id(&custom_resp);
    let deployed = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &custom_id,
        json!({"source_type": "commit", "commit_sha": MERGE_B, "version_tag": "custom-1"}),
    )
    .await;
    assert_eq!(deployed.status, StatusCode::OK, "{}", deployed.text);
    let custom_dep = deployment_id(&deployed);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &custom_id,
        &custom_dep,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded");
    let custom_view = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let custom_revision = custom_view.body["revision"]
        .as_u64()
        .expect("custom revision");
    let reclassified_custom = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "expected_revision": custom_revision
        })),
    )
    .await;
    reclassified_custom.assert_error(StatusCode::CONFLICT, "conflict");
    let custom_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{custom_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(custom_after.body["kind"], "custom");
    assert_eq!(custom_after.body["current_deployment_id"], custom_dep);
}

#[tokio::test]
async fn production_reclassification_is_rejected_at_persistence_and_member_rollback_is_forbidden() {
    let Some(db) = migrated_test_db_or_skip("at_s16_persistence_reclass_rollback_auth").await
    else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-race-owner@example.test", "owner").await;
    let member = seed_account(pool, "ats16-race-member@example.test", "member").await;
    let project = seed_project(pool, "ats16-race-rollback", "AT-S16 Race Rollback", owner).await;
    add_membership(pool, project, member, "member", owner).await;
    let owner_session = login(&app, "ats16-race-owner@example.test").await;
    let member_session = login(&app, "ats16-race-member@example.test").await;

    let custom = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Custom lane",
            "slug": "custom-lane",
            "kind": "custom",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(custom.status, StatusCode::OK, "{}", custom.text);
    let custom_id = env_id(&custom);
    let custom_uuid = Uuid::parse_str(&custom_id).unwrap();

    let production = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(production.status, StatusCode::OK, "{}", production.text);
    let production_id = env_id(&production);
    let production_uuid = Uuid::parse_str(&production_id).unwrap();

    // Persistence-layer guard: raw SQL cannot reclassify a custom environment into production
    // (nor production into custom), so no API or database path can bypass the explicit production
    // approval workflow or launder historical deployments.
    let custom_to_production = sqlx::query(
        "UPDATE environments SET kind = 'production', deploy_policy = 'approval', protected = true \
         WHERE id = $1",
    )
    .bind(custom_uuid)
    .execute(pool)
    .await;
    assert!(
        custom_to_production.is_err(),
        "raw custom->production reclassification must be rejected"
    );
    let production_to_custom = sqlx::query(
        "UPDATE environments SET kind = 'custom', deploy_policy = 'manual' WHERE id = $1",
    )
    .bind(production_uuid)
    .execute(pool)
    .await;
    assert!(
        production_to_custom.is_err(),
        "raw production->custom reclassification must be rejected"
    );
    let kinds: Vec<(String, String)> = sqlx::query_as(
        "SELECT id::text, kind FROM environments WHERE project_id = $1 ORDER BY slug",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        kinds,
        vec![
            (custom_id.clone(), "custom".to_owned()),
            (production_id.clone(), "production".to_owned()),
        ]
    );

    // A member can never roll back a production environment: the handler and the lock-holding
    // service both require human-session approval capability and create no deployment.
    let member_rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{production_id}/rollback"),
        member_session.mutation_headers(),
        Some(&json!({
            "target_deployment_id": Uuid::now_v7().to_string(),
            "reason": "Member must not roll back production"
        })),
    )
    .await;
    member_rollback.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let deployment_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(deployment_count, 0);
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE project_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events, 0);
}

#[tokio::test]
async fn pending_alpha_commits_drain_before_newer_sync_and_keep_fifo_order() {
    let Some(db) = migrated_test_db_or_skip("at_s16_alpha_pending_fifo").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-fifo-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-fifo", "AT-S16 FIFO", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-fifo.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-fifo-owner@example.test").await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();
    let task_a = seed_done_task_with_merge(pool, project, "FIFO A", "done", Some(MERGE_A)).await;
    let task_b = seed_done_task_with_merge(pool, project, "FIFO B", "done", Some(MERGE_B)).await;
    let task_c = seed_done_task_with_merge(pool, project, "FIFO C", "done", Some(MERGE_C)).await;
    let worker = seed_worker(pool, "ats16-fifo-worker").await;
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );

    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_a, MERGE_A).await;
    let dep_a: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_A)
    .fetch_one(pool)
    .await
    .unwrap();

    // B arrives during A and is retained as pending.
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_b, MERGE_B).await;

    // Disable the environment so A can finish without draining B, leaving an older pending row
    // while the environment is idle.
    let disabled = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{alpha_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"status": "disabled"})),
    )
    .await;
    assert_eq!(disabled.status, StatusCode::OK, "{}", disabled.text);
    let confirmed_a = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &dep_a.to_string(),
    )
    .await;
    assert_eq!(confirmed_a.body["status"], "succeeded");
    let pending_while_disabled: Vec<String> = sqlx::query_scalar(
        "SELECT commit_sha FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(pending_while_disabled, vec![MERGE_B.to_owned()]);

    let enabled = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{alpha_id}"),
        owner_session.mutation_headers(),
        Some(&json!({"status": "active"})),
    )
    .await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.text);
    // Re-enabling the alpha environment drains the previously retained commit immediately
    // instead of waiting for another checkout sync.
    let active_after_enable: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 AND status = 'building'",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(active_after_enable.len(), 1, "{active_after_enable:?}");
    assert_eq!(active_after_enable[0].1, MERGE_B);
    let pending_after_enable: Vec<String> = sqlx::query_scalar(
        "SELECT commit_sha FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(pending_after_enable.len(), 0, "{pending_after_enable:?}");

    // C arrives while B is active: C must be retained and never jump ahead of the older commit.
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_c, MERGE_C).await;
    let active: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 AND status = 'building'",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(active.len(), 1, "{active:?}");
    assert_eq!(active[0].1, MERGE_B);
    let pending_after_c: Vec<String> = sqlx::query_scalar(
        "SELECT commit_sha FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(pending_after_c, vec![MERGE_C.to_owned()]);

    let env_url = format!("/api/v1/projects/{project}/environments/{alpha_id}");
    let protected = send_json(
        &app,
        Method::PATCH,
        &env_url,
        owner_session.mutation_headers(),
        Some(&json!({"protected":true})),
    )
    .await;
    assert_eq!(protected.status, StatusCode::OK, "{}", protected.text);
    let confirmed_b = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &active[0].0.to_string(),
    )
    .await;
    assert_eq!(confirmed_b.body["status"], "succeeded");
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM environment_pending_alpha_deployments
                       WHERE environment_id=$1 AND commit_sha=$2)
            AND NOT EXISTS(SELECT FROM environment_deployments
                           WHERE environment_id=$1 AND commit_sha=$2)",
    )
    .bind(alpha_uuid)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(pending, "protection must suspend the deferred dispatch");
    let unprotected = send_json(
        &app,
        Method::PATCH,
        &env_url,
        owner_session.mutation_headers(),
        Some(&json!({"protected":false})),
    )
    .await;
    assert_eq!(unprotected.status, StatusCode::OK, "{}", unprotected.text);
    let next_active: (Uuid, String) = sqlx::query_as(
        "SELECT id, commit_sha FROM environment_deployments \
         WHERE environment_id = $1 AND status = 'building'",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(next_active.1, MERGE_C);
    let confirmed_c = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &next_active.0.to_string(),
    )
    .await;
    assert_eq!(confirmed_c.body["status"], "succeeded");
    let pending_left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_left, 0);
}

#[tokio::test]
async fn provider_secret_bindings_are_owner_authorized_and_project_destination_scoped() {
    let Some(db) = migrated_test_db_or_skip("at_s16_secret_bindings_http").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id": 42,
            "html_url": "https://gitea.example.invalid/atrium/app/actions/runs/42"
        }),
    )]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-bindings-owner@example.test", "owner").await;
    let manager = seed_account(pool, "ats16-bindings-manager@example.test", "member").await;
    let other_manager = seed_account(pool, "ats16-bindings-other@example.test", "member").await;
    let project_a = seed_project(pool, "ats16-bind-a", "AT-S16 Binding A", owner).await;
    let project_b = seed_project(pool, "ats16-bind-b", "AT-S16 Binding B", owner).await;
    add_membership(pool, project_a, manager, "manager", owner).await;
    add_membership(pool, project_b, other_manager, "manager", owner).await;
    let owner_session = login(&app, "ats16-bindings-owner@example.test").await;
    let manager_session = login(&app, "ats16-bindings-manager@example.test").await;
    let other_session = login(&app, "ats16-bindings-other@example.test").await;
    let bindings_url = format!("/api/v1/projects/{project_a}/environment-secret-bindings");

    // Project managers cannot authorize secret bindings (owner/admin only).
    let manager_binding = send_json(
        &app,
        Method::POST,
        &bindings_url,
        manager_session.mutation_headers(),
        Some(&json!({
            "provider": "gitea_actions",
            "secret_ref": "secret://atrium/gitea-token",
            "destination": "https://gitea.example.invalid/atrium/app"
        })),
    )
    .await;
    manager_binding.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let binding_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_secret_bindings WHERE project_id = $1",
    )
    .bind(project_a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(binding_count, 0);

    // Raw secret refs and credential-bearing destinations are rejected and never persisted.
    for (ref_, destination) in [
        (
            "ghp_TEST_RAW_SECRET_VALUE",
            "https://gitea.example.invalid/atrium/app",
        ),
        (
            "secret://atrium/gitea-token",
            "https://user:TEST_GITEA_SECRET_VALUE@gitea.example.invalid/atrium/app",
        ),
    ] {
        let rejected = send_json(
            &app,
            Method::POST,
            &bindings_url,
            owner_session.mutation_headers(),
            Some(&json!({
                "provider": "gitea_actions",
                "secret_ref": ref_,
                "destination": destination
            })),
        )
        .await;
        rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(!rejected.text.contains("TEST_GITEA_SECRET_VALUE"));
    }

    // Active global owner authorizes the exact secret ref for project A + Gitea repository URL.
    let created_binding = send_json(
        &app,
        Method::POST,
        &bindings_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "provider": "gitea_actions",
            "secret_ref": "secret://atrium/gitea-token",
            "destination": "https://gitea.example.invalid/atrium/app"
        })),
    )
    .await;
    assert_eq!(
        created_binding.status,
        StatusCode::OK,
        "{}",
        created_binding.text
    );
    assert_eq!(created_binding.body["provider"], "gitea_actions");
    assert_eq!(
        created_binding.body["destination"],
        "https://gitea.example.invalid/atrium/app"
    );
    assert_eq!(
        created_binding.body["secret_ref"],
        "secret://atrium/gitea-token"
    );
    assert_eq!(created_binding.body["authorized_by"], owner.to_string());
    assert!(!created_binding.text.contains("TEST_GITEA_SECRET_VALUE"));
    let binding_id = created_binding.body["id"].as_str().unwrap().to_owned();
    let duplicate_binding = send_json(
        &app,
        Method::POST,
        &bindings_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "provider": "gitea_actions",
            "secret_ref": "secret://atrium/gitea-token",
            "destination": "https://gitea.example.invalid/atrium/app"
        })),
    )
    .await;
    duplicate_binding.assert_error(StatusCode::CONFLICT, "conflict");

    // Worker/agent tokens are denied even with project allowlist and scopes.
    let (agent_token, _) =
        create_agent_token(pool, owner, &[project_a], &["worker:claim"], None).await;
    let agent_denied = send_json(
        &app,
        Method::POST,
        &bindings_url,
        bearer_headers(&agent_token),
        Some(&json!({
            "provider": "gitea_actions",
            "secret_ref": "secret://atrium/gitea-token",
            "destination": "https://gitea.example.invalid/atrium/app"
        })),
    )
    .await;
    agent_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let valid_config = json!({
        "provider": "gitea_actions",
        "base_url": "https://gitea.example.invalid",
        "repository": "atrium/app",
        "workflow": "deploy.yml",
        "secret_ref": "secret://atrium/gitea-token"
    });
    let unbound_destination = json!({
        "provider": "gitea_actions",
        "base_url": "https://gitea.example.invalid",
        "repository": "atrium/attacker",
        "workflow": "deploy.yml",
        "secret_ref": "secret://atrium/gitea-token"
    });
    let attacker_destination = json!({
        "provider": "gitea_actions",
        "base_url": "https://attacker.example.invalid",
        "repository": "atrium/app",
        "workflow": "deploy.yml",
        "secret_ref": "secret://atrium/gitea-token"
    });

    // Same project, unbound destination repository: rejected before persistence or dispatch.
    let unbound_create = create_env(
        &app,
        manager_session.mutation_headers(),
        project_a,
        json!({
            "name": "Unbound repo",
            "slug": "unbound-repo",
            "kind": "custom",
            "provider_config": unbound_destination
        }),
    )
    .await;
    unbound_create.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        unbound_create.text.contains("secret_binding_required"),
        "{}",
        unbound_create.text
    );
    // Another project cannot reuse project A's binding even for the same secret_ref/destination.
    let cross_project = create_env(
        &app,
        other_session.mutation_headers(),
        project_b,
        json!({
            "name": "Cross project",
            "slug": "cross-project",
            "kind": "custom",
            "provider_config": valid_config
        }),
    )
    .await;
    cross_project.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        cross_project.text.contains("secret_binding_required"),
        "{}",
        cross_project.text
    );
    // Another host destination is rejected.
    let attacker_create = create_env(
        &app,
        manager_session.mutation_headers(),
        project_a,
        json!({
            "name": "Attacker host",
            "slug": "attacker-host",
            "kind": "custom",
            "provider_config": attacker_destination
        }),
    )
    .await;
    attacker_create.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(transport.request_count(), 0);
    // Conflicting URL aliases with an owner-bound secret must fail closed: secret binding
    // requirements must never authorize one alias destination while dispatch uses the other.
    for (slug, base_url, gitea_url) in [
        (
            "alias-unauthorized-base",
            "https://attacker.example.invalid",
            "https://gitea.example.invalid",
        ),
        (
            "alias-unauthorized-alias",
            "https://gitea.example.invalid",
            "https://attacker.example.invalid",
        ),
    ] {
        let conflicting = create_env(
            &app,
            manager_session.mutation_headers(),
            project_a,
            json!({
                "name": slug,
                "slug": slug,
                "kind": "custom",
                "provider_config": {
                    "provider": "gitea_actions",
                    "base_url": base_url,
                    "gitea_url": gitea_url,
                    "repository": "atrium/app",
                    "workflow": "deploy.yml",
                    "secret_ref": "secret://atrium/gitea-token"
                }
            }),
        )
        .await;
        conflicting.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            conflicting.text.contains("conflicting_url_aliases"),
            "{}",
            conflicting.text
        );
    }
    let mixed_case_alias = create_env(
        &app,
        manager_session.mutation_headers(),
        project_a,
        json!({
            "name": "Mixed case alias",
            "slug": "mixed-case-alias",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "Gitea_Url": "https://attacker.example.invalid",
                "repository": "atrium/app",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    mixed_case_alias.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        mixed_case_alias.text.contains("unknown_key"),
        "{}",
        mixed_case_alias.text
    );
    assert_eq!(
        transport.request_count(),
        0,
        "conflicting URL aliases must make zero provider requests"
    );
    let persisted_envs_a: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environments WHERE project_id = $1")
            .bind(project_a)
            .fetch_one(pool)
            .await
            .unwrap();
    let persisted_envs_b: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environments WHERE project_id = $1")
            .bind(project_b)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(persisted_envs_a, 0);
    assert_eq!(persisted_envs_b, 0);

    // Authorized binding allows the manager to create the environment for the exact destination.
    let created_env = create_env(
        &app,
        manager_session.mutation_headers(),
        project_a,
        json!({
            "name": "Bound lane",
            "slug": "bound-lane",
            "kind": "custom",
            "provider_config": valid_config
        }),
    )
    .await;
    assert_eq!(created_env.status, StatusCode::OK, "{}", created_env.text);
    let environment_id = env_id(&created_env);

    // PATCH to an unbound destination is rejected and leaves persisted config unchanged.
    let rejected_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}/environments/{environment_id}"),
        manager_session.mutation_headers(),
        Some(&json!({
            "provider_config": attacker_destination,
            "expected_revision": created_env.body["revision"]
        })),
    )
    .await;
    rejected_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        rejected_patch.text.contains("secret_binding_required"),
        "{}",
        rejected_patch.text
    );
    let conflicting_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}/environments/{environment_id}"),
        manager_session.mutation_headers(),
        Some(&json!({
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://attacker.example.invalid",
                "gitea_url": "https://gitea.example.invalid",
                "repository": "atrium/app",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            },
            "expected_revision": created_env.body["revision"]
        })),
    )
    .await;
    conflicting_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        conflicting_patch.text.contains("conflicting_url_aliases"),
        "{}",
        conflicting_patch.text
    );
    let mixed_case_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}/environments/{environment_id}"),
        manager_session.mutation_headers(),
        Some(&json!({
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "Gitea_Url": "https://attacker.example.invalid",
                "repository": "atrium/app",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            },
            "expected_revision": created_env.body["revision"]
        })),
    )
    .await;
    mixed_case_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        mixed_case_patch.text.contains("unknown_key")
            || mixed_case_patch.text.contains("conflicting_url_aliases"),
        "{}",
        mixed_case_patch.text
    );
    let stored_config: Value =
        sqlx::query_scalar("SELECT provider_config FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&environment_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(stored_config["repository"], "atrium/app");
    assert_eq!(transport.request_count(), 0);

    // Dispatch uses the owner-authorized destination and never leaks the secret value.
    let dispatched = trigger(
        &app,
        manager_session.mutation_headers(),
        project_a,
        &environment_id,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v1"}),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    assert_eq!(dispatched.body["status"], "building");
    assert!(!dispatched.text.contains("TEST_GITEA_SECRET_VALUE"));
    assert_eq!(transport.request_count(), 1);
    let first_request = transport.recorded_requests().remove(0);
    assert!(
        first_request
            .url
            .starts_with("https://gitea.example.invalid/api/v1/repos/atrium/app/"),
        "{}",
        first_request.url
    );
    assert!(!format!("{first_request:?}").contains("TEST_GITEA_SECRET_VALUE"));

    // Revoking the binding prevents any further authenticated provider request: refresh fails
    // closed without calling the transport and never confirms success.
    let manager_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project_a}/environment-secret-bindings/{binding_id}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    manager_delete.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let owner_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project_a}/environment-secret-bindings/{binding_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        owner_delete.status,
        StatusCode::NO_CONTENT,
        "{}",
        owner_delete.text
    );
    let deployment_id = deployment_id(&dispatched);
    let refreshed = refresh(
        &app,
        manager_session.mutation_headers(),
        project_a,
        &environment_id,
        &deployment_id,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "failed");
    assert_eq!(refreshed.body["error"], "secret_binding_denied");
    assert_eq!(refreshed.body["confirmed_commit_sha"], Value::Null);
    assert!(!refreshed.text.contains("TEST_GITEA_SECRET_VALUE"));
    assert_eq!(
        transport.request_count(),
        1,
        "revoked secret binding must fail closed without a provider request"
    );
    let current: Option<Uuid> =
        sqlx::query_scalar("SELECT current_deployment_id FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&environment_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(current, None);

    let audit_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(action || ' ' || metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project_a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        audit_text.contains("environment.secret_binding_created"),
        "{audit_text}"
    );
    assert!(
        audit_text.contains("environment.secret_binding_deleted"),
        "{audit_text}"
    );
    assert!(!audit_text.contains("TEST_GITEA_SECRET_VALUE"));
    let persisted_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(provider_config::text || snapshot::text || provider_handle::text || COALESCE(error, ''), ' '), '') \
         FROM environments e LEFT JOIN environment_deployments d ON d.environment_id = e.id \
         WHERE e.project_id = $1",
    )
    .bind(project_a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!persisted_text.contains("TEST_GITEA_SECRET_VALUE"));
}

#[tokio::test]
async fn selective_beta_deploys_independent_later_task_without_predecessor_and_rejects_conflicts_before_dispatch()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_selective_beta_independent").await else {
        return;
    };
    let base_0 = "1".repeat(40);
    let head_a = "3".repeat(40);
    let head_b = "4".repeat(40);
    let head_c = "5".repeat(40);
    let composed_b = "6".repeat(40);
    let tree_b = "7".repeat(40);
    let artifact_b = format!("sha256:{}", "8".repeat(64));
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({
            "id": 100,
            "status": "succeeded",
            "composed_commit_sha": composed_b,
            "tree_sha": tree_b,
            "artifact_digest": artifact_b,
            "source_commits": [head_b],
            "base_commit": base_0,
            "verified_ancestors": [base_0, head_b],
            "tests_passed": true,
            "test_summary": "isolated Gitea candidate composition tests passed"
        })),
        fixture_response(json!({
            "id": 42,
            "html_url": "https://gitea.example.invalid/atrium/beta-select/actions/runs/42"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 42,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": composed_b,
                    "version_tag": "beta-independent",
                    "artifact_digest": artifact_b
                }
            ]
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-selective-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-selective", "AT-S16 Selective Beta", owner).await;
    let owner_session = login(&app, "ats16-selective-owner@example.test").await;

    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/beta-select",
    )
    .await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/beta-select",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);

    let started = now();
    let task_a = seed_merged_task_with_history(
        pool,
        project,
        "Task A merged first",
        MERGE_A,
        Some(&base_0),
        Some(&head_a),
        started + time::Duration::seconds(1),
    )
    .await;
    // Task B is an independent later task: its branch shares the proven project baseline with A
    // rather than building on A's merged/head commit.
    let task_b = seed_merged_task_with_history(
        pool,
        project,
        "Task B independent later",
        MERGE_B,
        Some(&base_0),
        Some(&head_b),
        started + time::Duration::seconds(2),
    )
    .await;
    // Task C depends on B's merged commit, so selecting C requires B to be selected too.
    let task_c = seed_merged_task_with_history(
        pool,
        project,
        "Task C depends on B",
        MERGE_C,
        Some(MERGE_B),
        Some(&head_c),
        started + time::Duration::seconds(3),
    )
    .await;

    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");
    let rejected_cases = [
        (
            "Dependent C alone",
            json!({
                "name": "Dependent C alone",
                "task_ids": [task_c.to_string()],
                "tests_passed": true,
                "test_summary": "cargo test: C",
                "environment_id": beta_id
            }),
        ),
        (
            "A and dependent C without B",
            json!({
                "name": "A and C without B",
                "task_ids": [task_a.to_string(), task_c.to_string()],
                "tests_passed": true,
                "test_summary": "cargo test: A and C",
                "environment_id": beta_id
            }),
        ),
        (
            "Conflicting selection markers",
            json!({
                "name": "Conflicting B",
                "task_ids": [task_b.to_string()],
                "tests_passed": true,
                "test_summary": "cargo test: B",
                "conflicts": ["src/lib.rs"],
                "environment_id": beta_id
            }),
        ),
    ];
    for (label, body) in rejected_cases {
        let rejected = send_json(
            &app,
            Method::POST,
            &candidates_url,
            owner_session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert!(
            rejected.status == StatusCode::CONFLICT
                || rejected.status == StatusCode::UNPROCESSABLE_ENTITY,
            "{label}: {} {}",
            rejected.status,
            rejected.text
        );
        assert!(
            rejected.text.contains("conflict")
                || rejected.text.contains("predecessor")
                || rejected.text.contains("contiguous"),
            "{label}: {}",
            rejected.text
        );
    }
    let rejected_candidates: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(rejected_candidates, 0);
    let rejected_deployments: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(rejected_deployments, 0);
    assert_eq!(
        transport.request_count(),
        0,
        "conflicting/rejected selections must fail before any provider dispatch"
    );

    // Independent later task B can be frozen and deployed without selecting earlier task A.
    let candidate = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Independent B only",
            "task_ids": [task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: verified independent B",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_tasks = candidate.body["manifest"]["tasks"]
        .as_array()
        .expect("manifest tasks");
    assert_eq!(candidate_tasks.len(), 1);
    assert_eq!(candidate_tasks[0]["task_id"], task_b.to_string());
    assert_eq!(candidate_tasks[0]["merge_commit"], MERGE_B);
    assert_eq!(candidate.body["manifest"]["selection_contiguous"], true);
    assert_eq!(candidate.body["manifest"]["base_commit"], base_0);
    assert_eq!(
        candidate.body["manifest"]["verified_ancestors"],
        json!([base_0, head_b])
    );
    let candidate_head = candidate.body["manifest"]["head_commit"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(candidate_head, composed_b);
    assert_ne!(candidate_head, MERGE_B);
    assert_eq!(candidate.body["manifest"]["tree_sha"], tree_b);
    assert_eq!(candidate.body["manifest"]["artifact_digest"], artifact_b);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();

    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-independent"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    assert_eq!(promoted.body["status"], "building");
    assert_eq!(promoted.body["commit_sha"], candidate_head);
    let compose_requests = transport.request_count();
    assert!(
        compose_requests >= 2,
        "candidate composition plus beta deployment dispatch expected"
    );
    let requests = transport.recorded_requests();
    let dispatch_request = requests.last().cloned().expect("beta dispatch request");
    assert_eq!(
        dispatch_request.url,
        "https://gitea.example.invalid/api/v1/repos/atrium/beta-select/actions/workflows/deploy.yml/dispatches"
    );
    assert_eq!(
        dispatch_request.body["inputs"]["commit_sha"], candidate_head,
        "{}",
        dispatch_request.body
    );
    let compose_request = requests.first().expect("candidate compose request");
    assert_eq!(
        compose_request.url,
        "https://gitea.example.invalid/api/v1/repos/atrium/beta-select/actions/workflows/candidate.yml/dispatches"
    );
    assert_eq!(
        compose_request.body["inputs"]["base_commit"], base_0,
        "{}",
        compose_request.body
    );
    assert!(
        compose_request.body["inputs"]["tasks"]
            .as_str()
            .is_some_and(|tasks| tasks.contains(&head_b)),
        "{}",
        compose_request.body
    );
    assert_eq!(
        dispatch_request.body["inputs"]["version_tag"],
        "beta-independent"
    );
    let deployment_id = deployment_id(&promoted);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &deployment_id,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_commit_sha"], candidate_head);
    let snapshot_manifest_tasks = confirmed.body["snapshot"]["manifest"]["tasks"]
        .as_array()
        .expect("snapshot manifest tasks");
    assert_eq!(snapshot_manifest_tasks.len(), 1);
    assert_eq!(snapshot_manifest_tasks[0]["task_id"], task_b.to_string());

    // Only selected task B is deployed; unselected predecessor A and dependent C are not.
    let summary_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_b.status, StatusCode::OK, "{}", summary_b.text);
    assert_eq!(summary_b.body["deployed"], true);
    let summary_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_a.status, StatusCode::OK, "{}", summary_a.text);
    assert_eq!(summary_a.body["deployed"], false);
    assert_eq!(
        summary_a.body["deployments"]
            .as_array()
            .expect("items")
            .len(),
        0,
        "{}",
        summary_a.text
    );
    let summary_c = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_c}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_c.status, StatusCode::OK, "{}", summary_c.text);
    assert_eq!(summary_c.body["deployed"], false);
}

#[tokio::test]
async fn candidate_composition_conflicts_and_identity_gate_beta_production_and_task_contents() {
    let Some(db) = migrated_test_db_or_skip("at_s16_candidate_composition_identity").await else {
        return;
    };
    let base_zero = "1".repeat(40);
    let head_a = "3".repeat(40);
    let head_b = "4".repeat(40);
    let composed_b = "6".repeat(40);
    let tree_b = "7".repeat(40);
    let artifact_b = format!("sha256:{}", "8".repeat(64));
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({
            "id": 50,
            "status": "conflict",
            "conflicts": ["src/lib.rs"],
            "source_commits": [head_b],
            "tests_passed": false
        })),
        fixture_response(json!({
            "id": 100,
            "status": "succeeded",
            "composed_commit_sha": composed_b,
            "tree_sha": tree_b,
            "artifact_digest": artifact_b,
            "source_commits": [head_b],
            "base_commit": base_zero,
            "verified_ancestors": [base_zero, head_b],
            "tests_passed": true,
            "test_summary": "isolated Gitea candidate composition tests passed"
        })),
        fixture_response(json!({
            "id": 42,
            "html_url": "https://gitea.example.invalid/atrium/compose-fixture/actions/runs/42"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 42,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": composed_b,
                    "version_tag": "beta-composed",
                    "artifact_digest": artifact_b
                }
            ]
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-compose-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-compose", "AT-S16 Compose Identity", owner).await;
    let owner_session = login(&app, "ats16-compose-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/compose-fixture",
    )
    .await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/compose-fixture",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let prod = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(prod.status, StatusCode::OK, "{}", prod.text);
    let prod_id = env_id(&prod);

    let started = now();
    let task_a = seed_merged_task_with_history(
        pool,
        project,
        "Task A merged first",
        MERGE_A,
        Some(&base_zero),
        Some(&head_a),
        started + time::Duration::seconds(1),
    )
    .await;
    let task_b = seed_merged_task_with_history(
        pool,
        project,
        "Task B independent",
        MERGE_B,
        Some(&base_zero),
        Some(&head_b),
        started + time::Duration::seconds(2),
    )
    .await;
    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");

    // Provider composition conflict is rejected before any candidate/deployment persistence or
    // deployment dispatch; only the composition request reached the isolated transport.
    let conflict = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Conflicting candidate",
            "task_ids": [task_b.to_string()],
            "tests_passed": true,
            "test_summary": "client claimed tests",
            "environment_id": beta_id
        })),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(conflict.text.contains("conflict"), "{}", conflict.text);
    let candidate_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(candidate_count, 0);
    let deployment_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(deployment_count, 0);
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE project_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events, 0);
    let candidate_created_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events \
         WHERE project_id = $1 AND type = 'environment.candidate_created'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(candidate_created_events, 0);
    let candidate_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.candidate_created'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(candidate_audits, 0);
    assert_eq!(transport.request_count(), 1);
    let conflict_request = transport
        .recorded_requests()
        .into_iter()
        .next()
        .expect("composition request");
    assert_eq!(
        conflict_request.url,
        "https://gitea.example.invalid/api/v1/repos/atrium/compose-fixture/actions/workflows/candidate.yml/dispatches"
    );
    assert_eq!(conflict_request.body["inputs"]["base_commit"], base_zero);
    assert!(
        conflict_request.body["inputs"]["tasks"]
            .as_str()
            .is_some_and(|tasks| tasks.contains(&head_b)),
        "{}",
        conflict_request.body
    );

    // The successful composition persists exact composed commit/tree/artifact identity and the
    // selected task source commits, never an individual merge commit.
    let candidate = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Composed B",
            "task_ids": [task_b.to_string()],
            "tests_passed": true,
            "test_summary": "client claimed tests",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let candidate_uuid = Uuid::parse_str(&candidate_id).unwrap();
    assert_eq!(candidate.body["manifest"]["head_commit"], composed_b);
    assert_eq!(candidate.body["manifest"]["base_commit"], base_zero);
    assert_eq!(
        candidate.body["manifest"]["verified_ancestors"],
        json!([base_zero, head_b])
    );
    assert_eq!(candidate.body["manifest"]["tree_sha"], tree_b);
    assert_eq!(candidate.body["manifest"]["artifact_digest"], artifact_b);
    assert_eq!(
        candidate.body["manifest"]["test_summary"],
        "isolated Gitea candidate composition tests passed"
    );
    assert_eq!(
        candidate.body["manifest"]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        candidate.body["manifest"]["tasks"][0]["task_id"],
        task_b.to_string()
    );
    assert_eq!(
        candidate.body["manifest"]["tasks"][0]["head_commit"],
        head_b
    );
    let persisted_request_digest: Option<String> =
        sqlx::query_scalar("SELECT request_digest FROM environment_candidates WHERE id = $1")
            .bind(candidate_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    let persisted_commit: Option<String> =
        sqlx::query_scalar("SELECT composed_commit_sha FROM environment_candidates WHERE id = $1")
            .bind(candidate_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    let persisted_tree: Option<String> =
        sqlx::query_scalar("SELECT composition_tree_sha FROM environment_candidates WHERE id = $1")
            .bind(candidate_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    let persisted_artifact: Option<String> =
        sqlx::query_scalar("SELECT artifact_digest FROM environment_candidates WHERE id = $1")
            .bind(candidate_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    let persisted_provider: Option<String> =
        sqlx::query_scalar("SELECT composition_provider FROM environment_candidates WHERE id = $1")
            .bind(candidate_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(persisted_commit.as_deref(), Some(composed_b.as_str()));
    assert_eq!(persisted_tree.as_deref(), Some(tree_b.as_str()));
    assert_eq!(persisted_artifact.as_deref(), Some(artifact_b.as_str()));
    assert_eq!(persisted_provider.as_deref(), Some("gitea_actions"));
    assert_eq!(persisted_request_digest.as_deref().map(str::len), Some(64));
    let stored_manifest: Value =
        sqlx::query_scalar("SELECT manifest FROM environment_candidates WHERE id = $1")
            .bind(candidate_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        stored_manifest["verification"]["composed_commit_sha"],
        composed_b
    );
    assert_eq!(stored_manifest["verification"]["tree_sha"], tree_b);
    assert_eq!(
        stored_manifest["verification"]["artifact_digest"],
        artifact_b
    );
    assert_eq!(
        stored_manifest["verification"]["source_commits"],
        json!([head_b])
    );
    assert_eq!(
        stored_manifest["verification"]["composition_verified"],
        true
    );
    assert_eq!(transport.request_count(), 2);

    // Tampering the persisted composition identity fails closed before promotion/dispatch.
    sqlx::query("UPDATE environment_candidates SET artifact_digest = $2 WHERE id = $1")
        .bind(candidate_uuid)
        .bind(format!("sha256:{}", "9".repeat(64)))
        .execute(pool)
        .await
        .unwrap();
    let tampered_promote = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-composed"})),
    )
    .await;
    tampered_promote.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(transport.request_count(), 2);
    let deployments_after_tamper: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE candidate_id = $1")
            .bind(candidate_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(deployments_after_tamper, 0);
    sqlx::query("UPDATE environment_candidates SET artifact_digest = $2 WHERE id = $1")
        .bind(candidate_uuid)
        .bind(&artifact_b)
        .execute(pool)
        .await
        .unwrap();

    // Beta promotion dispatches the exact composed commit; beta and production use that identity.
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-composed"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep_id = deployment_id(&promoted);
    assert_eq!(promoted.body["commit_sha"], composed_b);
    assert_eq!(
        promoted.body["snapshot"]["candidate_identity"]["composed_commit_sha"],
        composed_b
    );
    assert_eq!(
        promoted.body["snapshot"]["candidate_identity"]["tree_sha"],
        tree_b
    );
    assert_eq!(
        promoted.body["snapshot"]["candidate_identity"]["artifact_digest"],
        artifact_b
    );
    assert_eq!(transport.request_count(), 3);
    let beta_dispatch = transport.recorded_requests().remove(2);
    assert_eq!(beta_dispatch.body["inputs"]["commit_sha"], composed_b);
    assert_eq!(
        beta_dispatch.body["inputs"]["artifact_digest"], artifact_b,
        "beta dispatch payload must bind the immutable approved artifact digest"
    );
    assert_eq!(beta_dispatch.body["inputs"]["tree_sha"], tree_b);
    assert_eq!(beta_dispatch.body["inputs"]["source_commits"], head_b);
    assert!(
        !beta_dispatch
            .body
            .to_string()
            .contains("TEST_GITEA_SECRET_VALUE"),
        "dispatch payload must never leak the provider secret"
    );
    let beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep_id,
    )
    .await;
    assert_eq!(
        beta_confirmed.status,
        StatusCode::OK,
        "{}",
        beta_confirmed.text
    );
    assert_eq!(beta_confirmed.body["status"], "succeeded");
    assert_eq!(beta_confirmed.body["confirmed_commit_sha"], composed_b);
    assert_eq!(
        beta_confirmed.body["snapshot"]["manifest"]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(transport.request_count(), 4);

    let summary_b_beta = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_b_beta.body["deployed"], true,
        "{}",
        summary_b_beta.text
    );
    let summary_a_beta = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_a_beta.body["deployed"], false,
        "{}",
        summary_a_beta.text
    );
    assert!(
        summary_a_beta.body["deployments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["environment_id"] != beta_id)
    );

    let production = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments"),
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep_id,
            "reason": "Ship composed beta snapshot",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(production.status, StatusCode::OK, "{}", production.text);
    let prod_dep_id = deployment_id(&production);
    assert_eq!(production.body["commit_sha"], composed_b);
    assert_eq!(
        production.body["snapshot"]["candidate_identity"]["artifact_digest"],
        artifact_b
    );
    assert_eq!(
        production.body["snapshot"]["manifest"]["head_commit"],
        composed_b
    );
    let prod_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep_id,
    )
    .await;
    assert_eq!(
        prod_confirmed.status,
        StatusCode::OK,
        "{}",
        prod_confirmed.text
    );
    assert_eq!(prod_confirmed.body["status"], "succeeded");
    assert_eq!(prod_confirmed.body["confirmed_commit_sha"], composed_b);
    let summary_b_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let prod_entry = summary_b_after.body["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["environment_id"] == prod_id)
        .expect("production entry for composed task B");
    assert_eq!(prod_entry["deployed"], true);
    assert_eq!(prod_entry["commit_sha"], composed_b);
    let summary_a_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_a_after.body["deployed"], false);
    assert!(
        summary_a_after.body["deployments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["environment_id"] != prod_id && entry["environment_id"] != beta_id),
        "{}",
        summary_a_after.text
    );
    let persisted_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(d.snapshot::text || ' ' || COALESCE(d.error, '') || ' ' || \
                COALESCE(e.provider_config::text, ''), ' '), '') \
         FROM environments e LEFT JOIN environment_deployments d ON d.environment_id = e.id \
         WHERE e.project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!persisted_text.contains("TEST_GITEA_SECRET_VALUE"));
    let audits: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(audits.contains(&composed_b));
    assert!(audits.contains(&artifact_b));
    assert!(!audits.contains("TEST_GITEA_SECRET_VALUE"));
}

#[tokio::test]
async fn candidate_composition_failures_are_rejected_without_candidate_or_dispatch() {
    let Some(db) = migrated_test_db_or_skip("at_s16_candidate_composition_failures").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-compose-fail-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-compose-fail", "AT-S16 Compose Failures", owner).await;
    let owner_session = login(&app, "ats16-compose-fail-owner@example.test").await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let mut revision = beta.body["revision"].as_u64().expect("revision");
    let task = seed_merged_task_with_history(
        pool,
        project,
        "Composable task",
        MERGE_A,
        Some(&"1".repeat(40)),
        Some(&"2".repeat(40)),
        now(),
    )
    .await;
    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");
    for outcome in [
        "tests_failed",
        "mismatch_sources",
        "missing_identity",
        "fail",
        "wrong_base",
        "missing_base",
        "unverified_ancestry",
    ] {
        let patched = send_json(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project}/environments/{beta_id}"),
            owner_session.mutation_headers(),
            Some(&json!({
                "provider_config": {
                    "provider": "fake",
                    "fake_candidate_outcome": outcome
                },
                "expected_revision": revision
            })),
        )
        .await;
        assert_eq!(
            patched.status,
            StatusCode::OK,
            "{outcome}: {}",
            patched.text
        );
        revision = patched.body["revision"].as_u64().expect("revision");
        let rejected = send_json(
            &app,
            Method::POST,
            &candidates_url,
            owner_session.mutation_headers(),
            Some(&json!({
                "name": format!("Rejected {outcome}"),
                "task_ids": [task.to_string()],
                "tests_passed": true,
                "test_summary": "client claimed tests",
                "environment_id": beta_id
            })),
        )
        .await;
        rejected.assert_error(StatusCode::CONFLICT, "conflict");
        let candidate_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
                .bind(project)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(candidate_count, 0, "{outcome}");
        let deployment_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments WHERE project_id = $1",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(deployment_count, 0, "{outcome}");
        let dispatch_events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployment_events \
             WHERE project_id = $1 AND event_type = 'provider_dispatched'",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(dispatch_events, 0, "{outcome}");
        let request_audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_events \
             WHERE project_id = $1 AND action IN \
                   ('environment.candidate_created', 'environment.deployment_requested')",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(request_audits, 0, "{outcome}");
    }
}

#[tokio::test]
async fn composition_pending_missing_confirmation_failed_envelope_and_credential_summary_over_http()
{
    let Some(db) = migrated_test_db_or_skip("at_s16_compose_envelopes").await else {
        return;
    };
    let base_commit = "1".repeat(40);
    let head_commit = "2".repeat(40);
    let composed = "c".repeat(40);
    let tree = "d".repeat(40);
    let artifact = format!("sha256:{}", "e".repeat(64));
    let transport = Arc::new(FixtureTransport::with_responses(vec![]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-envelope-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-envelope", "AT-S16 Compose Envelopes", owner).await;
    let owner_session = login(&app, "ats16-envelope-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/compose-envelopes",
    )
    .await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/compose-envelopes",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let task = seed_merged_task_with_history(
        pool,
        project,
        "Envelope composition task",
        MERGE_A,
        Some(&base_commit),
        Some(&head_commit),
        now(),
    )
    .await;
    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");
    let success_payload = |tests_passed: Option<bool>, summary: &str| {
        let mut body = json!({
            "status": "succeeded",
            "composed_commit_sha": composed.clone(),
            "tree_sha": tree.clone(),
            "artifact_digest": artifact.clone(),
            "source_commits": [head_commit.clone()],
            "base_commit": base_commit.clone(),
            "verified_ancestors": [base_commit.clone(), head_commit.clone()],
            "test_summary": summary,
        });
        if let Some(value) = tests_passed {
            body["tests_passed"] = Value::Bool(value);
        }
        body
    };
    let candidate_request = |name: &str| {
        json!({
            "name": name,
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "client claimed tests",
            "environment_id": beta_id.clone()
        })
    };
    let assert_no_candidate_or_dispatch = || async {
        let candidate_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
                .bind(project)
                .fetch_one(pool)
                .await
                .unwrap();
        let deployment_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments WHERE project_id = $1",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        let dispatch_events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployment_events \
             WHERE project_id = $1 AND event_type = 'provider_dispatched'",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(candidate_count, 0);
        assert_eq!(deployment_count, 0);
        assert_eq!(dispatch_events, 0);
    };

    // Pending composition response (even with a run id) must not freeze a candidate or dispatch.
    transport.push_responses(vec![fixture_response(
        json!({"id": 9001, "status": "pending"}),
    )]);
    let pending = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&candidate_request("Pending composition")),
    )
    .await;
    assert!(!pending.status.is_success(), "{}", pending.text);
    assert_no_candidate_or_dispatch().await;

    // A success report without explicit test confirmation must not freeze a candidate.
    transport.push_responses(vec![fixture_response(success_payload(
        None,
        "tests ran without explicit confirmation",
    ))]);
    let missing_confirmation = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&candidate_request("Missing confirmation")),
    )
    .await;
    missing_confirmation.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        missing_confirmation.text.contains("test"),
        "{}",
        missing_confirmation.text
    );
    assert_no_candidate_or_dispatch().await;

    // A failed outer envelope overrides a nested success-looking composition payload.
    transport.push_responses(vec![fixture_response(json!({
        "status": "failed",
        "error": "workflow build failed",
        "composition": success_payload(Some(true), "nested success should be ignored")
    }))]);
    let failed_envelope = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&candidate_request("Failed envelope")),
    )
    .await;
    failed_envelope.assert_error(StatusCode::CONFLICT, "conflict");
    assert_no_candidate_or_dispatch().await;

    // A credential-bearing provider summary is persisted/returned redacted only.
    let summary_secret = "TEST_PROVIDER_SUMMARY_SECRET";
    let summary_password = "TEST_PROVIDER_SUMMARY_PASSWORD";
    transport.push_responses(vec![fixture_response(success_payload(
        Some(true),
        &format!(
            "tests passed Authorization: Bearer {summary_secret} https://ci-user:{summary_password}@ci.example.invalid/run"
        ),
    ))]);
    let created = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&candidate_request("Credential summary")),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert!(
        !created.text.contains(summary_secret) && !created.text.contains(summary_password),
        "API response leaked provider summary secret: {}",
        created.text
    );
    let persisted_manifest: String = sqlx::query_scalar(
        "SELECT manifest::text FROM environment_candidates WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        !persisted_manifest.contains(summary_secret)
            && !persisted_manifest.contains(summary_password),
        "persisted manifest leaked provider summary secret: {persisted_manifest}"
    );
    assert!(
        persisted_manifest.contains("tests passed"),
        "sanitized summary should remain readable: {persisted_manifest}"
    );
    let listed = send(
        &app,
        Method::GET,
        &candidates_url,
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    assert!(
        !listed.text.contains(summary_secret) && !listed.text.contains(summary_password),
        "candidate list API leaked provider summary secret: {}",
        listed.text
    );
    let candidate_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    let deployment_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE project_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(candidate_count, 1);
    assert_eq!(deployment_count, 0);
    assert_eq!(dispatch_events, 0);
}

#[tokio::test]
async fn unproven_candidate_baseline_is_rejected_before_provider_dispatch_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_unproven_baseline").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-unproven-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-unproven", "AT-S16 Unproven Baseline", owner).await;
    let owner_session = login(&app, "ats16-unproven-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/unproven",
    )
    .await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/unproven",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);

    let root = "1".repeat(40);
    let started = now();
    let task_a = seed_merged_task_with_history(
        pool,
        project,
        "Task A rooted on project baseline",
        MERGE_A,
        Some(&root),
        Some(&"3".repeat(40)),
        started + time::Duration::seconds(1),
    )
    .await;
    let task_b = seed_merged_task_with_history(
        pool,
        project,
        "Task B on unproven unrelated base",
        MERGE_B,
        Some(&"2".repeat(40)),
        Some(&"4".repeat(40)),
        started + time::Duration::seconds(2),
    )
    .await;

    for task_ids in [
        vec![task_b.to_string()],
        vec![task_a.to_string(), task_b.to_string()],
    ] {
        let rejected = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/environment-candidates"),
            owner_session.mutation_headers(),
            Some(&json!({
                "name": "Unproven baseline selection",
                "task_ids": task_ids,
                "tests_passed": true,
                "test_summary": "client claimed tests",
                "environment_id": beta_id
            })),
        )
        .await;
        rejected.assert_error(StatusCode::CONFLICT, "conflict");
        assert!(
            rejected.text.contains("proven persisted commit"),
            "{}",
            rejected.text
        );
    }

    // Rejected selections persist no candidate/deployment/event/audit and never touch the provider.
    let candidate_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(candidate_count, 0);
    let deployment_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environment_deployments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(deployment_count, 0);
    let candidate_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'environment.candidate_created'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(candidate_events, 0);
    let dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE project_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dispatch_events, 0);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action IN \
         ('environment.candidate_created', 'environment.deployment_requested')",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(audits, 0);
    assert_eq!(
        transport.request_count(),
        0,
        "unproven composition baselines must fail before provider dispatch"
    );
}

#[tokio::test]
async fn environment_membership_is_bound_to_verified_commit_ancestry_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_membership_ancestry").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-ancestry-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-ancestry", "AT-S16 Membership Ancestry", owner).await;
    let owner_session = login(&app, "ats16-ancestry-owner@example.test").await;

    let root = "1".repeat(40);
    let head_a = "3".repeat(40);
    let head_b = "4".repeat(40);
    let started = now();
    let task_a = seed_merged_task_with_history(
        pool,
        project,
        "Task A root",
        MERGE_A,
        Some(&root),
        Some(&head_a),
        started + time::Duration::seconds(1),
    )
    .await;
    let task_b = seed_merged_task_with_history(
        pool,
        project,
        "Task B builds on A",
        MERGE_B,
        Some(MERGE_A),
        Some(&head_b),
        started + time::Duration::seconds(2),
    )
    .await;
    let task_c = seed_merged_task_with_history(
        pool,
        project,
        "Task C independent",
        MERGE_C,
        Some(&root),
        Some(&"5".repeat(40)),
        started + time::Duration::seconds(3),
    )
    .await;

    let env_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Staging",
            "slug": "staging",
            "kind": "custom",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(env_resp.status, StatusCode::OK, "{}", env_resp.text);
    let staging_id = env_id(&env_resp);
    let deployed = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &staging_id,
        json!({"source_type": "commit", "commit_sha": MERGE_B}),
    )
    .await;
    assert_eq!(deployed.status, StatusCode::OK, "{}", deployed.text);
    let dep_id = deployment_id(&deployed);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &staging_id,
        &dep_id,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);

    // B's persisted base is A's merge commit, so deploying B verifies A's change is included;
    // independent C is not included merely because it was merged later.
    for (task, expected) in [(task_a, true), (task_b, true), (task_c, false)] {
        let summary = send(
            &app,
            Method::GET,
            &format!("/api/v1/tasks/{task}/deployments"),
            owner_session.read_headers(),
            None,
        )
        .await;
        assert_eq!(summary.status, StatusCode::OK, "{}", summary.text);
        assert_eq!(
            summary.body["deployed"], expected,
            "task {task}: {}",
            summary.text
        );
    }

    // Breaking the persisted ancestry evidence removes A from B's verified environment membership.
    sqlx::query("UPDATE runs SET base_commit = $2 WHERE task_id = $1 AND merge_commit = $3")
        .bind(task_b)
        .bind("9".repeat(40))
        .bind(MERGE_B)
        .execute(pool)
        .await
        .unwrap();
    let summary_a_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_a_after.body["deployed"], false,
        "{}",
        summary_a_after.text
    );
    let summary_b_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_b_after.body["deployed"], true,
        "{}",
        summary_b_after.text
    );

    // Candidate membership additionally requires provider-verified ancestor evidence persisted in
    // the immutable manifest; removing it fails closed instead of claiming the task deployed.
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Ancestry candidate A",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "composed A tests passed",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-a"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(
        beta_confirmed.body["status"], "succeeded",
        "{}",
        beta_confirmed.text
    );
    let summary_a_beta = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    let beta_entry = summary_a_beta.body["deployments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["environment_id"] == beta_id)
        .expect("candidate deployment membership");
    assert_eq!(beta_entry["deployed"], true);

    sqlx::query(
        "UPDATE environment_deployments \
         SET snapshot = jsonb_set( \
             jsonb_set(snapshot, '{manifest,verified_ancestors}', '[]'::jsonb), \
             '{manifest,verification,verified_ancestors}', '[]'::jsonb) \
         WHERE id = $1",
    )
    .bind(Uuid::parse_str(&beta_dep).unwrap())
    .execute(pool)
    .await
    .unwrap();
    let summary_a_beta_tampered = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert!(
        summary_a_beta_tampered.body["deployments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["environment_id"] != beta_id),
        "{}",
        summary_a_beta_tampered.text
    );
}

#[tokio::test]
async fn environment_edits_bind_current_deployment_to_configured_destination_and_audit_all_fields()
{
    let Some(db) = migrated_test_db_or_skip("at_s16_destination_edit_and_audit").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({
            "id": 501,
            "html_url": "https://gitea.example.invalid/atrium/first/actions/runs/501"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 501,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": MERGE_A,
                    "version_tag": "v1",
                    "html_url": "https://gitea.example.invalid/atrium/first/actions/runs/501"
                }
            ]
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-config-edit-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-config-edit", "AT-S16 Config Edit", owner).await;
    let owner_session = login(&app, "ats16-config-edit-owner@example.test").await;
    for repository in ["atrium/first", "atrium/second"] {
        seed_secret_binding(
            pool,
            project,
            owner,
            "gitea_actions",
            "secret://atrium/gitea-token",
            &format!("https://gitea.example.invalid/{repository}"),
        )
        .await;
    }
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Bound lane",
            "slug": "bound-lane",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/first",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let environment_id = env_id(&created);
    let task =
        seed_done_task_with_merge(pool, project, "Deployed task", "done", Some(MERGE_A)).await;
    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({
            "source_type": "commit",
            "commit_sha": MERGE_A,
            "version_tag": "v1",
            "task_id": task.to_string()
        }),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    let deployment = deployment_id(&dispatched);
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    let before_edit = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{environment_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(before_edit.body["current_deployment_id"], deployment);
    assert_eq!(before_edit.body["current_deployment"]["id"], deployment);
    let summary_before = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        summary_before.body["deployed"], true,
        "{}",
        summary_before.text
    );
    let revision = before_edit.body["revision"].as_u64().expect("revision");

    // Editing the provider destination requires an owner-authorized binding and invalidates the
    // old destination's current deployment evidence in the same transaction.
    let edited = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{environment_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/second",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            },
            "expected_revision": revision
        })),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(
        edited.body["provider_config"]["repository"],
        "atrium/second"
    );
    assert!(edited.body["current_deployment_id"].is_null());
    assert!(edited.body["current_deployment"].is_null());
    let persisted_current: Option<Uuid> = sqlx::query_scalar(
        "SELECT current_deployment_id FROM environments WHERE project_id = $1 AND id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&environment_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        persisted_current, None,
        "destination edit must persist invalidation of old-destination current evidence"
    );
    let deployment_still_succeeded: String = sqlx::query_scalar(
        "SELECT status FROM environment_deployments WHERE project_id = $1 AND id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&deployment).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployment_still_succeeded, "succeeded");
    let after_edit = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{environment_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert!(after_edit.body["current_deployment_id"].is_null());
    assert!(after_edit.body["current_deployment"].is_null());
    let summary_after = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_after.body["deployed"], false);
    assert!(
        summary_after.body["deployments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["deployed"] == false),
        "{}",
        summary_after.text
    );
    assert_eq!(
        transport.request_count(),
        2,
        "destination edit must not dispatch any additional provider request"
    );
    let edit_audit: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.updated' \
           AND target_id = $2 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(Uuid::parse_str(&environment_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(edit_audit["changed_fields"], json!(["provider_config"]));
    assert_eq!(
        edit_audit["changes"]["provider_config"]["from"]["repository"],
        "atrium/first"
    );
    assert_eq!(
        edit_audit["changes"]["provider_config"]["to"]["repository"],
        "atrium/second"
    );
    assert_eq!(edit_audit["invalidated_current_deployment_id"], deployment);
    assert!(!edit_audit.to_string().contains("TEST_GITEA_SECRET_VALUE"));

    // Every mutable configuration field is recorded in changed_fields and before/after changes.
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha config",
            "slug": "alpha-config",
            "kind": "alpha",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();
    let alpha_edit = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{alpha_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Alpha renamed",
            "order": 5,
            "url": "https://alpha.example.invalid/new",
            "target_branch": "develop",
            "target_tag": "v1.2.3",
            "deploy_policy": "auto",
            "required_approvals": 3,
            "protected": true,
            "status": "disabled",
            "provider_config": {"provider": "fake", "fake_outcome": "fail"},
            "expected_revision": 1
        })),
    )
    .await;
    assert_eq!(alpha_edit.status, StatusCode::OK, "{}", alpha_edit.text);
    let alpha_audit: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.updated' \
           AND target_id = $2 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project)
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    let mut changed_fields: Vec<String> = alpha_audit["changed_fields"]
        .as_array()
        .expect("changed fields")
        .iter()
        .map(|value| value.as_str().expect("field").to_owned())
        .collect();
    changed_fields.sort();
    assert_eq!(
        changed_fields,
        vec![
            "deploy_policy",
            "name",
            "order",
            "protected",
            "provider_config",
            "required_approvals",
            "status",
            "target_branch",
            "target_tag",
            "url",
        ]
    );
    assert_eq!(alpha_audit["changes"]["target_branch"]["from"], Value::Null);
    assert_eq!(alpha_audit["changes"]["target_branch"]["to"], "develop");
    assert_eq!(alpha_audit["changes"]["required_approvals"]["from"], 1);
    assert_eq!(alpha_audit["changes"]["required_approvals"]["to"], 3);
    assert_eq!(alpha_audit["changes"]["protected"]["from"], false);
    assert_eq!(alpha_audit["changes"]["protected"]["to"], true);
    assert_eq!(alpha_audit["changes"]["deploy_policy"]["from"], "manual");
    assert_eq!(alpha_audit["changes"]["deploy_policy"]["to"], "auto");
    assert_eq!(
        alpha_audit["changes"]["provider_config"]["to"]["fake_outcome"],
        "fail"
    );
    assert_eq!(
        alpha_audit["changes"]["url"]["to"],
        "https://alpha.example.invalid/new"
    );
    assert_eq!(alpha_audit["changes"]["order"]["to"], 5);
    assert_eq!(alpha_audit["changes"]["name"]["to"], "Alpha renamed");
    assert_eq!(alpha_audit["changes"]["status"]["to"], "disabled");
    assert_eq!(alpha_audit["changes"]["target_tag"]["to"], "v1.2.3");
    assert!(alpha_audit["invalidated_current_deployment_id"].is_null());
}

#[tokio::test]
async fn production_rollback_is_bound_to_configured_destination_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_rollback_destination").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-prod-dest-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-prod-dest", "AT-S16 Prod Destination", owner).await;
    let owner_session = login(&app, "ats16-prod-dest-owner@example.test").await;
    for repository in ["atrium/prod-a", "atrium/prod-b"] {
        seed_secret_binding(
            pool,
            project,
            owner,
            "gitea_actions",
            "secret://atrium/gitea-token",
            &format!("https://gitea.example.invalid/{repository}"),
        )
        .await;
    }
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let production = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/prod-a",
                "workflow": "deploy.yml",
                "ref": "dev",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(production.status, StatusCode::OK, "{}", production.text);
    let production_id = env_id(&production);

    let task =
        seed_done_task_with_merge(pool, project, "Release task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Beta release",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: passed",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"]
        .as_str()
        .expect("candidate id")
        .to_owned();
    let candidate_head = candidate.body["manifest"]["head_commit"]
        .as_str()
        .expect("composed candidate head")
        .to_owned();
    let candidate_artifact_digest = candidate.body["manifest"]["artifact_digest"]
        .as_str()
        .expect("composed candidate artifact digest")
        .to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-1"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_deployment = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_deployment,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    // Production deployment confirmed on destination A.
    transport.push_responses(vec![
        fixture_response(json!({
            "id": 901,
            "html_url": "https://gitea.example.invalid/atrium/prod-a/actions/runs/901"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 901,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": candidate_head,
                    "version_tag": "beta-1",
                    "artifact_digest": candidate_artifact_digest,
                    "html_url": "https://gitea.example.invalid/atrium/prod-a/actions/runs/901"
                }
            ]
        })),
    ]);
    let mut prod_a_headers = owner_session.mutation_headers();
    prod_a_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-destination-a"),
    );
    let deployed_a = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-deployments"),
        prod_a_headers,
        Some(&json!({
            "beta_deployment_id": beta_deployment,
            "reason": "Release beta-1 to destination A",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(deployed_a.status, StatusCode::OK, "{}", deployed_a.text);
    let production_dep_a = deployment_id(&deployed_a);
    let confirmed_a = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &production_id,
        &production_dep_a,
    )
    .await;
    assert_eq!(confirmed_a.status, StatusCode::OK, "{}", confirmed_a.text);
    assert_eq!(confirmed_a.body["status"], "succeeded");
    assert_eq!(transport.request_count(), 2);
    assert!(
        transport
            .recorded_requests()
            .iter()
            .all(|request| request.url.contains("/repos/atrium/prod-a/")),
        "destination A dispatch/poll must target repository A"
    );
    let target_before_edit = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        target_before_edit.body["current_deployment"]["id"],
        production_dep_a
    );
    assert!(target_before_edit.body["previous_succeeded_deployment"].is_null());
    let env_before_edit = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        env_before_edit.body["current_deployment_id"],
        production_dep_a
    );
    let revision_before_edit = env_before_edit.body["revision"].as_u64().expect("revision");

    // Change production provider configuration to destination B. The old destination A
    // deployment must not remain current or be offered/valid as a rollback target.
    let edited = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{production_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/prod-b",
                "workflow": "deploy.yml",
                "ref": "dev",
                "secret_ref": "secret://atrium/gitea-token"
            },
            "expected_revision": revision_before_edit
        })),
    )
    .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.text);
    assert_eq!(
        edited.body["provider_config"]["repository"],
        "atrium/prod-b"
    );
    assert!(edited.body["current_deployment_id"].is_null());
    let persisted_current: Option<Uuid> = sqlx::query_scalar(
        "SELECT current_deployment_id FROM environments WHERE project_id = $1 AND id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&production_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(persisted_current, None);
    let target_after_edit = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        target_after_edit.status,
        StatusCode::OK,
        "{}",
        target_after_edit.text
    );
    assert!(target_after_edit.body["current_deployment"].is_null());
    assert!(
        target_after_edit.body["previous_succeeded_deployment"].is_null(),
        "old destination A deployment must not be offered as a rollback choice: {}",
        target_after_edit.text
    );
    assert_eq!(
        target_after_edit.body["latest_stable_beta"]["id"],
        beta_deployment
    );

    // A direct rollback request to the old destination A deployment is rejected with zero
    // provider dispatches and no deployment/current-state mutation.
    let rejected_rollback = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{production_id}/rollback"),
        owner_session.mutation_headers(),
        Some(&json!({
            "target_deployment_id": production_dep_a,
            "reason": "Attempt rollback to old destination"
        })),
    )
    .await;
    rejected_rollback.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        transport.request_count(),
        2,
        "rejected rollback must not dispatch any provider request"
    );
    let production_deployment_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments \
         WHERE project_id = $1 AND environment_id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&production_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(production_deployment_count, 1);
    let old_status_after_rejection: String = sqlx::query_scalar(
        "SELECT status FROM environment_deployments WHERE project_id = $1 AND id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&production_dep_a).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(old_status_after_rejection, "succeeded");
    let persisted_current_after_rejection: Option<Uuid> = sqlx::query_scalar(
        "SELECT current_deployment_id FROM environments WHERE project_id = $1 AND id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&production_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(persisted_current_after_rejection, None);

    // Matching destination B retains successful rollback behavior: two confirmed deployments on
    // B make the earlier B deployment selectable and rollback to it succeeds.
    transport.push_responses(vec![
        fixture_response(json!({
            "id": 902,
            "html_url": "https://gitea.example.invalid/atrium/prod-b/actions/runs/902"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 902,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": candidate_head,
                    "version_tag": "beta-1",
                    "artifact_digest": candidate_artifact_digest,
                    "html_url": "https://gitea.example.invalid/atrium/prod-b/actions/runs/902"
                }
            ]
        })),
        fixture_response(json!({
            "id": 903,
            "html_url": "https://gitea.example.invalid/atrium/prod-b/actions/runs/903"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 903,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": candidate_head,
                    "version_tag": "beta-1",
                    "artifact_digest": candidate_artifact_digest,
                    "html_url": "https://gitea.example.invalid/atrium/prod-b/actions/runs/903"
                }
            ]
        })),
        fixture_response(json!({
            "id": 904,
            "html_url": "https://gitea.example.invalid/atrium/prod-b/actions/runs/904"
        })),
        fixture_response(json!({
            "workflow_runs": [
                {
                    "id": 904,
                    "status": "completed",
                    "conclusion": "success",
                    "head_sha": candidate_head,
                    "version_tag": "beta-1",
                    "artifact_digest": candidate_artifact_digest,
                    "html_url": "https://gitea.example.invalid/atrium/prod-b/actions/runs/904"
                }
            ]
        })),
    ]);
    let mut prod_b1_headers = owner_session.mutation_headers();
    prod_b1_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-destination-b-1"),
    );
    let deployed_b1 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-deployments"),
        prod_b1_headers,
        Some(&json!({
            "beta_deployment_id": beta_deployment,
            "reason": "Release beta-1 to destination B (first)",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(deployed_b1.status, StatusCode::OK, "{}", deployed_b1.text);
    let production_dep_b1 = deployment_id(&deployed_b1);
    let confirmed_b1 = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &production_id,
        &production_dep_b1,
    )
    .await;
    assert_eq!(confirmed_b1.body["status"], "succeeded");
    let mut prod_b2_headers = owner_session.mutation_headers();
    prod_b2_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("prod-destination-b-2"),
    );
    let deployed_b2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-deployments"),
        prod_b2_headers,
        Some(&json!({
            "beta_deployment_id": beta_deployment,
            "reason": "Release beta-1 to destination B (second)",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(deployed_b2.status, StatusCode::OK, "{}", deployed_b2.text);
    let production_dep_b2 = deployment_id(&deployed_b2);
    let confirmed_b2 = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &production_id,
        &production_dep_b2,
    )
    .await;
    assert_eq!(confirmed_b2.body["status"], "succeeded");
    assert_eq!(transport.request_count(), 6);
    assert!(
        transport
            .recorded_requests()
            .iter()
            .skip(2)
            .all(|request| { request.url.contains("/repos/atrium/prod-b/") }),
        "all post-edit provider requests must target destination B"
    );
    let target_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(target_b.body["current_deployment"]["id"], production_dep_b2);
    assert_eq!(
        target_b.body["previous_succeeded_deployment"]["id"], production_dep_b1,
        "rollback choice must be the previous B deployment, never destination A: {}",
        target_b.text
    );
    let rollback_b = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{production_id}/rollback"),
        owner_session.mutation_headers(),
        Some(&json!({
            "target_deployment_id": production_dep_b1,
            "reason": "Rollback to previous B deployment"
        })),
    )
    .await;
    assert_eq!(rollback_b.status, StatusCode::OK, "{}", rollback_b.text);
    let rollback_b_id = deployment_id(&rollback_b);
    assert_eq!(rollback_b.body["status"], "building");
    let rollback_b_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &production_id,
        &rollback_b_id,
    )
    .await;
    assert_eq!(
        rollback_b_confirmed.status,
        StatusCode::OK,
        "{}",
        rollback_b_confirmed.text
    );
    assert_eq!(rollback_b_confirmed.body["status"], "succeeded");
    assert_eq!(transport.request_count(), 8);
    assert!(
        transport
            .recorded_requests()
            .iter()
            .skip(6)
            .all(|request| { request.url.contains("/repos/atrium/prod-b/") }),
        "rollback dispatch/poll must target the configured destination B"
    );
    let b2_status: String = sqlx::query_scalar(
        "SELECT status FROM environment_deployments WHERE project_id = $1 AND id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&production_dep_b2).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(b2_status, "rolled_back");
    let target_after_rollback = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        target_after_rollback.body["current_deployment"]["id"],
        rollback_b_id
    );
    let a_still_succeeded: String = sqlx::query_scalar(
        "SELECT status FROM environment_deployments WHERE project_id = $1 AND id = $2",
    )
    .bind(project)
    .bind(Uuid::parse_str(&production_dep_a).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(a_still_succeeded, "succeeded");
    let storage_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(snapshot::text || provider_handle::text || \
            COALESCE(error, ''), ' '), '') FROM environment_deployments WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!storage_text.contains("TEST_GITEA_SECRET_VALUE"));
}

#[tokio::test]
async fn rollback_explicit_and_implicit_replays_honor_frozen_revision_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_rollback_replay").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-rbreplay-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-rbreplay", "AT-S16 Rollback Replay", owner).await;
    let session = login(&app, "ats16-rbreplay-owner@example.test").await;

    let env_resp = create_env(
        &app,
        session.mutation_headers(),
        project,
        json!({
            "name": "Staging",
            "slug": "staging",
            "kind": "custom",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(env_resp.status, StatusCode::OK, "{}", env_resp.text);
    let env = env_id(&env_resp);

    let deploy_a = trigger(
        &app,
        session.mutation_headers(),
        project,
        &env,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v-a"}),
    )
    .await;
    assert_eq!(deploy_a.status, StatusCode::OK, "{}", deploy_a.text);
    let dep_a = deployment_id(&deploy_a);
    assert_eq!(
        refresh(&app, session.mutation_headers(), project, &env, &dep_a)
            .await
            .body["status"],
        "succeeded"
    );
    let deploy_b = trigger(
        &app,
        session.mutation_headers(),
        project,
        &env,
        json!({"source_type": "commit", "commit_sha": MERGE_B, "version_tag": "v-b"}),
    )
    .await;
    assert_eq!(deploy_b.status, StatusCode::OK, "{}", deploy_b.text);
    let dep_b = deployment_id(&deploy_b);
    assert_eq!(
        refresh(&app, session.mutation_headers(), project, &env, &dep_b)
            .await
            .body["status"],
        "succeeded"
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 2);

    // Explicit-key rollback: confirm with the frozen destination revision, then retry the exact
    // original request while active and after success (when the revision and current pointer
    // have moved). Every replay must return the same deployment and never dispatch again.
    let frozen_explicit_revision =
        environment_revision(&app, session.read_headers(), project, &env).await;
    let mut explicit_headers = session.mutation_headers();
    explicit_headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_static("rollback-explicit-replay"),
    );
    let explicit_body = json!({
        "target_deployment_id": dep_a,
        "reason": "Restore A explicitly",
        "expected_revision": frozen_explicit_revision
    });
    let explicit = rollback(
        &app,
        explicit_headers.clone(),
        project,
        &env,
        explicit_body.clone(),
    )
    .await;
    assert_eq!(explicit.status, StatusCode::OK, "{}", explicit.text);
    let explicit_dep = deployment_id(&explicit);
    assert_eq!(explicit.body["status"], "building");
    assert_eq!(explicit.header("x-atrium-idempotent-replay"), None);
    assert_eq!(provider_dispatch_count(pool, &env).await, 3);
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );

    let explicit_active_replay = rollback(
        &app,
        explicit_headers.clone(),
        project,
        &env,
        explicit_body.clone(),
    )
    .await;
    assert_eq!(
        explicit_active_replay.status,
        StatusCode::OK,
        "{}",
        explicit_active_replay.text
    );
    assert_eq!(deployment_id(&explicit_active_replay), explicit_dep);
    assert_eq!(
        explicit_active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 3);

    let explicit_confirmed = refresh(
        &app,
        session.mutation_headers(),
        project,
        &env,
        &explicit_dep,
    )
    .await;
    assert_eq!(explicit_confirmed.body["status"], "succeeded");
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&explicit_dep).unwrap())
    );
    assert!(
        environment_revision(&app, session.read_headers(), project, &env).await
            > frozen_explicit_revision
    );

    let explicit_post_replay = rollback(&app, explicit_headers, project, &env, explicit_body).await;
    assert_eq!(
        explicit_post_replay.status,
        StatusCode::OK,
        "{}",
        explicit_post_replay.text
    );
    assert_eq!(deployment_id(&explicit_post_replay), explicit_dep);
    assert_eq!(
        explicit_post_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&explicit_dep).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 3);

    // Implicit-key rollback after success: the original frozen revision must replay the durable
    // rollback even though current_deployment_id now points at the rollback itself. Target A stayed
    // succeeded across the previous explicit rollback/restore cycle.
    let deploy_c = trigger(
        &app,
        session.mutation_headers(),
        project,
        &env,
        json!({"source_type": "commit", "commit_sha": MERGE_C, "version_tag": "v-c"}),
    )
    .await;
    assert_eq!(deploy_c.status, StatusCode::OK, "{}", deploy_c.text);
    let dep_c = deployment_id(&deploy_c);
    assert_eq!(
        refresh(&app, session.mutation_headers(), project, &env, &dep_c)
            .await
            .body["status"],
        "succeeded"
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 4);
    let frozen_implicit_revision =
        environment_revision(&app, session.read_headers(), project, &env).await;
    let implicit_body = json!({
        "target_deployment_id": dep_a,
        "reason": "Restore A implicitly",
        "expected_revision": frozen_implicit_revision
    });
    let implicit = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        implicit_body.clone(),
    )
    .await;
    assert_eq!(implicit.status, StatusCode::OK, "{}", implicit.text);
    let implicit_dep = deployment_id(&implicit);
    assert_eq!(implicit.body["status"], "building");
    assert_eq!(implicit.header("x-atrium-idempotent-replay"), None);
    assert_eq!(provider_dispatch_count(pool, &env).await, 5);
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_c).unwrap())
    );

    let implicit_active_replay = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        implicit_body.clone(),
    )
    .await;
    assert_eq!(
        implicit_active_replay.status,
        StatusCode::OK,
        "{}",
        implicit_active_replay.text
    );
    assert_eq!(deployment_id(&implicit_active_replay), implicit_dep);
    assert_eq!(
        implicit_active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_c).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 5);

    let implicit_confirmed = refresh(
        &app,
        session.mutation_headers(),
        project,
        &env,
        &implicit_dep,
    )
    .await;
    assert_eq!(implicit_confirmed.body["status"], "succeeded");
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&implicit_dep).unwrap())
    );
    assert!(
        environment_revision(&app, session.read_headers(), project, &env).await
            > frozen_implicit_revision
    );

    let implicit_post_replay = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        implicit_body.clone(),
    )
    .await;
    assert_eq!(
        implicit_post_replay.status,
        StatusCode::OK,
        "{}",
        implicit_post_replay.text
    );
    assert_eq!(deployment_id(&implicit_post_replay), implicit_dep);
    assert_eq!(
        implicit_post_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&implicit_dep).unwrap())
    );
    let implicit_no_revision_replay = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        json!({
            "target_deployment_id": dep_a,
            "reason": "Restore A implicitly"
        }),
    )
    .await;
    assert_eq!(
        implicit_no_revision_replay.status,
        StatusCode::OK,
        "{}",
        implicit_no_revision_replay.text
    );
    assert_eq!(deployment_id(&implicit_no_revision_replay), implicit_dep);
    assert_eq!(
        implicit_no_revision_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&implicit_dep).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 5);
    assert_eq!(deployment_count(pool, &env).await, 5);
}

#[tokio::test]
async fn rollback_implicit_retry_replays_during_and_after_success_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_rollback_retry_replay").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-rbretry-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-rbretry", "AT-S16 Rollback Retry Replay", owner).await;
    let session = login(&app, "ats16-rbretry-owner@example.test").await;

    let env_resp = create_env(
        &app,
        session.mutation_headers(),
        project,
        json!({
            "name": "Staging",
            "slug": "staging",
            "kind": "custom",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(env_resp.status, StatusCode::OK, "{}", env_resp.text);
    let env = env_id(&env_resp);

    for (commit, tag) in [(MERGE_A, "v-a"), (MERGE_B, "v-b")] {
        let deploy = trigger(
            &app,
            session.mutation_headers(),
            project,
            &env,
            json!({"source_type": "commit", "commit_sha": commit, "version_tag": tag}),
        )
        .await;
        assert_eq!(deploy.status, StatusCode::OK, "{}", deploy.text);
        let dep = deployment_id(&deploy);
        assert_eq!(
            refresh(&app, session.mutation_headers(), project, &env, &dep)
                .await
                .body["status"],
            "succeeded"
        );
    }
    let dep_a: String = sqlx::query_scalar(
        "SELECT id::text FROM environment_deployments WHERE environment_id = $1 \
         AND version_tag = 'v-a'",
    )
    .bind(Uuid::parse_str(&env).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    let dep_b: String = sqlx::query_scalar(
        "SELECT id::text FROM environment_deployments WHERE environment_id = $1 \
         AND version_tag = 'v-b'",
    )
    .bind(Uuid::parse_str(&env).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 2);

    // Failure retry: failed implicit rollback is retried as a fresh deployment; replaying the
    // retry while active and after success returns that retry without another dispatch.
    assert_eq!(
        patch_provider_outcome(&app, session.mutation_headers(), project, &env, "fail")
            .await
            .status,
        StatusCode::OK
    );
    let failed_body = json!({
        "target_deployment_id": dep_a,
        "reason": "Restore A after failure",
        "expected_revision": environment_revision(&app, session.read_headers(), project, &env).await
    });
    let failed = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        failed_body.clone(),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let failed_dep = deployment_id(&failed);
    assert_eq!(failed.header("x-atrium-idempotent-replay"), None);
    assert_eq!(
        refresh(&app, session.mutation_headers(), project, &env, &failed_dep)
            .await
            .body["status"],
        "failed"
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 3);

    assert_eq!(
        patch_provider_outcome(&app, session.mutation_headers(), project, &env, "succeed")
            .await
            .status,
        StatusCode::OK
    );
    let retry_failure_body = json!({
        "target_deployment_id": dep_a,
        "reason": "Restore A after failure",
        "expected_revision": environment_revision(&app, session.read_headers(), project, &env).await
    });
    let retry_failure = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        retry_failure_body.clone(),
    )
    .await;
    assert_eq!(
        retry_failure.status,
        StatusCode::OK,
        "{}",
        retry_failure.text
    );
    let retry_failure_dep = deployment_id(&retry_failure);
    assert_ne!(retry_failure_dep, failed_dep);
    assert_eq!(retry_failure.body["status"], "building");
    assert_eq!(retry_failure.header("x-atrium-idempotent-replay"), None);
    assert_eq!(provider_dispatch_count(pool, &env).await, 4);
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );

    let active_retry_replay = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        retry_failure_body.clone(),
    )
    .await;
    assert_eq!(
        active_retry_replay.status,
        StatusCode::OK,
        "{}",
        active_retry_replay.text
    );
    assert_eq!(deployment_id(&active_retry_replay), retry_failure_dep);
    assert_eq!(
        active_retry_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_b).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 4);

    let retry_failure_confirmed = refresh(
        &app,
        session.mutation_headers(),
        project,
        &env,
        &retry_failure_dep,
    )
    .await;
    assert_eq!(retry_failure_confirmed.body["status"], "succeeded");
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&retry_failure_dep).unwrap())
    );
    let retry_failure_post_replay = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        retry_failure_body,
    )
    .await;
    assert_eq!(
        retry_failure_post_replay.status,
        StatusCode::OK,
        "{}",
        retry_failure_post_replay.text
    );
    assert_eq!(deployment_id(&retry_failure_post_replay), retry_failure_dep);
    assert_eq!(
        retry_failure_post_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&retry_failure_dep).unwrap())
    );
    let original_failure_replay =
        rollback(&app, session.mutation_headers(), project, &env, failed_body).await;
    assert_eq!(
        original_failure_replay.status,
        StatusCode::OK,
        "{}",
        original_failure_replay.text
    );
    assert_eq!(deployment_id(&original_failure_replay), retry_failure_dep);
    assert_eq!(
        original_failure_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&retry_failure_dep).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 4);

    // Cancellation retry: a cancelled implicit rollback is retried fresh, and replaying the
    // retry while active and after success keeps the same deployment/pointer/dispatch count.
    let deploy_c = trigger(
        &app,
        session.mutation_headers(),
        project,
        &env,
        json!({"source_type": "commit", "commit_sha": MERGE_C, "version_tag": "v-c"}),
    )
    .await;
    assert_eq!(deploy_c.status, StatusCode::OK, "{}", deploy_c.text);
    let dep_c = deployment_id(&deploy_c);
    assert_eq!(
        refresh(&app, session.mutation_headers(), project, &env, &dep_c)
            .await
            .body["status"],
        "succeeded"
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 5);
    let cancel_body = json!({
        "target_deployment_id": retry_failure_dep,
        "reason": "Restore rollback after cancellation",
        "expected_revision": environment_revision(&app, session.read_headers(), project, &env).await
    });
    let cancelled = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        cancel_body.clone(),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    let cancelled_dep = deployment_id(&cancelled);
    assert_eq!(cancelled.body["status"], "building");
    assert_eq!(provider_dispatch_count(pool, &env).await, 6);
    let cancelled_response = cancel_deployment(
        &app,
        session.mutation_headers(),
        project,
        &env,
        &cancelled_dep,
        "Cancel rollback attempt",
    )
    .await;
    assert_eq!(
        cancelled_response.status,
        StatusCode::OK,
        "{}",
        cancelled_response.text
    );
    assert_eq!(cancelled_response.body["status"], "cancelled");
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_c).unwrap())
    );

    let retry_cancel_body = json!({
        "target_deployment_id": retry_failure_dep,
        "reason": "Restore rollback after cancellation",
        "expected_revision": environment_revision(&app, session.read_headers(), project, &env).await
    });
    let retry_cancel = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        retry_cancel_body.clone(),
    )
    .await;
    assert_eq!(retry_cancel.status, StatusCode::OK, "{}", retry_cancel.text);
    let retry_cancel_dep = deployment_id(&retry_cancel);
    assert_ne!(retry_cancel_dep, cancelled_dep);
    assert_eq!(retry_cancel.body["status"], "building");
    assert_eq!(retry_cancel.header("x-atrium-idempotent-replay"), None);
    assert_eq!(provider_dispatch_count(pool, &env).await, 7);
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_c).unwrap())
    );

    let active_cancel_retry_replay = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        retry_cancel_body.clone(),
    )
    .await;
    assert_eq!(
        active_cancel_retry_replay.status,
        StatusCode::OK,
        "{}",
        active_cancel_retry_replay.text
    );
    assert_eq!(deployment_id(&active_cancel_retry_replay), retry_cancel_dep);
    assert_eq!(
        active_cancel_retry_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&dep_c).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 7);

    let retry_cancel_confirmed = refresh(
        &app,
        session.mutation_headers(),
        project,
        &env,
        &retry_cancel_dep,
    )
    .await;
    assert_eq!(retry_cancel_confirmed.body["status"], "succeeded");
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&retry_cancel_dep).unwrap())
    );
    let post_cancel_retry_replay = rollback(
        &app,
        session.mutation_headers(),
        project,
        &env,
        retry_cancel_body,
    )
    .await;
    assert_eq!(
        post_cancel_retry_replay.status,
        StatusCode::OK,
        "{}",
        post_cancel_retry_replay.text
    );
    assert_eq!(deployment_id(&post_cancel_retry_replay), retry_cancel_dep);
    assert_eq!(
        post_cancel_retry_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&retry_cancel_dep).unwrap())
    );
    let original_cancel_replay =
        rollback(&app, session.mutation_headers(), project, &env, cancel_body).await;
    assert_eq!(
        original_cancel_replay.status,
        StatusCode::OK,
        "{}",
        original_cancel_replay.text
    );
    assert_eq!(deployment_id(&original_cancel_replay), retry_cancel_dep);
    assert_eq!(
        original_cancel_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        current_deployment_pointer(pool, &env).await,
        Some(Uuid::parse_str(&retry_cancel_dep).unwrap())
    );
    assert_eq!(provider_dispatch_count(pool, &env).await, 7);
    assert_eq!(deployment_count(pool, &env).await, 7);
}

#[tokio::test]
async fn production_implicit_cancel_retry_replays_during_and_after_success_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_cancel_retry_replay").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-pcr-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-pcr", "AT-S16 Production Cancel Retry", owner).await;
    let owner_session = login(&app, "ats16-pcr-owner@example.test").await;

    let beta_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta_resp.status, StatusCode::OK, "{}", beta_resp.text);
    let beta_id = env_id(&beta_resp);
    let prod_resp = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(prod_resp.status, StatusCode::OK, "{}", prod_resp.text);
    let prod_id = env_id(&prod_resp);
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();
    let frozen_revision = prod_resp.body["revision"].as_u64().expect("revision");
    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");

    let task =
        seed_done_task_with_merge(pool, project, "Cancel retry task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Cancel retry candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: cancel retry",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let promoted = send_json(
        &app,
        Method::POST,
        &format!(
            "/api/v1/projects/{project}/environments/{beta_id}/candidates/{candidate_id}/promote"
        ),
        owner_session.mutation_headers(),
        Some(&json!({"version_tag": "beta-cancel-retry"})),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_dep = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    let request_body = json!({
        "beta_deployment_id": beta_dep,
        "reason": "Release cancel retry beta",
        "confirmed": true,
        "expected_revision": frozen_revision
    });
    let first = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_body),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let cancelled_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "building");
    assert_eq!(first.header("x-atrium-idempotent-replay"), None);
    assert_eq!(current_deployment_pointer(pool, &prod_id).await, None);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 1);

    let cancelled = cancel_deployment(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &cancelled_dep,
        "Cancel first production attempt",
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["status"], "cancelled");
    assert_eq!(current_deployment_pointer(pool, &prod_id).await, None);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 1);

    // Retrying the same no-key confirmation (still carrying the frozen destination revision)
    // creates a fresh deployment once the cancelled attempt is terminal.
    let retry = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_body),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    let retry_dep = deployment_id(&retry);
    assert_ne!(retry_dep, cancelled_dep);
    assert_eq!(retry.body["status"], "building");
    assert_eq!(retry.header("x-atrium-idempotent-replay"), None);
    assert_eq!(current_deployment_pointer(pool, &prod_id).await, None);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 2);

    let active_replay = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&request_body),
    )
    .await;
    assert_eq!(
        active_replay.status,
        StatusCode::OK,
        "{}",
        active_replay.text
    );
    assert_eq!(deployment_id(&active_replay), retry_dep);
    assert_eq!(
        active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(active_replay.body["status"], "building");
    assert_eq!(current_deployment_pointer(pool, &prod_id).await, None);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 2);

    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &retry_dep,
    )
    .await;
    assert_eq!(confirmed.body["status"], "succeeded", "{}", confirmed.text);
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&retry_dep).unwrap())
    );
    let revision_after_success: i64 =
        sqlx::query_scalar("SELECT revision FROM environments WHERE id = $1")
            .bind(prod_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(revision_after_success > i64::try_from(frozen_revision).unwrap());

    for body in [
        request_body.clone(),
        json!({
            "beta_deployment_id": beta_dep,
            "reason": "Release cancel retry beta",
            "confirmed": true
        }),
    ] {
        let replay = send_json(
            &app,
            Method::POST,
            &production_url,
            owner_session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
        assert_eq!(deployment_id(&replay), retry_dep);
        assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
        assert_eq!(replay.body["status"], "succeeded");
        assert_eq!(
            current_deployment_pointer(pool, &prod_id).await,
            Some(Uuid::parse_str(&retry_dep).unwrap())
        );
    }
    assert_eq!(deployment_count(pool, &prod_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &prod_id).await, 2);
}

#[tokio::test]
async fn beta_promotion_active_replay_and_fresh_retries_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_beta_promotion_replay").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-beta-replay-owner@example.test", "owner").await;
    let manager = seed_account(pool, "ats16-beta-replay-manager@example.test", "member").await;
    let project = seed_project(pool, "ats16-beta-replay", "AT-S16 Beta Replay", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    let manager_session = login(&app, "ats16-beta-replay-manager@example.test").await;

    let beta = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    assert_eq!(beta.body["revision"], 1);

    let task =
        seed_done_task_with_merge(pool, project, "Beta replay task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Beta replay candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: beta replay",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let candidate_head = candidate.body["manifest"]["head_commit"]
        .as_str()
        .expect("candidate head")
        .to_owned();
    let body = json!({"version_tag": "beta-replay", "expected_revision": 1});

    // First implicit promotion dispatches once and is active; replaying the exact request while
    // active must return the durable deployment instead of failing on the active-deployment guard.
    let first = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        body.clone(),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let first_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "building");
    assert_eq!(first.body["commit_sha"], candidate_head);
    assert_eq!(first.header("x-atrium-idempotent-replay"), None);
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);

    let active_replay = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        body.clone(),
    )
    .await;
    assert_eq!(
        active_replay.status,
        StatusCode::OK,
        "{}",
        active_replay.text
    );
    assert_eq!(deployment_id(&active_replay), first_dep);
    assert_eq!(
        active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(active_replay.body["status"], "building");
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);
    assert_eq!(current_deployment_pointer(pool, &beta_id).await, None);

    // Cancelling the active promotion makes the next no-key retry create exactly one fresh
    // deployment (new idempotency lineage), not replay the cancelled attempt forever.
    let cancelled = cancel_deployment(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &first_dep,
        "Cancel first beta attempt",
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);
    assert_eq!(cancelled.body["status"], "cancelled");
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);

    let retry = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        body.clone(),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    let retry_dep = deployment_id(&retry);
    assert_ne!(retry_dep, first_dep);
    assert_eq!(retry.body["status"], "building");
    assert_eq!(retry.header("x-atrium-idempotent-replay"), None);
    assert_eq!(deployment_count(pool, &beta_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 2);

    let active_retry_replay = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        body.clone(),
    )
    .await;
    assert_eq!(
        active_retry_replay.status,
        StatusCode::OK,
        "{}",
        active_retry_replay.text
    );
    assert_eq!(deployment_id(&active_retry_replay), retry_dep);
    assert_eq!(
        active_retry_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_count(pool, &beta_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 2);

    let confirmed = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &retry_dep,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_version_tag"], "beta-replay");
    assert_eq!(
        current_deployment_pointer(pool, &beta_id).await,
        Some(Uuid::parse_str(&retry_dep).unwrap())
    );
    let revision_after_success =
        environment_revision(&app, manager_session.read_headers(), project, &beta_id).await;
    assert!(revision_after_success > 1);

    // Replaying the original request (with its pre-success frozen revision) after success returns
    // the succeeded retry deployment without another dispatch.
    let post_success_replay = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        body.clone(),
    )
    .await;
    assert_eq!(
        post_success_replay.status,
        StatusCode::OK,
        "{}",
        post_success_replay.text
    );
    assert_eq!(deployment_id(&post_success_replay), retry_dep);
    assert_eq!(
        post_success_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(post_success_replay.body["status"], "succeeded");
    assert_eq!(deployment_count(pool, &beta_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 2);

    // Failed promotion retry: a failed attempt is also retried fresh with exactly one new
    // dispatch, and replaying the active retry keeps the same deployment.
    let outcome_patch = patch_provider_outcome(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        "fail",
    )
    .await;
    assert_eq!(
        outcome_patch.status,
        StatusCode::OK,
        "{}",
        outcome_patch.text
    );
    let revision_after_patch =
        environment_revision(&app, manager_session.read_headers(), project, &beta_id).await;
    let fail_body = json!({"version_tag": "beta-fail", "expected_revision": revision_after_patch});
    let failing = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        fail_body.clone(),
    )
    .await;
    assert_eq!(failing.status, StatusCode::OK, "{}", failing.text);
    let failing_dep = deployment_id(&failing);
    assert_eq!(failing.body["status"], "building");
    assert_eq!(failing.header("x-atrium-idempotent-replay"), None);
    assert_eq!(deployment_count(pool, &beta_id).await, 3);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 3);
    let failed_refresh = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &failing_dep,
    )
    .await;
    assert_eq!(
        failed_refresh.status,
        StatusCode::OK,
        "{}",
        failed_refresh.text
    );
    assert_eq!(failed_refresh.body["status"], "failed");
    assert_eq!(deployment_count(pool, &beta_id).await, 3);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 3);

    let failure_retry = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        fail_body.clone(),
    )
    .await;
    assert_eq!(
        failure_retry.status,
        StatusCode::OK,
        "{}",
        failure_retry.text
    );
    let failure_retry_dep = deployment_id(&failure_retry);
    assert_ne!(failure_retry_dep, failing_dep);
    assert_eq!(failure_retry.body["status"], "building");
    assert_eq!(failure_retry.header("x-atrium-idempotent-replay"), None);
    assert_eq!(deployment_count(pool, &beta_id).await, 4);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 4);

    let failure_retry_replay = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        fail_body,
    )
    .await;
    assert_eq!(
        failure_retry_replay.status,
        StatusCode::OK,
        "{}",
        failure_retry_replay.text
    );
    assert_eq!(deployment_id(&failure_retry_replay), failure_retry_dep);
    assert_eq!(
        failure_retry_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_count(pool, &beta_id).await, 4);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 4);
}

#[tokio::test]
async fn beta_promotion_explicit_key_replays_exactly_and_rejects_conflicts_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_beta_promotion_explicit").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-beta-explicit-owner@example.test", "owner").await;
    let manager = seed_account(pool, "ats16-beta-explicit-manager@example.test", "member").await;
    let project = seed_project(pool, "ats16-beta-explicit", "AT-S16 Beta Explicit", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    let manager_session = login(&app, "ats16-beta-explicit-manager@example.test").await;

    let beta = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);

    let task_a =
        seed_done_task_with_merge(pool, project, "Explicit task A", "done", Some(MERGE_A)).await;
    let task_b =
        seed_done_task_with_merge(pool, project, "Explicit task B", "done", Some(MERGE_B)).await;
    let candidate_a = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Explicit candidate A",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: explicit a",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_a.status, StatusCode::OK, "{}", candidate_a.text);
    let candidate_a_id = candidate_a.body["id"].as_str().unwrap().to_owned();
    let candidate_b = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Explicit candidate B",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: explicit b",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate_b.status, StatusCode::OK, "{}", candidate_b.text);
    let candidate_b_id = candidate_b.body["id"].as_str().unwrap().to_owned();
    assert_ne!(candidate_a_id, candidate_b_id);

    let explicit_headers = || {
        let mut headers = manager_session.mutation_headers();
        headers.insert(
            HeaderName::from_static("idempotency-key"),
            HeaderValue::from_static("beta-explicit-promotion"),
        );
        headers
    };
    let body = json!({"version_tag": "beta-1", "expected_revision": 1});
    let first = promote_beta_candidate(
        &app,
        explicit_headers(),
        project,
        &beta_id,
        &candidate_a_id,
        body.clone(),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let first_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "building");
    assert_eq!(first.header("x-atrium-idempotent-replay"), None);
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);

    let active_replay = promote_beta_candidate(
        &app,
        explicit_headers(),
        project,
        &beta_id,
        &candidate_a_id,
        body.clone(),
    )
    .await;
    assert_eq!(
        active_replay.status,
        StatusCode::OK,
        "{}",
        active_replay.text
    );
    assert_eq!(deployment_id(&active_replay), first_dep);
    assert_eq!(
        active_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);

    // Same explicit key, same candidate, different version tag -> idempotency conflict with no
    // deployment or provider dispatch.
    let tag_conflict = promote_beta_candidate(
        &app,
        explicit_headers(),
        project,
        &beta_id,
        &candidate_a_id,
        json!({"version_tag": "beta-2", "expected_revision": 1}),
    )
    .await;
    tag_conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);

    // Same explicit key, different candidate, same version tag -> idempotency conflict and the
    // other frozen candidate remains unpromoted.
    let candidate_conflict = promote_beta_candidate(
        &app,
        explicit_headers(),
        project,
        &beta_id,
        &candidate_b_id,
        body.clone(),
    )
    .await;
    candidate_conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);
    let candidate_b_state: (String, Option<Uuid>) = sqlx::query_as(
        "SELECT status, promoted_deployment_id FROM environment_candidates WHERE id = $1",
    )
    .bind(Uuid::parse_str(&candidate_b_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(candidate_b_state, ("frozen".to_owned(), None));

    // Confirm and replay the exact explicit-key request after success with its frozen revision.
    let confirmed = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &first_dep,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    let revision_after_success =
        environment_revision(&app, manager_session.read_headers(), project, &beta_id).await;
    assert!(revision_after_success > 1);
    let post_success_replay = promote_beta_candidate(
        &app,
        explicit_headers(),
        project,
        &beta_id,
        &candidate_a_id,
        body,
    )
    .await;
    assert_eq!(
        post_success_replay.status,
        StatusCode::OK,
        "{}",
        post_success_replay.text
    );
    assert_eq!(deployment_id(&post_success_replay), first_dep);
    assert_eq!(
        post_success_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(post_success_replay.body["status"], "succeeded");
    let tag_conflict_after_success = promote_beta_candidate(
        &app,
        explicit_headers(),
        project,
        &beta_id,
        &candidate_a_id,
        json!({"version_tag": "beta-2"}),
    )
    .await;
    tag_conflict_after_success.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);
}

#[tokio::test]
async fn terminal_provider_conclusions_persist_and_allow_subsequent_dispatch_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_terminal_provider_conclusions").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::default());
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-terminal-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-terminal", "AT-S16 Terminal Conclusions", owner).await;
    let owner_session = login(&app, "ats16-terminal-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/orchid",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Terminal Gitea lane",
            "slug": "terminal-gitea",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/orchid",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let env_id_value = env_id(&created);

    // Every terminal provider conclusion must persist as a terminal deployment state and leave
    // the environment dispatchable for the next deployment (never stuck active/building).
    let cases: Vec<(Option<&str>, &str)> = vec![
        (Some("cancelled"), "cancelled"),
        (Some("failure"), "failed"),
        (Some("timed_out"), "failed"),
        (Some("startup_failure"), "failed"),
        (Some("skipped"), "failed"),
        (Some("neutral"), "failed"),
        (Some("action_required"), "failed"),
        (Some("stale"), "failed"),
        (None, "failed"),
    ];
    for (index, (conclusion, expected_status)) in cases.iter().enumerate() {
        let run_number = 100 + index as u64;
        let commit = format!("{:040x}", index + 1);
        let tag = format!("v{}", index + 1);
        transport.push_responses(vec![fixture_response(json!({
            "id": run_number,
            "html_url": format!("https://gitea.example.invalid/atrium/orchid/actions/runs/{run_number}")
        }))]);
        let triggered = trigger(
            &app,
            owner_session.mutation_headers(),
            project,
            &env_id_value,
            json!({
                "source_type": "commit",
                "commit_sha": commit,
                "version_tag": tag
            }),
        )
        .await;
        assert_eq!(triggered.status, StatusCode::OK, "{}", triggered.text);
        let dep_id = deployment_id(&triggered);
        assert_eq!(triggered.body["status"], "building");

        let mut run_body = json!({
            "id": run_number,
            "status": "completed",
            "head_sha": commit,
            "version_tag": tag
        });
        if let Some(conclusion) = conclusion {
            run_body["conclusion"] = json!(conclusion);
        }
        transport.push_responses(vec![fixture_response(json!({"workflow_runs": [run_body]}))]);
        let refreshed = refresh(
            &app,
            owner_session.mutation_headers(),
            project,
            &env_id_value,
            &dep_id,
        )
        .await;
        assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
        assert_eq!(
            refreshed.body["status"].as_str(),
            Some(*expected_status),
            "conclusion {conclusion:?} must persist terminal status"
        );
        let persisted: (String, Option<OffsetDateTime>) =
            sqlx::query_as("SELECT status, finished_at FROM environment_deployments WHERE id = $1")
                .bind(Uuid::parse_str(&dep_id).unwrap())
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(persisted.0, *expected_status, "conclusion {conclusion:?}");
        assert!(
            persisted.1.is_some(),
            "terminal deployment must persist finished_at for {conclusion:?}"
        );
        assert_eq!(
            current_deployment_pointer(pool, &env_id_value).await,
            None,
            "terminal failure/cancel must not become the live deployment"
        );
        let active: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments \
             WHERE environment_id = $1 AND status IN ('queued','building','deploying')",
        )
        .bind(Uuid::parse_str(&env_id_value).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(active, 0, "terminal state must release the active slot");
    }
    let expected_cases = i64::try_from(cases.len()).expect("case count");
    assert_eq!(deployment_count(pool, &env_id_value).await, expected_cases);
    assert_eq!(
        provider_dispatch_count(pool, &env_id_value).await,
        expected_cases
    );
    assert_eq!(
        transport.request_count(),
        cases.len() * 2,
        "each terminal case needs exactly one dispatch and one status poll"
    );
}

#[tokio::test]
async fn beta_promotion_implicit_keys_support_max_tag_and_fresh_retries_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_beta_tag_length_keys").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-beta-tag-owner@example.test", "owner").await;
    let manager = seed_account(pool, "ats16-beta-tag-manager@example.test", "member").await;
    let project = seed_project(pool, "ats16-beta-tag", "AT-S16 Beta Tag Length", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    let manager_session = login(&app, "ats16-beta-tag-manager@example.test").await;

    let beta = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "fail"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let task =
        seed_done_task_with_merge(pool, project, "Beta tag task", "done", Some(MERGE_A)).await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        manager_session.mutation_headers(),
        Some(&json!({
            "name": "Beta tag candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: beta tag",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();

    // The longest accepted tag (256 chars) must produce valid implicit keys for the base attempt
    // and for a subsequent fresh retry after failure.
    let max_tag = "t".repeat(256);
    let body = json!({"version_tag": max_tag, "expected_revision": 1});
    let first = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        body.clone(),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let first_dep = deployment_id(&first);
    assert_eq!(first.body["status"], "building");
    assert_eq!(deployment_count(pool, &beta_id).await, 1);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 1);
    let failed = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &first_dep,
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    assert_eq!(failed.body["status"], "failed");

    let outcome_patch = patch_provider_outcome(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        "succeed",
    )
    .await;
    assert_eq!(
        outcome_patch.status,
        StatusCode::OK,
        "{}",
        outcome_patch.text
    );
    let retry_body = json!({"version_tag": max_tag});
    let retry = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        retry_body.clone(),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.text);
    let retry_dep = deployment_id(&retry);
    assert_ne!(retry_dep, first_dep);
    assert_eq!(retry.body["status"], "building");
    assert_eq!(retry.header("x-atrium-idempotent-replay"), None);
    assert_eq!(deployment_count(pool, &beta_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 2);

    let max_key_length: i64 = sqlx::query_scalar(
        "SELECT COALESCE(max(char_length(idempotency_key)), 0)::bigint \
         FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(Uuid::parse_str(&beta_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        max_key_length <= 300,
        "implicit promotion keys (including fresh retry) must fit the persisted key bound: {max_key_length}"
    );
    let fresh_keys: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments \
         WHERE environment_id = $1 AND idempotency_key LIKE '%:fresh:%'",
    )
    .bind(Uuid::parse_str(&beta_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(fresh_keys, 1);

    let confirmed = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &retry_dep,
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");
    assert_eq!(confirmed.body["confirmed_version_tag"], max_tag);
    let post_success_replay = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        retry_body,
    )
    .await;
    assert_eq!(
        post_success_replay.status,
        StatusCode::OK,
        "{}",
        post_success_replay.text
    );
    assert_eq!(deployment_id(&post_success_replay), retry_dep);
    assert_eq!(
        post_success_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(deployment_count(pool, &beta_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 2);

    // A tag beyond the accepted ref bound is rejected as validation before any deployment/dispatch.
    let too_long_tag = "t".repeat(257);
    let rejected = promote_beta_candidate(
        &app,
        manager_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        json!({"version_tag": too_long_tag}),
    )
    .await;
    rejected.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        rejected.body.to_string().contains("/version_tag"),
        "{}",
        rejected.text
    );
    assert_eq!(deployment_count(pool, &beta_id).await, 2);
    assert_eq!(provider_dispatch_count(pool, &beta_id).await, 2);
}

#[tokio::test]
async fn missing_or_mismatched_candidate_artifact_digest_never_produces_successful_beta_production_or_rollback_over_http()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_candidate_digest_gate").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-digest-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-digest", "AT-S16 Candidate Digest Gate", owner).await;
    let owner_session = login(&app, "ats16-digest-owner@example.test").await;
    let baseline = "1".repeat(40);
    let head_a = "2".repeat(40);
    let head_b = "3".repeat(40);
    let started = now();
    let task_a = seed_merged_task_with_history(
        pool,
        project,
        "Digest task A",
        MERGE_A,
        Some(&baseline),
        Some(&head_a),
        started + time::Duration::seconds(1),
    )
    .await;
    let task_b = seed_merged_task_with_history(
        pool,
        project,
        "Digest task B depends on A",
        MERGE_B,
        Some(MERGE_A),
        Some(&head_b),
        started + time::Duration::seconds(2),
    )
    .await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "missing_digest"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let prod = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {"provider": "fake", "fake_outcome": "missing_digest"}
        }),
    )
    .await;
    assert_eq!(prod.status, StatusCode::OK, "{}", prod.text);
    let prod_id = env_id(&prod);
    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");

    // Beta candidate #1: missing and mismatched provider digests both fail closed; only the
    // matching digest can confirm a succeeded beta deployment pointing at the candidate.
    let candidate1 = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Digest candidate one",
            "task_ids": [task_a.to_string()],
            "tests_passed": true,
            "test_summary": "fake composition tests passed",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate1.status, StatusCode::OK, "{}", candidate1.text);
    let candidate1_id = candidate1.body["id"].as_str().unwrap().to_owned();
    let digest1 = candidate1.body["manifest"]["artifact_digest"]
        .as_str()
        .expect("candidate1 digest")
        .to_owned();

    let beta_missing = promote_beta_candidate(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &candidate1_id,
        json!({"version_tag": "beta-digest-1"}),
    )
    .await;
    assert_eq!(beta_missing.status, StatusCode::OK, "{}", beta_missing.text);
    let beta_missing_dep = deployment_id(&beta_missing);
    let beta_missing_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_missing_dep,
    )
    .await;
    assert_eq!(
        beta_missing_refresh.status,
        StatusCode::OK,
        "{}",
        beta_missing_refresh.text
    );
    assert_eq!(beta_missing_refresh.body["status"], "failed");
    assert_eq!(
        beta_missing_refresh.body["error"],
        "missing_artifact_digest_confirmation"
    );
    assert_eq!(
        beta_missing_refresh.body["confirmed_commit_sha"],
        Value::Null
    );
    assert_eq!(current_deployment_pointer(pool, &beta_id).await, None);

    let beta_patched = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        "mismatch_digest",
    )
    .await;
    assert_eq!(beta_patched.status, StatusCode::OK, "{}", beta_patched.text);
    let beta_revision = beta_patched.body["revision"].as_u64().expect("revision");
    let beta_mismatch = promote_beta_candidate(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &candidate1_id,
        json!({"version_tag": "beta-digest-1", "expected_revision": beta_revision}),
    )
    .await;
    assert_eq!(
        beta_mismatch.status,
        StatusCode::OK,
        "{}",
        beta_mismatch.text
    );
    let beta_mismatch_dep = deployment_id(&beta_mismatch);
    assert_ne!(beta_mismatch_dep, beta_missing_dep);
    let beta_mismatch_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_mismatch_dep,
    )
    .await;
    assert_eq!(beta_mismatch_refresh.body["status"], "failed");
    assert_eq!(
        beta_mismatch_refresh.body["error"],
        "artifact_digest_mismatch"
    );
    assert_eq!(
        beta_mismatch_refresh.body["confirmed_commit_sha"],
        Value::Null
    );
    assert_eq!(current_deployment_pointer(pool, &beta_id).await, None);

    let beta_fixed = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        "succeed",
    )
    .await;
    assert_eq!(beta_fixed.status, StatusCode::OK, "{}", beta_fixed.text);
    let beta_revision = beta_fixed.body["revision"].as_u64().expect("revision");
    let beta_success = promote_beta_candidate(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &candidate1_id,
        json!({"version_tag": "beta-digest-1", "expected_revision": beta_revision}),
    )
    .await;
    assert_eq!(beta_success.status, StatusCode::OK, "{}", beta_success.text);
    let beta_dep1 = deployment_id(&beta_success);
    let beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep1,
    )
    .await;
    assert_eq!(beta_confirmed.body["status"], "succeeded");
    assert_eq!(beta_confirmed.body["snapshot"]["artifact_digest"], digest1);
    assert_eq!(
        current_deployment_pointer(pool, &beta_id).await,
        Some(Uuid::parse_str(&beta_dep1).unwrap())
    );

    let production_url =
        format!("/api/v1/projects/{project}/environments/{prod_id}/production-deployments");
    let prod_missing = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep1,
            "reason": "Production digest gate missing",
            "confirmed": true,
            "expected_revision": environment_revision(
                &app,
                owner_session.read_headers(),
                project,
                &prod_id,
            )
            .await
        })),
    )
    .await;
    assert_eq!(prod_missing.status, StatusCode::OK, "{}", prod_missing.text);
    let prod_missing_dep = deployment_id(&prod_missing);
    let prod_missing_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_missing_dep,
    )
    .await;
    assert_eq!(prod_missing_refresh.body["status"], "failed");
    assert_eq!(
        prod_missing_refresh.body["error"],
        "missing_artifact_digest_confirmation"
    );
    assert_eq!(current_deployment_pointer(pool, &prod_id).await, None);

    let prod_patched = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        "mismatch_digest",
    )
    .await;
    assert_eq!(prod_patched.status, StatusCode::OK, "{}", prod_patched.text);
    let prod_mismatch = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep1,
            "reason": "Production digest gate mismatch",
            "confirmed": true,
            "expected_revision": prod_patched.body["revision"]
        })),
    )
    .await;
    assert_eq!(
        prod_mismatch.status,
        StatusCode::OK,
        "{}",
        prod_mismatch.text
    );
    let prod_mismatch_dep = deployment_id(&prod_mismatch);
    let prod_mismatch_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_mismatch_dep,
    )
    .await;
    assert_eq!(prod_mismatch_refresh.body["status"], "failed");
    assert_eq!(
        prod_mismatch_refresh.body["error"],
        "artifact_digest_mismatch"
    );
    assert_eq!(current_deployment_pointer(pool, &prod_id).await, None);

    let prod_fixed = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        "succeed",
    )
    .await;
    assert_eq!(prod_fixed.status, StatusCode::OK, "{}", prod_fixed.text);
    let prod_success = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep1,
            "reason": "Production digest gate matching",
            "confirmed": true,
            "expected_revision": prod_fixed.body["revision"]
        })),
    )
    .await;
    assert_eq!(prod_success.status, StatusCode::OK, "{}", prod_success.text);
    let prod_dep1 = deployment_id(&prod_success);
    let prod_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep1,
    )
    .await;
    assert_eq!(prod_confirmed.body["status"], "succeeded");
    assert_eq!(prod_confirmed.body["snapshot"]["artifact_digest"], digest1);
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&prod_dep1).unwrap())
    );

    // A second stable beta snapshot and production deployment give rollback a previous succeeded
    // production deployment to target while keeping the second deployment live.
    let candidate2 = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Digest candidate two",
            "task_ids": [task_a.to_string(), task_b.to_string()],
            "tests_passed": true,
            "test_summary": "fake composition tests passed for A and B",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate2.status, StatusCode::OK, "{}", candidate2.text);
    let candidate2_id = candidate2.body["id"].as_str().unwrap().to_owned();
    let beta_success2 = promote_beta_candidate(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &candidate2_id,
        json!({"version_tag": "beta-digest-2"}),
    )
    .await;
    assert_eq!(
        beta_success2.status,
        StatusCode::OK,
        "{}",
        beta_success2.text
    );
    let beta_dep2 = deployment_id(&beta_success2);
    let beta_confirmed2 = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_dep2,
    )
    .await;
    assert_eq!(beta_confirmed2.body["status"], "succeeded");

    let prod_success2 = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_dep2,
            "reason": "Second production deployment",
            "confirmed": true,
            "expected_revision": environment_revision(
                &app,
                owner_session.read_headers(),
                project,
                &prod_id,
            )
            .await
        })),
    )
    .await;
    assert_eq!(
        prod_success2.status,
        StatusCode::OK,
        "{}",
        prod_success2.text
    );
    let prod_dep2 = deployment_id(&prod_success2);
    let prod_confirmed2 = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &prod_dep2,
    )
    .await;
    assert_eq!(prod_confirmed2.body["status"], "succeeded");
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&prod_dep2).unwrap())
    );

    // Rollback targets propagate the candidate artifact digest; missing or mismatched rollback
    // digests fail closed and never supersede the live production deployment.
    let prod_missing_rollback = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        "missing_digest",
    )
    .await;
    assert_eq!(
        prod_missing_rollback.status,
        StatusCode::OK,
        "{}",
        prod_missing_rollback.text
    );
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&prod_dep2).unwrap()),
        "fake provider destination binding keeps the live deployment current across outcome changes"
    );
    let rollback_missing = rollback(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        json!({
            "target_deployment_id": prod_dep1,
            "reason": "Rollback digest gate missing",
            "expected_revision": prod_missing_rollback.body["revision"]
        }),
    )
    .await;
    assert_eq!(
        rollback_missing.status,
        StatusCode::OK,
        "{}",
        rollback_missing.text
    );
    let rollback_missing_dep = deployment_id(&rollback_missing);
    let rollback_missing_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &rollback_missing_dep,
    )
    .await;
    assert_eq!(rollback_missing_refresh.body["status"], "failed");
    assert_eq!(
        rollback_missing_refresh.body["error"],
        "missing_artifact_digest_confirmation"
    );
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&prod_dep2).unwrap())
    );
    let live_status: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&prod_dep2).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(live_status, "succeeded");

    let prod_mismatch_rollback = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        "mismatch_digest",
    )
    .await;
    assert_eq!(
        prod_mismatch_rollback.status,
        StatusCode::OK,
        "{}",
        prod_mismatch_rollback.text
    );
    let rollback_mismatch = rollback(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        json!({
            "target_deployment_id": prod_dep1,
            "reason": "Rollback digest gate mismatch",
            "expected_revision": prod_mismatch_rollback.body["revision"]
        }),
    )
    .await;
    assert_eq!(
        rollback_mismatch.status,
        StatusCode::OK,
        "{}",
        rollback_mismatch.text
    );
    let rollback_mismatch_dep = deployment_id(&rollback_mismatch);
    assert_ne!(rollback_mismatch_dep, rollback_missing_dep);
    let rollback_mismatch_refresh = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &rollback_mismatch_dep,
    )
    .await;
    assert_eq!(rollback_mismatch_refresh.body["status"], "failed");
    assert_eq!(
        rollback_mismatch_refresh.body["error"],
        "artifact_digest_mismatch"
    );
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&prod_dep2).unwrap())
    );

    let prod_fixed_rollback = patch_provider_outcome(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        "succeed",
    )
    .await;
    assert_eq!(
        prod_fixed_rollback.status,
        StatusCode::OK,
        "{}",
        prod_fixed_rollback.text
    );
    let rollback_success = rollback(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        json!({
            "target_deployment_id": prod_dep1,
            "reason": "Rollback digest gate matching",
            "expected_revision": prod_fixed_rollback.body["revision"]
        }),
    )
    .await;
    assert_eq!(
        rollback_success.status,
        StatusCode::OK,
        "{}",
        rollback_success.text
    );
    let rollback_success_dep = deployment_id(&rollback_success);
    let rollback_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &prod_id,
        &rollback_success_dep,
    )
    .await;
    assert_eq!(rollback_confirmed.body["status"], "succeeded");
    assert_eq!(
        rollback_confirmed.body["snapshot"]["artifact_digest"],
        digest1
    );
    assert_eq!(
        current_deployment_pointer(pool, &prod_id).await,
        Some(Uuid::parse_str(&rollback_success_dep).unwrap())
    );
}

#[tokio::test]
async fn tampered_conflicting_url_aliases_with_owner_bound_secret_fail_closed_without_unauthorized_requests_over_http()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_tampered_alias_gate").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id": 11,
            "html_url": "https://gitea.example.invalid/atrium/app/actions/runs/11"
        }),
    )]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-tamper-alias-owner@example.test", "owner").await;
    let project = seed_project(
        pool,
        "ats16-tamper-alias",
        "AT-S16 Tampered Alias Gate",
        owner,
    )
    .await;
    let owner_session = login(&app, "ats16-tamper-alias-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/app",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Authorized alpha",
            "slug": "authorized-alpha",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/app",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let environment_id = env_id(&created);
    let environment_uuid = Uuid::parse_str(&environment_id).unwrap();
    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({
            "source_type": "commit",
            "commit_sha": MERGE_A,
            "version_tag": "v1"
        }),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    assert_eq!(dispatched.body["status"], "building");
    assert_eq!(transport.request_count(), 1);
    let deployment_id = deployment_id(&dispatched);
    let first = transport.recorded_requests().remove(0);
    assert!(
        first
            .url
            .starts_with("https://gitea.example.invalid/api/v1/repos/atrium/app/"),
        "{}",
        first.url
    );

    // Simulate a stale/tampered persisted config where the canonical base_url stays authorized
    // but the second URL alias points at an unauthorized host. Owner-authorized secret bindings
    // must never be forwarded to the conflicting alias on cancel, refresh or a new trigger.
    sqlx::query(
        "UPDATE environments SET provider_config =             jsonb_set(provider_config, '{gitea_url}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(environment_uuid)
    .bind("https://attacker.example.invalid")
    .execute(pool)
    .await
    .unwrap();

    let cancel = cancel_deployment(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment_id,
        "conflicting alias must not cancel through unauthorized host",
    )
    .await;
    cancel.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(
        transport.request_count(),
        1,
        "tampered conflicting aliases must never send the owner-bound secret on cancel"
    );

    let refreshed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment_id,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "failed");
    assert!(
        refreshed.body["error"]
            .as_str()
            .is_some_and(|error| error.contains("secret_binding_denied")
                || error.contains("conflicting_url_aliases")),
        "{}",
        refreshed.text
    );
    assert_eq!(
        transport.request_count(),
        1,
        "tampered conflicting aliases must never send the owner-bound secret on refresh"
    );

    let second = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({
            "source_type": "commit",
            "commit_sha": MERGE_B,
            "version_tag": "v2"
        }),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.body["status"], "failed");
    assert!(
        second.text.contains("secret_binding_denied")
            || second.text.contains("conflicting_url_aliases"),
        "{}",
        second.text
    );
    assert_eq!(
        transport.request_count(),
        1,
        "tampered conflicting aliases must never send the owner-bound secret on trigger"
    );
    assert!(
        transport.recorded_requests().iter().all(|request| request
            .url
            .starts_with("https://gitea.example.invalid/api/v1/repos/atrium/app/")
            && !request.url.contains("attacker.example.invalid")),
        "no outbound request may target an unauthorized destination"
    );

    // A persisted mixed-case alias key conflicts with the canonical authorized base_url and is
    // rejected before secret resolution or any outbound request as well.
    sqlx::query(
        "UPDATE environments SET provider_config = \
            (provider_config - 'gitea_url') || jsonb_build_object('Gitea_Url', to_jsonb($2::text)) \
         WHERE id = $1",
    )
    .bind(environment_uuid)
    .bind("https://attacker.example.invalid")
    .execute(pool)
    .await
    .unwrap();
    let third = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({
            "source_type": "commit",
            "commit_sha": MERGE_C,
            "version_tag": "v3"
        }),
    )
    .await;
    assert_eq!(third.status, StatusCode::OK, "{}", third.text);
    assert_eq!(third.body["status"], "failed");
    assert!(
        third.text.contains("secret_binding_denied")
            || third.text.contains("conflicting_url_aliases"),
        "{}",
        third.text
    );
    assert_eq!(
        transport.request_count(),
        1,
        "mixed-case tampered conflicting aliases must never send the owner-bound secret"
    );
    assert!(
        transport.recorded_requests().iter().all(|request| request
            .url
            .starts_with("https://gitea.example.invalid/api/v1/repos/atrium/app/")
            && !request.url.contains("attacker.example.invalid")),
        "no outbound request may target an unauthorized destination"
    );
    let persisted_secret_leak: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM environment_deployments WHERE environment_id = $1          AND (COALESCE(error, '') || provider_handle::text || snapshot::text) LIKE '%TEST_GITEA_SECRET_VALUE%')",
    )
    .bind(environment_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!persisted_secret_leak);
}

#[tokio::test]
async fn conflicting_webhook_url_aliases_with_owner_bound_secret_never_dispatch_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_webhook_alias_gate").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({"run_id": "run-1", "run_url": "https://ci.example.invalid/runs/run-1"}),
    )]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/webhook-hmac".to_owned(),
        "TEST_WEBHOOK_SECRET".to_owned(),
    )]);
    let webhook = GenericWebhookProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_webhook(webhook),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-webhook-alias-owner@example.test", "owner").await;
    let project = seed_project(
        pool,
        "ats16-webhook-alias",
        "AT-S16 Webhook Alias Gate",
        owner,
    )
    .await;
    let owner_session = login(&app, "ats16-webhook-alias-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "generic_webhook",
        "secret://atrium/webhook-hmac",
        "https://ci.example.invalid/hooks/deploy",
    )
    .await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "generic_webhook",
        "secret://atrium/webhook-hmac",
        "https://ci.example.invalid/status/1",
    )
    .await;

    for (slug, webhook_url, url) in [
        (
            "webhook-alias-unauthorized-first",
            "https://unauthorized.example.invalid/hooks/deploy",
            "https://ci.example.invalid/hooks/deploy",
        ),
        (
            "webhook-alias-unauthorized-second",
            "https://ci.example.invalid/hooks/deploy",
            "https://unauthorized.example.invalid/hooks/deploy",
        ),
    ] {
        let conflicting = create_env(
            &app,
            owner_session.mutation_headers(),
            project,
            json!({
                "name": slug,
                "slug": slug,
                "kind": "custom",
                "provider_config": {
                    "provider": "generic_webhook",
                    "webhook_url": webhook_url,
                    "url": url,
                    "status_url": "https://ci.example.invalid/status/1",
                    "secret_ref": "secret://atrium/webhook-hmac"
                }
            }),
        )
        .await;
        conflicting.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            conflicting.text.contains("conflicting_url_aliases"),
            "{}",
            conflicting.text
        );
    }
    for (slug, provider_config) in [
        (
            "webhook-alias-case-variant",
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "URL": "https://unauthorized.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ),
        (
            "webhook-status-alias-case-variant",
            json!({
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "STATUS_URL": "https://unauthorized.example.invalid/status/2",
                "secret_ref": "secret://atrium/webhook-hmac"
            }),
        ),
    ] {
        let mixed_case = create_env(
            &app,
            owner_session.mutation_headers(),
            project,
            json!({
                "name": slug,
                "slug": slug,
                "kind": "custom",
                "provider_config": provider_config
            }),
        )
        .await;
        mixed_case.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert!(
            mixed_case.text.contains("unknown_key"),
            "{}",
            mixed_case.text
        );
    }
    let environment_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM environments WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(environment_count, 0);
    assert_eq!(
        transport.request_count(),
        0,
        "conflicting webhook URL aliases must never send the owner-bound secret"
    );

    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Authorized webhook",
            "slug": "authorized-webhook",
            "kind": "custom",
            "provider_config": {
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "url": "https://ci.example.invalid/hooks/deploy/",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let environment_id = env_id(&created);
    let conflicting_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{environment_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "url": "https://unauthorized.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            },
            "expected_revision": created.body["revision"]
        })),
    )
    .await;
    conflicting_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        conflicting_patch.text.contains("conflicting_url_aliases"),
        "{}",
        conflicting_patch.text
    );
    let mixed_case_patch = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project}/environments/{environment_id}"),
        owner_session.mutation_headers(),
        Some(&json!({
            "provider_config": {
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "URL": "https://unauthorized.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            },
            "expected_revision": created.body["revision"]
        })),
    )
    .await;
    mixed_case_patch.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        mixed_case_patch.text.contains("unknown_key")
            || mixed_case_patch.text.contains("conflicting_url_aliases"),
        "{}",
        mixed_case_patch.text
    );
    let stored_config: Value =
        sqlx::query_scalar("SELECT provider_config FROM environments WHERE id = $1")
            .bind(Uuid::parse_str(&environment_id).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        stored_config["webhook_url"],
        "https://ci.example.invalid/hooks/deploy"
    );
    assert_eq!(transport.request_count(), 0);

    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v1"}),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    assert_eq!(dispatched.body["status"], "building");
    assert_eq!(transport.request_count(), 1);
    let sent = transport.recorded_requests().remove(0);
    assert_eq!(sent.url, "https://ci.example.invalid/hooks/deploy");
    assert!(!format!("{sent:?}").contains("TEST_WEBHOOK_SECRET"));

    // Tamper the persisted config so `url` conflicts with the authorized `webhook_url`. In-flight
    // cancel and refresh must fail closed without signing/sending to the unauthorized destination.
    let environment_uuid = Uuid::parse_str(&environment_id).unwrap();
    sqlx::query(
        "UPDATE environments SET provider_config =             jsonb_set(provider_config, '{url}', to_jsonb($2::text)) WHERE id = $1",
    )
    .bind(environment_uuid)
    .bind("https://unauthorized.example.invalid/hooks/deploy")
    .execute(pool)
    .await
    .unwrap();
    let deployment_id = deployment_id(&dispatched);
    let cancel = cancel_deployment(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment_id,
        "conflicting webhook alias must not send to unauthorized host",
    )
    .await;
    cancel.assert_error(StatusCode::CONFLICT, "conflict");
    assert_eq!(transport.request_count(), 1);
    let refreshed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment_id,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "failed");
    assert!(
        refreshed.body["error"]
            .as_str()
            .is_some_and(|error| error.contains("secret_binding_denied")
                || error.contains("conflicting_url_aliases")),
        "{}",
        refreshed.text
    );
    assert_eq!(
        transport.request_count(),
        1,
        "tampered conflicting webhook aliases must never send additional requests"
    );
    assert!(
        transport.recorded_requests().iter().all(|request| request
            .url
            .starts_with("https://ci.example.invalid/")
            && !request.url.contains("unauthorized.example.invalid")),
        "no webhook request may target an unauthorized destination"
    );
}

#[tokio::test]
async fn production_refresh_and_cancel_require_human_approval_operator_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_prod_refresh_cancel_auth").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id": 901,
            "html_url": "https://gitea.example.invalid/atrium/prod-auth/actions/runs/901"
        }),
    )]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-prod-ops-owner@example.test", "owner").await;
    let manager = seed_account(pool, "ats16-prod-ops-manager@example.test", "member").await;
    let member = seed_account(pool, "ats16-prod-ops-member@example.test", "member").await;
    let project = seed_project(pool, "ats16-prod-ops-auth", "AT-S16 Prod Ops Auth", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    add_membership(pool, project, member, "member", owner).await;
    let owner_session = login(&app, "ats16-prod-ops-owner@example.test").await;
    let manager_session = login(&app, "ats16-prod-ops-manager@example.test").await;
    let member_session = login(&app, "ats16-prod-ops-member@example.test").await;
    let (manager_deploy_pat, _) = create_pat(
        pool,
        manager,
        &[project],
        &["environment:read", "environment:deploy"],
        false,
        "prod-ops-deploy",
    )
    .await;
    let (member_deploy_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["environment:read", "environment:deploy"],
        false,
        "prod-ops-member-deploy",
    )
    .await;
    let (manager_approve_pat, _) = create_pat(
        pool,
        manager,
        &[project],
        &[
            "environment:read",
            "environment:approve",
            "environment:deploy",
        ],
        false,
        "prod-ops-approve",
    )
    .await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/prod-auth",
    )
    .await;

    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta",
            "slug": "beta",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let production = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/prod-auth",
                "workflow": "deploy.yml",
                "ref": "dev",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(production.status, StatusCode::OK, "{}", production.text);
    let production_id = env_id(&production);

    let task =
        seed_done_task_with_merge(pool, project, "Production auth task", "done", Some(MERGE_A))
            .await;
    let candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Beta release",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "cargo test: passed",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
    let candidate_id = candidate.body["id"].as_str().unwrap().to_owned();
    let candidate_head = candidate.body["manifest"]["head_commit"]
        .as_str()
        .expect("candidate head")
        .to_owned();
    let promoted = promote_beta_candidate(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &candidate_id,
        json!({"version_tag": "beta-1"}),
    )
    .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
    let beta_deployment = deployment_id(&promoted);
    let beta_confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &beta_id,
        &beta_deployment,
    )
    .await;
    assert_eq!(
        beta_confirmed.status,
        StatusCode::OK,
        "{}",
        beta_confirmed.text
    );
    assert_eq!(beta_confirmed.body["status"], "succeeded");

    let deployed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-deployments"),
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_deployment,
            "reason": "Release beta-1 to production",
            "confirmed": true
        })),
    )
    .await;
    assert_eq!(deployed.status, StatusCode::OK, "{}", deployed.text);
    let production_deployment = deployment_id(&deployed);
    assert_eq!(deployment_count(pool, &production_id).await, 1);

    // Only the initial dispatch reached the provider so far.
    assert_eq!(transport.request_count(), 1);
    let audit_count_before_denied: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();

    // Unauthorized principals must be denied before any provider call and leave the deployment
    // state untouched. Deploy-only PATs and approve-scoped PATs are not production operators.
    let unauthorized = [
        (
            "member session",
            member_session.mutation_headers(),
            "forbidden",
        ),
        (
            "member deploy PAT",
            bearer_headers(&member_deploy_pat),
            "forbidden",
        ),
        (
            "manager deploy PAT",
            bearer_headers(&manager_deploy_pat),
            "insufficient_scope",
        ),
        (
            "manager approve PAT",
            bearer_headers(&manager_approve_pat),
            "forbidden",
        ),
    ];
    for (label, headers, code) in unauthorized {
        let denied_refresh = refresh(
            &app,
            headers.clone(),
            project,
            &production_id,
            &production_deployment,
        )
        .await;
        assert_eq!(
            denied_refresh.status,
            StatusCode::FORBIDDEN,
            "{label} refresh: {}",
            denied_refresh.text
        );
        assert_eq!(
            denied_refresh.body["error"]["code"], code,
            "{label} refresh body"
        );
        let denied_cancel = cancel_deployment(
            &app,
            headers,
            project,
            &production_id,
            &production_deployment,
            "Unauthorized cancel",
        )
        .await;
        assert_eq!(
            denied_cancel.status,
            StatusCode::FORBIDDEN,
            "{label} cancel: {}",
            denied_cancel.text
        );
        assert_eq!(
            denied_cancel.body["error"]["code"], code,
            "{label} cancel body"
        );
    }
    assert_eq!(
        transport.request_count(),
        1,
        "denied production refresh/cancel must never call the provider"
    );
    let unchanged_status: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(Uuid::parse_str(&production_deployment).unwrap())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(unchanged_status, "building");
    assert_eq!(current_deployment_pointer(pool, &production_id).await, None);
    assert_eq!(
        provider_dispatch_count(pool, &production_id).await,
        1,
        "no duplicate provider dispatch after denied operations"
    );
    let audit_count_after_denied: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        audit_count_after_denied, audit_count_before_denied,
        "denied refresh/cancel must not be audited as mutations"
    );

    // Authorized human manager can refresh (poll provider) and owner can cancel production.
    transport.push_responses(vec![
        fixture_response(json!({
            "workflow_runs": [{
                "id": 901,
                "status": "running",
                "head_sha": candidate_head,
                "version_tag": "beta-1"
            }]
        })),
        fixture_response(json!({"status": "cancelled"})),
    ]);
    let manager_refresh = refresh(
        &app,
        manager_session.mutation_headers(),
        project,
        &production_id,
        &production_deployment,
    )
    .await;
    assert_eq!(
        manager_refresh.status,
        StatusCode::OK,
        "{}",
        manager_refresh.text
    );
    assert_eq!(manager_refresh.body["status"], "building");
    assert_eq!(transport.request_count(), 2);
    let owner_cancel = cancel_deployment(
        &app,
        owner_session.mutation_headers(),
        project,
        &production_id,
        &production_deployment,
        "Authorized production cancel",
    )
    .await;
    assert_eq!(owner_cancel.status, StatusCode::OK, "{}", owner_cancel.text);
    assert_eq!(owner_cancel.body["status"], "cancelled");
    assert_eq!(transport.request_count(), 3);

    // Non-production lanes keep member deploy rights: a project member can refresh and cancel
    // their own deployment on a custom environment.
    let custom = create_env(
        &app,
        manager_session.mutation_headers(),
        project,
        json!({
            "name": "Custom staging",
            "slug": "custom-staging",
            "kind": "custom",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake", "fake_outcome": "pending"}
        }),
    )
    .await;
    assert_eq!(custom.status, StatusCode::OK, "{}", custom.text);
    let custom_id = env_id(&custom);
    let custom_triggered = trigger(
        &app,
        member_session.mutation_headers(),
        project,
        &custom_id,
        json!({"source_type": "commit", "commit_sha": MERGE_B}),
    )
    .await;
    assert_eq!(
        custom_triggered.status,
        StatusCode::OK,
        "{}",
        custom_triggered.text
    );
    let custom_deployment = deployment_id(&custom_triggered);
    let member_refresh_custom = refresh(
        &app,
        member_session.mutation_headers(),
        project,
        &custom_id,
        &custom_deployment,
    )
    .await;
    assert_eq!(
        member_refresh_custom.status,
        StatusCode::OK,
        "{}",
        member_refresh_custom.text
    );
    let member_cancel_custom = cancel_deployment(
        &app,
        member_session.mutation_headers(),
        project,
        &custom_id,
        &custom_deployment,
        "Member cancels custom deployment",
    )
    .await;
    assert_eq!(
        member_cancel_custom.status,
        StatusCode::OK,
        "{}",
        member_cancel_custom.text
    );
    assert_eq!(member_cancel_custom.body["status"], "cancelled");
}

#[tokio::test]
async fn generic_webhook_requires_working_status_confirmation_path_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_webhook_confirmation_path").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({"run_id": "run-1"})),
        fixture_response(json!({
            "run_id": "run-1",
            "status": "completed",
            "conclusion": "success",
            "head_sha": MERGE_A,
            "version_tag": "v1",
            "html_url": "https://ci.example.invalid/runs/run-1"
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/webhook-hmac".to_owned(),
        "TEST_WEBHOOK_SECRET".to_owned(),
    )]);
    let webhook = GenericWebhookProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_webhook(webhook),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-webhook-confirm-owner@example.test", "owner").await;
    let project = seed_project(
        pool,
        "ats16-webhook-confirm",
        "AT-S16 Webhook Confirm",
        owner,
    )
    .await;
    let owner_session = login(&app, "ats16-webhook-confirm-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "generic_webhook",
        "secret://atrium/webhook-hmac",
        "https://ci.example.invalid/hooks/deploy",
    )
    .await;

    // Missing status URL has no confirmation path and is rejected before persistence/dispatch.
    let missing_status = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "No confirmation",
            "slug": "no-confirmation",
            "kind": "custom",
            "provider_config": {
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "secret_ref": "secret://atrium/webhook-hmac"
            }
        }),
    )
    .await;
    missing_status.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        missing_status.text.contains("status_url"),
        "{}",
        missing_status.text
    );

    // The status URL must also be explicitly owner-authorized for this project/destination.
    let unbound_status = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Unbound status",
            "slug": "unbound-status",
            "kind": "custom",
            "provider_config": {
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }
        }),
    )
    .await;
    unbound_status.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        unbound_status.text.contains("secret_binding_required"),
        "{}",
        unbound_status.text
    );
    assert_eq!(transport.request_count(), 0);

    seed_secret_binding(
        pool,
        project,
        owner,
        "generic_webhook",
        "secret://atrium/webhook-hmac",
        "https://ci.example.invalid/status/1",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Confirmed webhook",
            "slug": "confirmed-webhook",
            "kind": "custom",
            "provider_config": {
                "provider": "generic_webhook",
                "webhook_url": "https://ci.example.invalid/hooks/deploy",
                "status_url": "https://ci.example.invalid/status/1",
                "secret_ref": "secret://atrium/webhook-hmac"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let environment_id = env_id(&created);
    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v1"}),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    assert_eq!(dispatched.body["status"], "building");
    assert_eq!(transport.request_count(), 1);
    assert!(!dispatched.text.contains("TEST_WEBHOOK_SECRET"));
    let deployment = deployment_id(&dispatched);
    let refreshed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "succeeded");
    assert_eq!(refreshed.body["confirmed_commit_sha"], MERGE_A);
    assert!(!refreshed.text.contains("TEST_WEBHOOK_SECRET"));
    assert_eq!(transport.request_count(), 2);
    let requests = transport.recorded_requests();
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].url, "https://ci.example.invalid/hooks/deploy");
    assert_eq!(requests[1].method, "GET");
    assert_eq!(requests[1].url, "https://ci.example.invalid/status/1");
    assert_eq!(
        current_deployment_pointer(pool, &environment_id).await,
        Some(Uuid::parse_str(&deployment).unwrap())
    );
}

#[tokio::test]
async fn gitea_polling_uses_run_specific_endpoints_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_gitea_run_endpoint").await else {
        return;
    };
    let base_commit = "1".repeat(40);
    let head_commit = "2".repeat(40);
    let composed = "c".repeat(40);
    let tree = "d".repeat(40);
    let artifact = format!("sha256:{}", "e".repeat(64));
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({
            "id": 4242,
            "html_url": "https://gitea.example.invalid/atrium/poll/actions/runs/4242"
        })),
        fixture_response(json!({
            "id": 4242,
            "status": "completed",
            "conclusion": "success",
            "head_sha": MERGE_A,
            "version_tag": "v1",
            "image_tag": "registry.example.invalid/atrium/poll:aaaaaaaaaaaa"
        })),
        fixture_response(json!({"id": 7700})),
        fixture_response(json!({
            "id": 7700,
            "status": "completed",
            "conclusion": "success",
            "composed_commit_sha": composed,
            "tree_sha": tree,
            "artifact_digest": artifact,
            "source_commits": [head_commit],
            "base_commit": base_commit,
            "verified_ancestors": [base_commit, head_commit],
            "tests_passed": true,
            "test_summary": "run endpoint compose tests passed"
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-run-endpoint-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-run-endpoint", "AT-S16 Run Endpoint", owner).await;
    let owner_session = login(&app, "ats16-run-endpoint-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/poll",
    )
    .await;
    let provider_config = json!({
        "provider": "gitea_actions",
        "base_url": "https://gitea.example.invalid",
        "repository": "atrium/poll",
        "workflow": "deploy.yml",
        "image_repository": "registry.example.invalid/atrium/poll",
        "secret_ref": "secret://atrium/gitea-token"
    });
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha poll",
            "slug": "alpha-poll",
            "kind": "custom",
            "provider_config": provider_config
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let environment_id = env_id(&created);
    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({"source_type": "commit", "commit_sha": MERGE_A, "version_tag": "v1"}),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    let deployment = deployment_id(&dispatched);
    let refreshed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "succeeded");
    assert_eq!(refreshed.body["confirmed_commit_sha"], MERGE_A);
    let requests = transport.recorded_requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].url,
        "https://gitea.example.invalid/api/v1/repos/atrium/poll/actions/runs/4242"
    );
    assert!(!requests[1].url.contains("limit="));
    let stored_status_url: String = sqlx::query_scalar(
        "SELECT provider_handle->>'status_url' FROM environment_deployments WHERE id = $1",
    )
    .bind(Uuid::parse_str(&deployment).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        stored_status_url,
        "https://gitea.example.invalid/api/v1/repos/atrium/poll/actions/runs/4242"
    );
    assert!(!stored_status_url.contains("limit="));

    // Candidate composition polling also uses the exact run endpoint over PostgreSQL-backed HTTP.
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta poll",
            "slug": "beta-poll",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": provider_config
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let task = seed_merged_task_with_history(
        pool,
        project,
        "Run endpoint composition task",
        MERGE_B,
        Some(&base_commit),
        Some(&head_commit),
        now(),
    )
    .await;
    let created_candidate = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/environment-candidates"),
        owner_session.mutation_headers(),
        Some(&json!({
            "name": "Run endpoint candidate",
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "client claimed tests",
            "environment_id": beta_id
        })),
    )
    .await;
    assert_eq!(
        created_candidate.status,
        StatusCode::OK,
        "{}",
        created_candidate.text
    );
    assert_eq!(
        created_candidate.body["manifest"]["head_commit"],
        Value::String(composed)
    );
    assert_eq!(
        created_candidate.body["manifest"]["artifact_digest"],
        Value::String(artifact)
    );
    let requests = transport.recorded_requests();
    assert_eq!(requests.len(), 4);
    assert_eq!(
        requests[3].url,
        "https://gitea.example.invalid/api/v1/repos/atrium/poll/actions/runs/7700"
    );
    assert!(!requests[3].url.contains("limit="));
    assert_eq!(transport.request_count(), 4);
}

#[tokio::test]
async fn nested_and_outer_composition_evidence_fails_closed_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_compose_nested_outer").await else {
        return;
    };
    let base_commit = "1".repeat(40);
    let head_commit = "2".repeat(40);
    let composed = "c".repeat(40);
    let tree = "d".repeat(40);
    let artifact = format!("sha256:{}", "e".repeat(64));
    let transport = Arc::new(FixtureTransport::with_responses(vec![]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-nested-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-nested", "AT-S16 Nested Compose", owner).await;
    let owner_session = login(&app, "ats16-nested-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/nested",
    )
    .await;
    let beta = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta nested",
            "slug": "beta-nested",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/nested",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(beta.status, StatusCode::OK, "{}", beta.text);
    let beta_id = env_id(&beta);
    let task = seed_merged_task_with_history(
        pool,
        project,
        "Nested composition task",
        MERGE_A,
        Some(&base_commit),
        Some(&head_commit),
        now(),
    )
    .await;
    let candidates_url = format!("/api/v1/projects/{project}/environment-candidates");
    let inner_success = json!({
        "status": "succeeded",
        "composed_commit_sha": composed,
        "tree_sha": tree,
        "artifact_digest": artifact,
        "source_commits": [head_commit],
        "base_commit": base_commit,
        "verified_ancestors": [base_commit, head_commit],
        "tests_passed": true,
        "test_summary": "nested success fixture"
    });
    let candidate_body = |name: &str| {
        json!({
            "name": name,
            "task_ids": [task.to_string()],
            "tests_passed": true,
            "test_summary": "client claimed tests",
            "environment_id": beta_id
        })
    };
    let assert_no_candidate_or_dispatch = || async {
        let candidate_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM environment_candidates WHERE project_id = $1")
                .bind(project)
                .fetch_one(pool)
                .await
                .unwrap();
        let deployment_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments WHERE project_id = $1",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        let dispatch_events: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployment_events \
             WHERE project_id = $1 AND event_type = 'provider_dispatched'",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(candidate_count, 0);
        assert_eq!(deployment_count, 0);
        assert_eq!(dispatch_events, 0);
    };

    // Outer test failure, conflict and identity mismatches must all fail closed before persistence.
    for (label, outer) in [
        (
            "outer tests false",
            json!({"status": "succeeded", "tests_passed": false, "composition": inner_success}),
        ),
        (
            "outer conflicts",
            json!({"status": "succeeded", "conflicts": ["src/lib.rs"], "composition": inner_success}),
        ),
        (
            "outer error without status",
            json!({"error": "outer compose failed", "composition": inner_success}),
        ),
        (
            "outer artifact digest mismatch",
            json!({
                "status": "succeeded",
                "tests_passed": true,
                "artifact_digest": format!("sha256:{}", "9".repeat(64)),
                "composition": inner_success
            }),
        ),
        (
            "outer head commit mismatch",
            json!({
                "status": "succeeded",
                "tests_passed": true,
                "composed_commit_sha": "9".repeat(40),
                "composition": inner_success
            }),
        ),
        (
            "non-object nested composition",
            json!({"status": "succeeded", "tests_passed": true, "composition": "success"}),
        ),
    ] {
        transport.push_responses(vec![fixture_response(outer)]);
        let failed = send_json(
            &app,
            Method::POST,
            &candidates_url,
            owner_session.mutation_headers(),
            Some(&candidate_body(label)),
        )
        .await;
        failed.assert_error(StatusCode::CONFLICT, "conflict");
        assert!(!failed.text.contains("TEST_GITEA_SECRET_VALUE"));
        assert_no_candidate_or_dispatch().await;
    }
    assert_eq!(transport.request_count(), 6);

    // A valid agreeing nested report persists one candidate; then nested/outer persisted manifest
    // tampering (outer manifest field vs nested verification evidence) fails closed on promotion.
    transport.push_responses(vec![fixture_response(json!({
        "status": "succeeded",
        "tests_passed": true,
        "composition": inner_success
    }))]);
    let created = send_json(
        &app,
        Method::POST,
        &candidates_url,
        owner_session.mutation_headers(),
        Some(&candidate_body("Valid nested candidate")),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let candidate_id = created.body["id"]
        .as_str()
        .expect("candidate id")
        .to_owned();
    let candidate_uuid = Uuid::parse_str(&candidate_id).unwrap();
    assert_eq!(transport.request_count(), 7);

    for (label, sql) in [
        (
            "outer manifest digest tampered",
            "UPDATE environment_candidates SET manifest = jsonb_set(manifest, '{artifact_digest}', to_jsonb($2::text)) WHERE id = $1",
        ),
        (
            "nested verification digest tampered",
            "UPDATE environment_candidates SET manifest = jsonb_set(manifest, '{verification,artifact_digest}', to_jsonb($2::text)) WHERE id = $1",
        ),
    ] {
        sqlx::query(sql)
            .bind(candidate_uuid)
            .bind(format!("sha256:{}", "9".repeat(64)))
            .execute(pool)
            .await
            .unwrap();
        let tampered = promote_beta_candidate(
            &app,
            owner_session.mutation_headers(),
            project,
            &beta_id,
            &candidate_id,
            json!({"version_tag": "beta-nested"}),
        )
        .await;
        tampered.assert_error(StatusCode::CONFLICT, "conflict");
        let deployments: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments WHERE candidate_id = $1",
        )
        .bind(candidate_uuid)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(deployments, 0, "{label}");
        assert_eq!(
            transport.request_count(),
            7,
            "{label} must fail before provider dispatch"
        );
        // Restore the original nested/outer manifest shape before the next tamper case.
        sqlx::query(
            "UPDATE environment_candidates SET manifest = jsonb_set(jsonb_set(manifest, '{artifact_digest}', to_jsonb($2::text)), '{verification,artifact_digest}', to_jsonb($2::text)) WHERE id = $1",
        )
        .bind(candidate_uuid)
        .bind(&artifact)
        .execute(pool)
        .await
        .unwrap();
    }
}

#[allow(clippy::type_complexity)]
#[tokio::test]
async fn two_alpha_auto_envs_isolate_second_idempotency_conflict_and_replay_once() {
    let Some(db) = migrated_test_db_or_skip("at_s16_two_alpha_conflict").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id": 77,
            "html_url": "https://gitea.example.invalid/atrium/orchid/actions/runs/77"
        }),
    )]));
    let resolver = Arc::new(MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]));
    let gitea_http = GiteaActionsProvider::new(Some(transport.clone()), Some(resolver.clone()));
    let gitea_sync = GiteaActionsProvider::new(Some(transport.clone()), Some(resolver));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea_http),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-two-alpha-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-two-alpha", "AT-S16 Two Alpha", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-two-alpha.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-two-alpha-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/orchid",
    )
    .await;
    let provider_config = json!({
        "provider": "gitea_actions",
        "base_url": "https://gitea.example.invalid",
        "repository": "atrium/orchid",
        "workflow": "deploy.yml",
        "image_repository": "registry.example.invalid/atrium/orchid",
        "secret_ref": "secret://atrium/gitea-token"
    });
    let first = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha first",
            "slug": "alpha-first",
            "kind": "alpha",
            "order": 10,
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": provider_config.clone()
        }),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let first_id = env_id(&first);
    let first_uuid = Uuid::parse_str(&first_id).unwrap();
    let second = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha second",
            "slug": "alpha-second",
            "kind": "alpha",
            "order": 20,
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": provider_config
        }),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    let second_id = env_id(&second);
    let second_uuid = Uuid::parse_str(&second_id).unwrap();
    let first_key = deployment_idempotency_key(
        &first_uuid.to_string(),
        CoreDeploymentSourceType::Commit,
        MERGE_A,
        None,
    );
    let second_key = deployment_idempotency_key(
        &second_uuid.to_string(),
        CoreDeploymentSourceType::Commit,
        MERGE_A,
        None,
    );

    // Seed a durable conflicting dispatch claim for the second environment at the exact
    // deterministic idempotency key auto-deploy will use, bound to another commit. The first
    // environment dispatches, then the second environment hits an idempotency conflict when it
    // tries to claim its provider dispatch.
    let conflicting_claim_deployment = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO environment_dispatch_claims \
            (environment_id, idempotency_key, deployment_id, source_type, commit_sha, version_tag, \
             provider, created_at) \
         VALUES ($1, $2, $3, 'commit', $4, NULL, 'gitea_actions', $5)",
    )
    .bind(second_uuid)
    .bind(&second_key)
    .bind(conflicting_claim_deployment)
    .bind(MERGE_B)
    .bind(now())
    .execute(pool)
    .await
    .unwrap();

    let task =
        seed_done_task_with_merge(pool, project, "Merged alpha change", "done", Some(MERGE_A))
            .await;
    let run_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM runs WHERE task_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    let worker = seed_worker(pool, "ats16-two-alpha-worker").await;
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea_sync),
    );
    let job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task),
            run_id,
            merge_commit: MERGE_A.to_owned(),
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue")
        .job;
    let job_id = Uuid::parse_str(&job.job_id).unwrap();
    let claimed = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: now(),
        })
        .await
        .expect("claim")
        .expect("job");
    let complete_input = CompleteCheckoutSyncInput {
        job_id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        status: CheckoutSyncResultStatus::Succeeded,
        remote_ref: Some("refs/heads/dev".to_owned()),
        remote_head: Some(MERGE_A.to_owned()),
        error_code: None,
        error_message: None,
        classification: None,
        retryable: false,
        now: now(),
    };
    let completed = service.complete(&complete_input).await.expect("complete");
    assert_eq!(completed.job.status, CheckoutSyncStatus::Succeeded);
    assert!(!completed.replayed);

    // The first environment's deployment, provider handle and audit history remain persisted even
    // though the second environment failed with an idempotency conflict after the first dispatched.
    assert_eq!(transport.request_count(), 1);
    let requests = transport.recorded_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert!(
        requests[0]
            .url
            .ends_with("/actions/workflows/deploy.yml/dispatches")
    );
    assert!(
        requests[0]
            .url
            .starts_with("https://gitea.example.invalid/api/v1/repos/atrium/orchid/")
    );
    let first_rows: Vec<(Uuid, String, String, Value, Option<String>, String)> = sqlx::query_as(
        "SELECT id, status::text, commit_sha, provider_handle, error, idempotency_key \
         FROM environment_deployments WHERE environment_id = $1 ORDER BY created_at, id",
    )
    .bind(first_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(first_rows.len(), 1, "{first_rows:?}");
    let (first_deployment_id, first_status, first_commit, first_handle, first_error, first_row_key) =
        &first_rows[0];
    assert_eq!(first_status, "building");
    assert_eq!(first_commit, MERGE_A);
    assert_eq!(first_row_key, &first_key);
    assert!(first_error.is_none());
    assert_eq!(first_handle["provider"], "gitea_actions");
    assert_eq!(first_handle["dispatched"], true);
    assert_eq!(
        first_handle["deployment_id"],
        first_deployment_id.to_string()
    );
    assert_eq!(first_handle["environment_id"], first_id);
    assert_eq!(first_handle["commit_sha"], MERGE_A);
    assert_eq!(first_handle["run_id"], "77");
    assert_eq!(
        first_handle["image_tag"],
        "registry.example.invalid/atrium/orchid:aaaaaaaaaaaa"
    );
    assert_eq!(
        first_handle["status_url"],
        "https://gitea.example.invalid/api/v1/repos/atrium/orchid/actions/runs/77"
    );
    let first_dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_dispatch_events, 1);
    let first_trigger_audit: Option<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered' \
           AND target_id = $2 LIMIT 1",
    )
    .bind(project)
    .bind(first_deployment_id)
    .fetch_optional(pool)
    .await
    .unwrap();
    let first_trigger_audit = first_trigger_audit.expect("first alpha trigger audit");
    assert_eq!(first_trigger_audit["environment_id"], first_id);
    assert_eq!(first_trigger_audit["commit_sha"], MERGE_A);
    assert_eq!(first_trigger_audit["checkout_sync_confirmed"], true);
    let sync_completed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 \
         AND type = 'checkout.sync_completed' AND task_id = $2",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(sync_completed_events, 1);

    // The second environment's failure is visible as a durable failed deployment, timeline event,
    // environment API view and failure audit without any provider dispatch.
    let second_rows: Vec<(Uuid, String, String, Option<String>, Option<String>, String)> =
        sqlx::query_as(
            "SELECT id, status::text, commit_sha, error, provider_status, idempotency_key \
             FROM environment_deployments WHERE environment_id = $1 ORDER BY created_at, id",
        )
        .bind(second_uuid)
        .fetch_all(pool)
        .await
        .unwrap();
    assert_eq!(second_rows.len(), 1, "{second_rows:?}");
    let (
        second_deployment_id,
        second_status,
        second_commit,
        second_error,
        second_provider,
        second_row_key,
    ) = &second_rows[0];
    assert_eq!(second_status, "failed");
    assert_eq!(second_commit, MERGE_A);
    assert_eq!(second_row_key, &second_key);
    assert_eq!(
        second_error.as_deref(),
        Some("provider_dispatch_idempotency_conflict")
    );
    assert_eq!(second_provider.as_deref(), Some("idempotency_conflict"));
    let second_dispatch_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE project_id = $1 AND event_type = 'provider_dispatched' \
           AND environment_id = $2",
    )
    .bind(project)
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_dispatch_events, 0);
    let second_failed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND deployment_id = $2 AND event_type = 'status_changed' \
           AND to_status = 'failed' \
           AND payload->>'error_code' = 'provider_dispatch_idempotency_conflict'",
    )
    .bind(second_uuid)
    .bind(second_deployment_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_failed_events, 1);
    let second_failed_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_failed' \
           AND (metadata->>'environment_id')::uuid = $2 \
           AND metadata->>'error_code' = 'provider_dispatch_idempotency_conflict'",
    )
    .bind(project)
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_failed_audits, 1);
    let second_view = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{second_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(second_view.status, StatusCode::OK, "{}", second_view.text);
    assert_eq!(second_view.body["last_deployment"]["status"], "failed");
    assert_eq!(
        second_view.body["last_deployment"]["error"],
        "provider_dispatch_idempotency_conflict"
    );
    assert!(second_view.body["current_deployment"].is_null());
    let second_timeline = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{second_id}/events"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        second_timeline.status,
        StatusCode::OK,
        "{}",
        second_timeline.text
    );
    assert!(second_timeline.text.contains("status_changed"));
    assert!(
        second_timeline
            .text
            .contains("provider_dispatch_idempotency_conflict")
    );
    let persisted_secret_leak: bool = sqlx::query_scalar(
        "SELECT EXISTS( \
            SELECT 1 FROM environment_deployments d \
            WHERE d.project_id = $1 \
              AND (COALESCE(d.error, '') || d.provider_handle::text || d.snapshot::text) \
                  LIKE '%TEST_GITEA_SECRET_VALUE%')",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!persisted_secret_leak);

    // Replaying the identical checkout-sync completion is idempotent and never re-triggers the
    // provider. A second confirmed sync for the same reviewed merge commit (a new run for the same
    // task) re-enters automatic alpha deployment and must replay both stored deployments without a
    // duplicate provider dispatch, duplicate pending row or extra failure/audit entries.
    let replayed = service
        .complete(&complete_input)
        .await
        .expect("replay completion");
    assert!(replayed.replayed);
    assert_eq!(replayed.job.status, CheckoutSyncStatus::Succeeded);
    assert_eq!(transport.request_count(), 1);

    let replay_run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, merge_commit, base_commit, \
         head_commit, verify_command, verify_exit_code) \
         VALUES ($1, $2, 2, 'succeeded', $3, $4, $3, 'cargo test', 0)",
    )
    .bind(replay_run)
    .bind(task)
    .bind(MERGE_A)
    .bind("0".repeat(40))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO review_decisions \
            (id, run_id, task_id, source, verdict, feedback, findings, policy_snapshot) \
         VALUES ($1, $2, $3, 'reviewer_agent', 'approve', 'verified', '[]'::jsonb, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(replay_run)
    .bind(task)
    .execute(pool)
    .await
    .unwrap();
    let replay_job = service
        .enqueue(&EnqueueCheckoutSyncRequest {
            project_id: project,
            task_id: Some(task),
            run_id: replay_run,
            merge_commit: MERGE_A.to_owned(),
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("enqueue replay sync")
        .job;
    let replay_job_id = Uuid::parse_str(&replay_job.job_id).unwrap();
    let replay_claimed = service
        .claim_next(&ClaimCheckoutSyncRequest {
            worker_id: worker,
            allowed_project_ids: vec![project],
            now: now(),
        })
        .await
        .expect("claim replay")
        .expect("replay job");
    let replay_sync = service
        .complete(&CompleteCheckoutSyncInput {
            job_id: replay_job_id,
            worker_id: worker,
            lease_id: replay_claimed.lease_id,
            lease_token: replay_claimed.lease_token.clone(),
            status: CheckoutSyncResultStatus::Succeeded,
            remote_ref: Some("refs/heads/dev".to_owned()),
            remote_head: Some(MERGE_A.to_owned()),
            error_code: None,
            error_message: None,
            classification: None,
            retryable: false,
            now: now(),
        })
        .await
        .expect("complete replay sync");
    assert_eq!(replay_sync.job.status, CheckoutSyncStatus::Succeeded);
    assert_eq!(transport.request_count(), 1);
    let first_deployment_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_deployment_count, 1);
    let first_dispatch_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_dispatch_after_replay, 1);
    let first_audits_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered' \
           AND target_id = $2",
    )
    .bind(project)
    .bind(first_deployment_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_audits_after_replay, 1);
    let second_rows_after_replay: Vec<(Uuid, String, String, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT id, status::text, commit_sha, error, provider_status \
             FROM environment_deployments WHERE environment_id = $1 ORDER BY created_at, id",
        )
        .bind(second_uuid)
        .fetch_all(pool)
        .await
        .unwrap();
    assert_eq!(second_rows_after_replay.len(), 1);
    assert_eq!(second_rows_after_replay[0].0, *second_deployment_id);
    assert_eq!(second_rows_after_replay[0].1, "failed");
    assert_eq!(
        second_rows_after_replay[0].3.as_deref(),
        Some("provider_dispatch_idempotency_conflict")
    );
    assert_eq!(
        second_rows_after_replay[0].4.as_deref(),
        Some("idempotency_conflict")
    );
    let second_failed_audits_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_failed' \
           AND (metadata->>'environment_id')::uuid = $2",
    )
    .bind(project)
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_failed_audits_after_replay, 1);
    let pending_alpha_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_alpha_count, 0);
    let second_claims: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id = $1",
    )
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_claims, 1);
    let first_claims: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id = $1",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_claims, 1);
}

#[tokio::test]
async fn deferred_alpha_conflicting_claim_during_terminal_refresh_is_isolated_and_progresses_over_http()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_deferred_alpha_conflict_refresh").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-deferred-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-deferred", "AT-S16 Deferred", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-deferred.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-deferred-owner@example.test").await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();
    let task_a =
        seed_done_task_with_merge(pool, project, "Deferred A", "done", Some(MERGE_A)).await;
    let task_b =
        seed_done_task_with_merge(pool, project, "Deferred B", "done", Some(MERGE_B)).await;
    let task_c =
        seed_done_task_with_merge(pool, project, "Deferred C", "done", Some(MERGE_C)).await;
    let worker = seed_worker(pool, "ats16-deferred-worker").await;
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );

    let sync_a = complete_checkout_sync_for_merge_input(
        pool, &service, worker, owner, project, task_a, MERGE_A,
    )
    .await;
    let dep_a: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_A)
    .fetch_one(pool)
    .await
    .unwrap();
    let handle_before: Value =
        sqlx::query_scalar("SELECT provider_handle FROM environment_deployments WHERE id = $1")
            .bind(dep_a)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(handle_before["provider"], "fake");
    assert_eq!(handle_before["dispatched"], true);
    assert_eq!(handle_before["commit_sha"], MERGE_A);
    assert_eq!(handle_before["run_id"], format!("fake-{dep_a}"));

    // Two distinct commits arrive while A is active and are retained as FIFO pending rows.
    let sync_b = complete_checkout_sync_for_merge_input(
        pool, &service, worker, owner, project, task_b, MERGE_B,
    )
    .await;
    let sync_c = complete_checkout_sync_for_merge_input(
        pool, &service, worker, owner, project, task_c, MERGE_C,
    )
    .await;
    let pending_before: Vec<String> = sqlx::query_scalar(
        "SELECT commit_sha FROM environment_pending_alpha_deployments \
         WHERE environment_id = $1 ORDER BY queue_seq ASC",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(pending_before, vec![MERGE_B.to_owned(), MERGE_C.to_owned()]);

    // Seed a conflicting durable dispatch claim at B's exact deterministic idempotency key,
    // bound to another commit. When terminal refresh of A drains B, the claim conflicts.
    let key_b = deployment_idempotency_key(
        &alpha_uuid.to_string(),
        CoreDeploymentSourceType::Commit,
        MERGE_B,
        None,
    );
    sqlx::query(
        "INSERT INTO environment_dispatch_claims \
            (environment_id, idempotency_key, deployment_id, source_type, commit_sha, version_tag, \
             provider, created_at) \
         VALUES ($1, $2, $3, 'commit', $4, NULL, 'fake', $5)",
    )
    .bind(alpha_uuid)
    .bind(&key_b)
    .bind(Uuid::now_v7())
    .bind(MERGE_D)
    .bind(now())
    .execute(pool)
    .await
    .unwrap();

    // Terminal refresh confirms A succeeded; draining B must not roll back that confirmed state,
    // must persist B's failure, and must allow older pending C to dispatch.
    let confirmed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &dep_a.to_string(),
    )
    .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["status"], "succeeded");

    let confirmed_row: (String, Value, Option<String>) = sqlx::query_as(
        "SELECT status::text, provider_handle, error \
         FROM environment_deployments WHERE id = $1",
    )
    .bind(dep_a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(confirmed_row.0, "succeeded");
    assert_eq!(confirmed_row.1, handle_before);
    assert!(confirmed_row.2.is_none());
    let current_pointer = current_deployment_pointer(pool, &alpha_id).await;
    assert_eq!(current_pointer, Some(dep_a));
    let dep_a_dispatches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(dep_a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dep_a_dispatches, 1);
    let dep_a_succeeded_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'status_changed' AND to_status = 'succeeded'",
    )
    .bind(dep_a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dep_a_succeeded_events, 1);
    let dep_a_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered' \
           AND target_id = $2",
    )
    .bind(project)
    .bind(dep_a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dep_a_audits, 1);

    let failed_b: (String, String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT status::text, commit_sha, error, provider_status \
         FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_b.0, "failed");
    assert_eq!(failed_b.1, MERGE_B);
    assert_eq!(
        failed_b.2.as_deref(),
        Some("provider_dispatch_idempotency_conflict")
    );
    assert_eq!(failed_b.3.as_deref(), Some("idempotency_conflict"));
    let failed_b_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    let failed_b_dispatches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(failed_b_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_b_dispatches, 0);
    let failed_b_failed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'status_changed' AND to_status = 'failed' \
           AND payload->>'error_code' = 'provider_dispatch_idempotency_conflict'",
    )
    .bind(failed_b_id)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_b_failed_events, 1);
    let failed_b_audit: Option<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_failed' \
           AND metadata->>'commit_sha' = $2 LIMIT 1",
    )
    .bind(project)
    .bind(MERGE_B)
    .fetch_optional(pool)
    .await
    .unwrap();
    let failed_b_audit = failed_b_audit.expect("failed B audit");
    assert_eq!(failed_b_audit["commit_sha"], MERGE_B);
    assert_eq!(failed_b_audit["deferred"], true);
    assert_eq!(
        failed_b_audit["error_code"],
        "provider_dispatch_idempotency_conflict"
    );
    assert_eq!(failed_b_audit["deployment_id"], failed_b_id.to_string());

    // Subsequent pending commit C progresses after B's isolated failure.
    let progressed_c: (String, String, Value) = sqlx::query_as(
        "SELECT status::text, commit_sha, provider_handle \
         FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(progressed_c.0, "building");
    assert_eq!(progressed_c.1, MERGE_C);
    let dep_c: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_C)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(progressed_c.2["provider"], "fake");
    assert_eq!(progressed_c.2["dispatched"], true);
    assert_eq!(progressed_c.2["run_id"], format!("fake-{dep_c}"));
    let dep_c_dispatches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(dep_c)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(dep_c_dispatches, 1);
    let dep_c_audit: Option<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered' \
           AND target_id = $2 LIMIT 1",
    )
    .bind(project)
    .bind(dep_c)
    .fetch_optional(pool)
    .await
    .unwrap();
    let dep_c_audit = dep_c_audit.expect("deferred C trigger audit");
    assert_eq!(dep_c_audit["commit_sha"], MERGE_C);
    assert_eq!(dep_c_audit["deferred"], true);
    let pending_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_after, 0);

    // Replaying the terminal refresh and the original sync completions never duplicates dispatch.
    let confirmed_replay = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &dep_a.to_string(),
    )
    .await;
    assert_eq!(
        confirmed_replay.status,
        StatusCode::OK,
        "{}",
        confirmed_replay.text
    );
    assert_eq!(confirmed_replay.body["status"], "succeeded");
    for sync in [&sync_a, &sync_b, &sync_c] {
        let replayed = service.complete(sync).await.expect("replay complete");
        assert!(replayed.replayed);
        assert_eq!(replayed.job.status, CheckoutSyncStatus::Succeeded);
    }
    let dispatch_events_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        dispatch_events_after_replay, 2,
        "only A and C may ever be dispatched; B conflicted and replays must not dispatch"
    );
    let claims_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        claims_after_replay, 3,
        "the seeded conflicting claim plus A and C claims only"
    );
    let seeded_claim_commit: String = sqlx::query_scalar(
        "SELECT commit_sha FROM environment_dispatch_claims \
         WHERE environment_id = $1 AND idempotency_key = $2",
    )
    .bind(alpha_uuid)
    .bind(&key_b)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(seeded_claim_commit, MERGE_D);
    let deployments_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deployments_after_replay, 3);
    let failed_audits_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_failed' \
           AND metadata->>'commit_sha' = $2",
    )
    .bind(project)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_audits_after_replay, 1);
}

#[tokio::test]
async fn recoverable_sql_failure_on_second_alpha_env_preserves_first_and_reports_failed_commit_over_http()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_second_alpha_sql_failure").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-sqlfail-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-sqlfail", "AT-S16 SQL Fail", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@git.example.org:2222/atrium/ats16-sqlfail.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-sqlfail-owner@example.test").await;
    let provider_config = json!({
        "provider": "fake",
        "fake_outcome": "fail"
    });
    let first = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha first",
            "slug": "alpha-first",
            "kind": "alpha",
            "order": 10,
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {
                "provider": "fake",
                "fake_outcome": "succeed"
            }
        }),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let first_id = env_id(&first);
    let first_uuid = Uuid::parse_str(&first_id).unwrap();
    let second = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha second",
            "slug": "alpha-second",
            "kind": "alpha",
            "order": 20,
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": provider_config
        }),
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    let second_uuid = Uuid::parse_str(&env_id(&second)).unwrap();

    // A one-shot SQL failure (non-transactional sequence makes it fire once only) on deployment
    // inserts for the second environment. The first insert fails inside the per-environment
    // savepoint; the failure persistence insert then succeeds.
    sqlx::query("CREATE SEQUENCE ats16_fail_second_alpha_seq START 1")
        .execute(pool)
        .await
        .unwrap();
    let trigger_fn = format!(
        "CREATE OR REPLACE FUNCTION ats16_fail_second_alpha_env() RETURNS trigger \
         LANGUAGE plpgsql AS $$ \
         BEGIN \
             IF NEW.environment_id = '{second_uuid}'::uuid \
                AND nextval('ats16_fail_second_alpha_seq') = 1 THEN \
                 RAISE EXCEPTION 'simulated recoverable sql failure' USING ERRCODE = 'P0001'; \
             END IF; \
             RETURN NEW; \
         END; \
         $$"
    );
    sqlx::query(sqlx::AssertSqlSafe(trigger_fn))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "CREATE TRIGGER ats16_fail_second_alpha_env_tg \
         BEFORE INSERT ON environment_deployments \
         FOR EACH ROW EXECUTE FUNCTION ats16_fail_second_alpha_env()",
    )
    .execute(pool)
    .await
    .unwrap();

    let task =
        seed_done_task_with_merge(pool, project, "SQL failure alpha", "done", Some(MERGE_A)).await;
    let worker = seed_worker(pool, "ats16-sqlfail-worker").await;
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );
    let sync = complete_checkout_sync_for_merge_input(
        pool, &service, worker, owner, project, task, MERGE_A,
    )
    .await;

    // First environment's deployment, provider handle, timeline and audit survive the second
    // environment's recoverable SQL failure.
    let first_row: (String, String, Value, Option<String>, String) = sqlx::query_as(
        "SELECT status::text, commit_sha, provider_handle, error, idempotency_key \
         FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_row.0, "building");
    assert_eq!(first_row.1, MERGE_A);
    assert_eq!(first_row.2["provider"], "fake");
    assert_eq!(first_row.2["dispatched"], true);
    assert_eq!(first_row.2["commit_sha"], MERGE_A);
    assert!(first_row.3.is_none());
    let first_dep: Uuid =
        sqlx::query_scalar("SELECT id FROM environment_deployments WHERE environment_id = $1")
            .bind(first_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(first_row.2["run_id"], format!("fake-{first_dep}"));
    let first_dispatches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_dispatches, 1);
    let first_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered' \
           AND target_id = $2",
    )
    .bind(project)
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_audits, 1);
    let sync_completed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 \
         AND type = 'checkout.sync_completed' AND task_id = $2",
    )
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(sync_completed_events, 1);

    // Second environment's failed commit is visible, failed closed, without a provider dispatch.
    let second_row: (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT status::text, commit_sha, error, provider_status, provider_handle->>'dispatched' \
             FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_row.0, "failed");
    assert_eq!(second_row.1, MERGE_A);
    assert_eq!(second_row.2.as_deref(), Some("alpha_auto_deploy_failed"));
    assert_eq!(second_row.3.as_deref(), Some("failed"));
    assert_eq!(second_row.4, None);
    let second_dep: Uuid =
        sqlx::query_scalar("SELECT id FROM environment_deployments WHERE environment_id = $1")
            .bind(second_uuid)
            .fetch_one(pool)
            .await
            .unwrap();
    let second_dispatches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_dispatches, 0);
    let second_failed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND deployment_id = $2 AND event_type = 'status_changed' \
           AND to_status = 'failed' AND payload->>'error_code' = 'database_error'",
    )
    .bind(second_uuid)
    .bind(second_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_failed_events, 1);
    let second_audit: Option<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_failed' \
           AND (metadata->>'environment_id')::uuid = $2 LIMIT 1",
    )
    .bind(project)
    .bind(second_uuid)
    .fetch_optional(pool)
    .await
    .unwrap();
    let second_audit = second_audit.expect("second environment failure audit");
    assert_eq!(second_audit["commit_sha"], MERGE_A);
    assert_eq!(second_audit["error_code"], "database_error");
    assert_eq!(second_audit["deployment_id"], second_dep.to_string());
    assert_eq!(second_audit["deferred"], false);

    // Replaying the same confirmed sync never duplicates dispatch, claims, deployments or audits.
    let replayed = service.complete(&sync).await.expect("replay complete");
    assert!(replayed.replayed);
    assert_eq!(replayed.job.status, CheckoutSyncStatus::Succeeded);
    let first_dispatches_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND event_type = 'provider_dispatched'",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_dispatches_after, 1);
    let first_claims: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id = $1",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_claims, 1);
    let second_claims: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_dispatch_claims WHERE environment_id = $1",
    )
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_claims, 0);
    let first_deployment_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(first_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_deployment_count, 1);
    let second_deployment_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments WHERE environment_id = $1",
    )
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_deployment_count, 1);
    let second_failed_audits_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_failed' \
           AND (metadata->>'environment_id')::uuid = $2",
    )
    .bind(project)
    .bind(second_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(second_failed_audits_after, 1);
    let first_audits_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.alpha_auto_deploy_triggered' \
           AND target_id = $2",
    )
    .bind(project)
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(first_audits_after, 1);
}

#[tokio::test]
async fn automatic_alpha_reconciliation_progresses_deferred_queue_unattended_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_reconcile_unattended").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-reconcile-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-reconcile", "AT-S16 Reconcile", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@gitea.example.invalid:2222/atrium/ats16-reconcile.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-reconcile-owner@example.test").await;
    let alpha = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {"provider": "fake", "fake_outcome": "succeed"}
        }),
    )
    .await;
    assert_eq!(alpha.status, StatusCode::OK, "{}", alpha.text);
    let alpha_id = env_id(&alpha);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();

    let task_a =
        seed_done_task_with_merge(pool, project, "Reconcile A", "done", Some(MERGE_A)).await;
    let task_b =
        seed_done_task_with_merge(pool, project, "Reconcile B", "done", Some(MERGE_B)).await;
    let worker = seed_worker(pool, "ats16-reconcile-worker").await;
    let service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake(),
    );
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_a, MERGE_A).await;
    complete_checkout_sync_for_merge(pool, &service, worker, owner, project, task_b, MERGE_B).await;
    let pending_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_before, 1, "B must be deferred while A is building");

    // Spawn the same background loop the server runs in main; no manual refresh endpoint is called.
    let reconcile_task = atrium_server::environments::spawn_reconciliation_loop_with_interval(
        app.state.clone(),
        std::time::Duration::from_millis(10),
    );
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let deployments: Vec<(String, String)> = sqlx::query_as(
            "SELECT status, commit_sha FROM environment_deployments \
             WHERE environment_id = $1 ORDER BY commit_sha",
        )
        .bind(alpha_uuid)
        .fetch_all(pool)
        .await
        .unwrap();
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
        )
        .bind(alpha_uuid)
        .fetch_one(pool)
        .await
        .unwrap();
        let active: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployments \
             WHERE environment_id = $1 AND status IN ('queued','building','deploying')",
        )
        .bind(alpha_uuid)
        .fetch_one(pool)
        .await
        .unwrap();
        if deployments.len() == 2
            && deployments.iter().all(|(status, _)| status == "succeeded")
            && pending == 0
            && active == 0
        {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            reconcile_task.abort();
            panic!(
                "automatic reconciliation did not progress both alpha deployments: \
                 deployments={deployments:?} pending={pending} active={active}"
            );
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // Let a few more reconciliation ticks pass to assert idempotence (no duplicate dispatch).
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    reconcile_task.abort();

    let rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT status, commit_sha, confirmed_commit_sha, error FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY commit_sha",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].0, "succeeded");
    assert_eq!(rows[0].1, MERGE_A);
    assert_eq!(rows[0].2.as_deref(), Some(MERGE_A));
    assert_eq!(rows[0].3, None);
    assert_eq!(rows[1].0, "succeeded");
    assert_eq!(rows[1].1, MERGE_B);
    assert_eq!(rows[1].2.as_deref(), Some(MERGE_B));
    assert_eq!(rows[1].3, None);
    let second_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        current_deployment_pointer(pool, &alpha_id).await,
        Some(second_dep),
        "current pointer must be the second (FIFO) deployment (MERGE_B)"
    );
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 2);
    assert_eq!(deployment_count(pool, &alpha_id).await, 2);
    let pending_left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_left, 0);

    // Task summary reflects the current confirmed snapshot: B is current and A is its verified
    // persisted merge-history ancestor, so both tasks are honestly reported as deployed.
    let summary_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_b}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_b.status, StatusCode::OK, "{}", summary_b.text);
    assert_eq!(summary_b.body["deployed"], true);
    let summary_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{task_a}/deployments"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(summary_a.status, StatusCode::OK, "{}", summary_a.text);
    assert_eq!(summary_a.body["deployed"], true);
}

#[tokio::test]
async fn transient_polling_outages_keep_alpha_active_and_retry_until_confirmed_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_reconcile_transient").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id": 501,
            "html_url": "https://gitea.example.invalid/atrium/reconcile/actions/runs/501"
        }),
    )]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-outage-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-outage", "AT-S16 Polling Outage", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@gitea.example.invalid:2222/atrium/ats16-outage.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-outage-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/reconcile",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/reconcile",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let alpha_id = env_id(&created);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();

    let task_a = seed_done_task_with_merge(pool, project, "Outage A", "done", Some(MERGE_A)).await;
    let task_b = seed_done_task_with_merge(pool, project, "Outage B", "done", Some(MERGE_B)).await;
    let worker = seed_worker(pool, "ats16-outage-worker").await;
    // The checkout-sync dispatch uses the same isolated fixture transport registry as reconcile.
    let sync_resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let sync_service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake_and_gitea(GiteaActionsProvider::new(
            Some(transport.clone()),
            Some(Arc::new(sync_resolver)),
        )),
    );
    complete_checkout_sync_for_merge(pool, &sync_service, worker, owner, project, task_a, MERGE_A)
        .await;
    complete_checkout_sync_for_merge(pool, &sync_service, worker, owner, project, task_b, MERGE_B)
        .await;
    let first_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_A)
    .fetch_one(pool)
    .await
    .unwrap();
    let initial_state: (String, Option<String>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, error, finished_at FROM environment_deployments WHERE id = $1",
    )
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(initial_state.0, "building");
    assert_eq!(initial_state.1, None);
    assert_eq!(initial_state.2, None);
    assert_eq!(current_deployment_pointer(pool, &alpha_id).await, None);
    let pending_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_before, 1);
    let requests_before_outage = transport.request_count();

    // Transient outage 1: transport unavailable (network/timeout).
    transport.push_error(ProviderError::Unavailable);
    let first_sweep = atrium_server::environments::reconcile_once(&app.state)
        .await
        .expect("reconcile");
    assert_eq!(first_sweep.polled_deployments, 1);
    assert_eq!(first_sweep.transient_failures, 1);
    assert_eq!(first_sweep.updated_deployments, 0);
    assert_eq!(first_sweep.confirmed_deployments, 0);
    assert_eq!(first_sweep.terminal_deployments, 0);
    assert_eq!(first_sweep.failed_environments, 0);
    assert_eq!(transport.request_count(), requests_before_outage + 1);

    // Transient outage 2: provider status endpoint returns 5xx.
    transport.push_error(ProviderError::Rejected("http_status_503".to_owned()));
    let second_sweep = atrium_server::environments::reconcile_once(&app.state)
        .await
        .expect("reconcile");
    assert_eq!(second_sweep.transient_failures, 1);
    assert_eq!(second_sweep.updated_deployments, 0);
    assert_eq!(second_sweep.failed_environments, 0);

    // Consecutive identical outage is deduplicated in timeline/audit.
    transport.push_error(ProviderError::Rejected("http_status_503".to_owned()));
    let dedupe_sweep = atrium_server::environments::reconcile_once(&app.state)
        .await
        .expect("reconcile");
    assert_eq!(dedupe_sweep.transient_failures, 1);

    // A non-2xx status endpoint response object (as returned by injected fixtures/transports that
    // surface HTTP status instead of a transport error) is still a transient observation and is
    // classified/deduplicated as `http_status_503` rather than parsed as a pending/failed body.
    transport.push_responses(vec![ProviderHttpResponse {
        status: 503,
        body: json!({"message": "temporarily unavailable"}),
        location: None,
    }]);
    let status_outage_sweep = atrium_server::environments::reconcile_once(&app.state)
        .await
        .expect("reconcile status outage");
    assert_eq!(status_outage_sweep.transient_failures, 1);
    assert_eq!(status_outage_sweep.updated_deployments, 0);
    assert_eq!(status_outage_sweep.failed_environments, 0);

    // Manual refresh during an outage also keeps the deployment active rather than marking failed.
    transport.push_error(ProviderError::Rejected("http_status_503".to_owned()));
    let refreshed_during_outage = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        &first_dep.to_string(),
    )
    .await;
    assert_eq!(
        refreshed_during_outage.status,
        StatusCode::OK,
        "{}",
        refreshed_during_outage.text
    );
    assert_eq!(refreshed_during_outage.body["status"], "building");
    assert_eq!(refreshed_during_outage.body["error"], Value::Null);
    assert_eq!(
        refreshed_during_outage.body["confirmed_commit_sha"],
        Value::Null
    );

    let after_outages: (String, Option<String>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, error, finished_at FROM environment_deployments WHERE id = $1",
    )
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        after_outages.0, "building",
        "outage must not fail deployment"
    );
    assert_eq!(after_outages.1, None);
    assert_eq!(after_outages.2, None);
    assert_eq!(current_deployment_pointer(pool, &alpha_id).await, None);
    let pending_after_outages: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_after_outages, 1);
    let observation_events: Vec<(String, Value)> = sqlx::query_as(
        "SELECT event_type, payload FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'status_observation_failed' \
         ORDER BY id",
    )
    .bind(first_dep)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        observation_events.len(),
        2,
        "distinct transient outages recorded, consecutive duplicate deduped: {observation_events:?}"
    );
    assert_eq!(
        observation_events[0].1["error_code"],
        "provider_unavailable"
    );
    assert_eq!(observation_events[0].1["transient"], true);
    assert_eq!(observation_events[1].1["error_code"], "http_status_503");
    assert_eq!(observation_events[1].1["transient"], true);
    let observation_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE project_id = $1 AND action = 'environment.deployment_status_observation_failed' \
           AND target_id = $2 AND metadata->>'transient' = 'true'",
    )
    .bind(project)
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(observation_audits, 2);
    let failed_status_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND to_status = 'failed'",
    )
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_status_events, 0);
    assert_eq!(
        deployment_count(pool, &alpha_id).await,
        1,
        "outages must not spawn extra deployments"
    );

    // Provider recovers: status poll confirms A then drains deferred B in the same sweep.
    let requests_before_recovery = transport.request_count();
    transport.push_responses(vec![
        fixture_response(json!({
            "id": 501,
            "status": "completed",
            "conclusion": "success",
            "head_sha": MERGE_A
        })),
        fixture_response(json!({
            "id": 502,
            "html_url": "https://gitea.example.invalid/atrium/reconcile/actions/runs/502"
        })),
    ]);
    let recovery_sweep = atrium_server::environments::reconcile_once(&app.state)
        .await
        .expect("reconcile recovery");
    assert_eq!(recovery_sweep.polled_deployments, 1);
    assert_eq!(recovery_sweep.confirmed_deployments, 1);
    assert_eq!(recovery_sweep.terminal_deployments, 1);
    assert_eq!(recovery_sweep.transient_failures, 0);
    assert_eq!(recovery_sweep.alpha_deployments_dispatched, 1);
    assert_eq!(transport.request_count(), requests_before_recovery + 2);

    let a_state: (String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT status, confirmed_commit_sha, error FROM environment_deployments WHERE id = $1",
    )
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(a_state.0, "succeeded");
    assert_eq!(a_state.1.as_deref(), Some(MERGE_A));
    assert_eq!(a_state.2, None);
    let second_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    let b_building: String =
        sqlx::query_scalar("SELECT status FROM environment_deployments WHERE id = $1")
            .bind(second_dep)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(b_building, "building");
    assert_eq!(
        current_deployment_pointer(pool, &alpha_id).await,
        Some(first_dep)
    );

    // Next recovery tick confirms B unattended.
    transport.push_responses(vec![fixture_response(json!({
        "id": 502,
        "status": "completed",
        "conclusion": "success",
        "head_sha": MERGE_B
    }))]);
    let final_sweep = atrium_server::environments::reconcile_once(&app.state)
        .await
        .expect("reconcile final");
    assert_eq!(final_sweep.polled_deployments, 1);
    assert_eq!(final_sweep.confirmed_deployments, 1);
    assert_eq!(
        current_deployment_pointer(pool, &alpha_id).await,
        Some(second_dep)
    );
    let final_rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT status, commit_sha, confirmed_commit_sha, error FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY commit_sha",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(final_rows.len(), 2, "{final_rows:?}");
    assert_eq!(final_rows[0].0, "succeeded");
    assert_eq!(final_rows[0].2.as_deref(), Some(MERGE_A));
    assert_eq!(final_rows[0].3, None);
    assert_eq!(final_rows[1].0, "succeeded");
    assert_eq!(final_rows[1].2.as_deref(), Some(MERGE_B));
    assert_eq!(final_rows[1].3, None);
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 2);
    let pending_final: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_final, 0);
    let leaked: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM environment_deployment_events \
         WHERE environment_id = $1 AND payload::text LIKE '%TEST_GITEA_SECRET_VALUE%')",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!leaked);
}

#[tokio::test]
async fn reconcile_loop_retries_transient_gitea_outages_and_advances_deferred_alpha_unattended_over_http()
 {
    let Some(db) = migrated_test_db_or_skip("at_s16_reconcile_loop_outage").await else {
        return;
    };
    let transport = Arc::new(FixtureTransport::with_responses(vec![fixture_response(
        json!({
            "id": 601,
            "html_url": "https://gitea.example.invalid/atrium/reconcile-loop/actions/runs/601"
        }),
    )]));
    let resolver = || {
        MapSecretResolver::new([(
            "secret://atrium/gitea-token".to_owned(),
            "TEST_GITEA_SECRET_VALUE".to_owned(),
        )])
    };
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(GiteaActionsProvider::new(
            Some(transport.clone()),
            Some(Arc::new(resolver())),
        )),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-loop-outage-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-loop-outage", "AT-S16 Loop Outage", owner).await;
    set_repository_url(
        pool,
        project,
        Some("ssh://git@gitea.example.invalid:2222/atrium/ats16-loop-outage.git"),
    )
    .await;
    let owner_session = login(&app, "ats16-loop-outage-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/reconcile-loop",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "auto",
            "target_branch": "dev",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/reconcile-loop",
                "workflow": "deploy.yml",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let alpha_id = env_id(&created);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();

    let task_a =
        seed_done_task_with_merge(pool, project, "Loop outage A", "done", Some(MERGE_A)).await;
    let task_b =
        seed_done_task_with_merge(pool, project, "Loop outage B", "done", Some(MERGE_B)).await;
    let worker = seed_worker(pool, "ats16-loop-outage-worker").await;
    let sync_service = CheckoutSyncService::with_environment_providers(
        pool.clone(),
        EnvironmentProviderRegistry::with_fake_and_gitea(GiteaActionsProvider::new(
            Some(transport.clone()),
            Some(Arc::new(resolver())),
        )),
    );
    complete_checkout_sync_for_merge(pool, &sync_service, worker, owner, project, task_a, MERGE_A)
        .await;
    complete_checkout_sync_for_merge(pool, &sync_service, worker, owner, project, task_b, MERGE_B)
        .await;
    let first_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_A)
    .fetch_one(pool)
    .await
    .unwrap();

    // No queued fixture response remains, so every background poll receives the fixture's default
    // transient `Unavailable` error while the provider status API is unreachable.
    let reconcile_task = atrium_server::environments::spawn_reconciliation_loop_with_interval(
        app.state.clone(),
        std::time::Duration::from_millis(10),
    );
    let outage_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let observations: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_deployment_events \
             WHERE deployment_id = $1 AND event_type = 'status_observation_failed'",
        )
        .bind(first_dep)
        .fetch_one(pool)
        .await
        .unwrap();
        if observations >= 1 {
            break;
        }
        if tokio::time::Instant::now() >= outage_deadline {
            reconcile_task.abort();
            panic!("background reconciliation never observed the temporary provider outage");
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // Several further sweeps during the same outage must dedupe the transient observation, keep
    // the deployment active and leave the deferred commit queued.
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    let observations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE deployment_id = $1 AND event_type = 'status_observation_failed'",
    )
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(observations, 1, "repeated identical outages must dedupe");
    let outage_state: (String, Option<String>, Option<OffsetDateTime>) = sqlx::query_as(
        "SELECT status, error, finished_at FROM environment_deployments WHERE id = $1",
    )
    .bind(first_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(outage_state.0, "building");
    assert_eq!(outage_state.1, None);
    assert_eq!(outage_state.2, None);
    assert_eq!(current_deployment_pointer(pool, &alpha_id).await, None);
    let failed_during_outage: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployments \
         WHERE environment_id = $1 AND status = 'failed'",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_during_outage, 0);
    let pending_during_outage: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_during_outage, 1);
    assert_eq!(deployment_count(pool, &alpha_id).await, 1);

    // The provider recovers; the same background loop confirms A, dispatches the deferred FIFO
    // commit B and confirms B without any manual refresh endpoint call.
    transport.push_responses(vec![
        fixture_response(json!({
            "id": 601,
            "status": "completed",
            "conclusion": "success",
            "head_sha": MERGE_A
        })),
        fixture_response(json!({
            "id": 602,
            "html_url": "https://gitea.example.invalid/atrium/reconcile-loop/actions/runs/602"
        })),
        fixture_response(json!({
            "id": 602,
            "status": "completed",
            "conclusion": "success",
            "head_sha": MERGE_B
        })),
    ]);
    let recovery_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let deployments: Vec<(String, String)> = sqlx::query_as(
            "SELECT status, commit_sha FROM environment_deployments \
             WHERE environment_id = $1 ORDER BY commit_sha",
        )
        .bind(alpha_uuid)
        .fetch_all(pool)
        .await
        .unwrap();
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
        )
        .bind(alpha_uuid)
        .fetch_one(pool)
        .await
        .unwrap();
        if deployments.len() == 2
            && deployments.iter().all(|(status, _)| status == "succeeded")
            && pending == 0
        {
            break;
        }
        if tokio::time::Instant::now() >= recovery_deadline {
            reconcile_task.abort();
            panic!(
                "background reconciliation did not recover from the temporary outage: \
                 deployments={deployments:?} pending={pending}"
            );
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    reconcile_task.abort();

    let rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT status, commit_sha, confirmed_commit_sha, error FROM environment_deployments \
         WHERE environment_id = $1 ORDER BY commit_sha",
    )
    .bind(alpha_uuid)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].0, "succeeded");
    assert_eq!(rows[0].1, MERGE_A);
    assert_eq!(rows[0].2.as_deref(), Some(MERGE_A));
    assert_eq!(rows[0].3, None);
    assert_eq!(rows[1].0, "succeeded");
    assert_eq!(rows[1].1, MERGE_B);
    assert_eq!(rows[1].2.as_deref(), Some(MERGE_B));
    assert_eq!(rows[1].3, None);
    let second_dep: Uuid = sqlx::query_scalar(
        "SELECT id FROM environment_deployments \
         WHERE environment_id = $1 AND commit_sha = $2",
    )
    .bind(alpha_uuid)
    .bind(MERGE_B)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        current_deployment_pointer(pool, &alpha_id).await,
        Some(second_dep)
    );
    assert_eq!(provider_dispatch_count(pool, &alpha_id).await, 2);
    assert_eq!(deployment_count(pool, &alpha_id).await, 2);
    let failed_status_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND to_status = 'failed'",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(failed_status_events, 0);
    let pending_final: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_pending_alpha_deployments WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pending_final, 0);
    let leaked: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM environment_deployment_events \
         WHERE environment_id = $1 AND payload::text LIKE '%TEST_GITEA_SECRET_VALUE%')",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!leaked);
}

#[tokio::test]
async fn contradictory_provider_success_evidence_fails_closed_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_contradictory_provider_status").await else {
        return;
    };
    let image_tag = format!(
        "registry.example.invalid/atrium/contradict:{}",
        &MERGE_A[..12]
    );
    let transport = Arc::new(FixtureTransport::with_responses(vec![
        fixture_response(json!({
            "id": 8101,
            "html_url": "https://gitea.example.invalid/atrium/contradict/actions/runs/8101"
        })),
        fixture_response(json!({
            "id": 8101,
            "status": "success",
            "conclusion": "failure",
            "head_sha": MERGE_A,
            "version_tag": "v1",
            "image_tag": image_tag
        })),
        fixture_response(json!({
            "id": 8102,
            "html_url": "https://gitea.example.invalid/atrium/contradict/actions/runs/8102"
        })),
        fixture_response(json!({
            "id": 8102,
            "status": "completed",
            "conclusion": "success",
            "failed": true,
            "head_sha": MERGE_A,
            "version_tag": "v2",
            "image_tag": image_tag
        })),
        fixture_response(json!({
            "id": 8103,
            "html_url": "https://gitea.example.invalid/atrium/contradict/actions/runs/8103"
        })),
        fixture_response(json!({
            "id": 8103,
            "status": "completed",
            "conclusion": "success",
            "head_sha": MERGE_A,
            "version_tag": "v3",
            "image_tag": image_tag
        })),
    ]));
    let resolver = MapSecretResolver::new([(
        "secret://atrium/gitea-token".to_owned(),
        "TEST_GITEA_SECRET_VALUE".to_owned(),
    )]);
    let gitea = GiteaActionsProvider::new(Some(transport.clone()), Some(Arc::new(resolver)));
    let app = TestApp::new_with_providers(
        &db,
        now(),
        EnvironmentProviderRegistry::with_fake_and_gitea(gitea),
    );
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-contradict-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-contradict", "AT-S16 Contradictions", owner).await;
    let owner_session = login(&app, "ats16-contradict-owner@example.test").await;
    seed_secret_binding(
        pool,
        project,
        owner,
        "gitea_actions",
        "secret://atrium/gitea-token",
        "https://gitea.example.invalid/atrium/contradict",
    )
    .await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Contradiction lane",
            "slug": "contradiction-lane",
            "kind": "custom",
            "provider_config": {
                "provider": "gitea_actions",
                "base_url": "https://gitea.example.invalid",
                "repository": "atrium/contradict",
                "workflow": "deploy.yml",
                "image_repository": "registry.example.invalid/atrium/contradict",
                "secret_ref": "secret://atrium/gitea-token"
            }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let environment_id = env_id(&created);

    for (index, version_tag) in ["v1", "v2"].into_iter().enumerate() {
        let dispatched = trigger(
            &app,
            owner_session.mutation_headers(),
            project,
            &environment_id,
            json!({
                "source_type": "commit",
                "commit_sha": MERGE_A,
                "version_tag": version_tag
            }),
        )
        .await;
        assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
        let deployment = deployment_id(&dispatched);
        let refreshed = refresh(
            &app,
            owner_session.mutation_headers(),
            project,
            &environment_id,
            &deployment,
        )
        .await;
        assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
        assert_eq!(
            refreshed.body["status"], "failed",
            "contradictory provider evidence must never succeed (attempt {index}): {}",
            refreshed.text
        );
        assert_eq!(refreshed.body["confirmed_commit_sha"], Value::Null);
        assert_eq!(refreshed.body["error"], "contradictory_provider_evidence");
    }
    assert_eq!(
        current_deployment_pointer(pool, &environment_id).await,
        None
    );
    let succeeded_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events \
         WHERE environment_id = $1 AND to_status = 'succeeded'",
    )
    .bind(Uuid::parse_str(&environment_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(succeeded_events, 0);

    // Consistent exact provider confirmation still succeeds on the same lane.
    let dispatched = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        json!({
            "source_type": "commit",
            "commit_sha": MERGE_A,
            "version_tag": "v3"
        }),
    )
    .await;
    assert_eq!(dispatched.status, StatusCode::OK, "{}", dispatched.text);
    let deployment = deployment_id(&dispatched);
    let refreshed = refresh(
        &app,
        owner_session.mutation_headers(),
        project,
        &environment_id,
        &deployment,
    )
    .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
    assert_eq!(refreshed.body["status"], "succeeded", "{}", refreshed.text);
    assert_eq!(refreshed.body["confirmed_commit_sha"], MERGE_A);
    assert_eq!(
        current_deployment_pointer(pool, &environment_id).await,
        Some(Uuid::parse_str(&deployment).unwrap())
    );
    let leaked: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM environment_deployment_events \
         WHERE environment_id = $1 AND payload::text LIKE '%TEST_GITEA_SECRET_VALUE%')",
    )
    .bind(Uuid::parse_str(&environment_id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(!leaked);
}

#[tokio::test]
async fn production_uses_authoritative_beta_confirmation_order_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_beta_confirmation_order").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-beta-order-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-beta-order", "AT-S16 Beta Order", owner).await;
    let owner_session = login(&app, "ats16-beta-order-owner@example.test").await;
    let beta_one = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta one",
            "slug": "beta-one",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta_one.status, StatusCode::OK, "{}", beta_one.text);
    let beta_one_id = env_id(&beta_one);
    let beta_two = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Beta two",
            "slug": "beta-two",
            "kind": "beta",
            "deploy_policy": "manual",
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(beta_two.status, StatusCode::OK, "{}", beta_two.text);
    let beta_two_id = env_id(&beta_two);
    let production = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Production",
            "slug": "production",
            "kind": "production",
            "deploy_policy": "approval",
            "protected": true,
            "required_approvals": 1,
            "provider_config": {"provider": "fake"}
        }),
    )
    .await;
    assert_eq!(production.status, StatusCode::OK, "{}", production.text);
    let production_id = env_id(&production);

    let task = seed_merged_task_with_history(
        pool,
        project,
        "Beta order task",
        MERGE_D,
        Some(&"1".repeat(40)),
        Some(&"2".repeat(40)),
        now(),
    )
    .await;

    let mut beta_deployments = Vec::new();
    for (beta_id, label) in [(&beta_one_id, "one"), (&beta_two_id, "two")] {
        let candidate = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/environment-candidates"),
            owner_session.mutation_headers(),
            Some(&json!({
                "name": format!("Candidate {label}"),
                "task_ids": [task.to_string()],
                "tests_passed": true,
                "test_summary": "isolated fake composition tests",
                "environment_id": beta_id
            })),
        )
        .await;
        assert_eq!(candidate.status, StatusCode::OK, "{}", candidate.text);
        let candidate_id = candidate.body["id"].as_str().expect("candidate id");
        let promoted = promote_beta_candidate(
            &app,
            owner_session.mutation_headers(),
            project,
            beta_id,
            candidate_id,
            json!({"version_tag": format!("beta-{label}")}),
        )
        .await;
        assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.text);
        let deployment = deployment_id(&promoted);
        let refreshed = refresh(
            &app,
            owner_session.mutation_headers(),
            project,
            beta_id,
            &deployment,
        )
        .await;
        assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.text);
        assert_eq!(refreshed.body["status"], "succeeded", "{}", refreshed.text);
        beta_deployments.push(deployment);
    }
    let beta_one_dep = Uuid::parse_str(&beta_deployments[0]).unwrap();
    let beta_two_dep = Uuid::parse_str(&beta_deployments[1]).unwrap();

    // Authoritative confirmation order is the append-only success timeline event; beta-two was
    // confirmed after beta-one even though beta-one's mutable timestamps are later.
    let success_event_ids: (i64, i64) = sqlx::query_as(
        "SELECT \
            (SELECT max(id) FROM environment_deployment_events \
             WHERE deployment_id = $1 AND event_type = 'status_changed' AND to_status = 'succeeded'), \
            (SELECT max(id) FROM environment_deployment_events \
             WHERE deployment_id = $2 AND event_type = 'status_changed' AND to_status = 'succeeded')",
    )
    .bind(beta_one_dep)
    .bind(beta_two_dep)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        success_event_ids.1 > success_event_ids.0,
        "beta-two must be confirmed later: {success_event_ids:?}"
    );
    let later = OffsetDateTime::from_unix_timestamp(1_800_000_500).unwrap();
    let earlier = OffsetDateTime::from_unix_timestamp(1_800_000_400).unwrap();
    sqlx::query(
        "UPDATE environment_deployments SET finished_at = $2, updated_at = $2 WHERE id = $1",
    )
    .bind(beta_one_dep)
    .bind(later)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE environment_deployments SET finished_at = $2, updated_at = $2 WHERE id = $1",
    )
    .bind(beta_two_dep)
    .bind(earlier)
    .execute(pool)
    .await
    .unwrap();

    let target = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{production_id}/production-target"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(target.status, StatusCode::OK, "{}", target.text);
    assert_eq!(
        target.body["latest_stable_beta"]["id"],
        beta_two_dep.to_string(),
        "latest stable beta must follow authoritative confirmation order: {}",
        target.text
    );

    let production_revision =
        environment_revision(&app, owner_session.read_headers(), project, &production_id).await;
    let production_url =
        format!("/api/v1/projects/{project}/environments/{production_id}/production-deployments");
    let stale = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_one_dep.to_string(),
            "reason": "Older beta must be rejected",
            "confirmed": true,
            "expected_revision": production_revision
        })),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "conflict");
    let approved = send_json(
        &app,
        Method::POST,
        &production_url,
        owner_session.mutation_headers(),
        Some(&json!({
            "beta_deployment_id": beta_two_dep.to_string(),
            "reason": "Latest confirmed beta",
            "confirmed": true,
            "expected_revision": production_revision
        })),
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "{}", approved.text);
    assert_eq!(approved.body["status"], "building");
    assert_eq!(
        approved.body["snapshot"]["beta_deployment_id"],
        beta_two_dep.to_string()
    );
}

#[tokio::test]
async fn deployment_timeline_returns_most_recent_events_when_more_than_500_exist_over_http() {
    let Some(db) = migrated_test_db_or_skip("at_s16_timeline_window").await else {
        return;
    };
    let app = TestApp::new_with_providers(&db, now(), EnvironmentProviderRegistry::with_fake());
    let pool = &app.pool;
    let owner = seed_account(pool, "ats16-window-owner@example.test", "owner").await;
    let project = seed_project(pool, "ats16-window", "AT-S16 Timeline Window", owner).await;
    let owner_session = login(&app, "ats16-window-owner@example.test").await;
    let created = create_env(
        &app,
        owner_session.mutation_headers(),
        project,
        json!({
            "name": "Alpha",
            "slug": "alpha",
            "kind": "alpha",
            "deploy_policy": "manual",
            "provider_config": { "provider": "fake" }
        }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let alpha_id = env_id(&created);
    let alpha_uuid = Uuid::parse_str(&alpha_id).unwrap();
    let deploy = trigger(
        &app,
        owner_session.mutation_headers(),
        project,
        &alpha_id,
        json!({ "source_type": "commit", "commit_sha": MERGE_A }),
    )
    .await;
    assert_eq!(deploy.status, StatusCode::OK, "{}", deploy.text);
    let deployment_uuid = Uuid::parse_str(&deployment_id(&deploy)).unwrap();

    // Append enough timeline events that the bounded window must roll forward; older entries
    // beyond the newest 500 must no longer hide the recent activity.
    sqlx::query(
        "INSERT INTO environment_deployment_events \
            (project_id, environment_id, deployment_id, event_type, actor_id, payload, created_at) \
         SELECT $1, $2, $3, 'timeline_window_probe', 'system', \
            jsonb_build_object('probe', n), $4 \
         FROM generate_series(1, 505) AS n",
    )
    .bind(project)
    .bind(alpha_uuid)
    .bind(deployment_uuid)
    .bind(now())
    .execute(pool)
    .await
    .expect("insert timeline events");

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM environment_deployment_events WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        total > 500,
        "fixture must exceed the timeline window: {total}"
    );
    let newest_id: i64 = sqlx::query_scalar(
        "SELECT max(id) FROM environment_deployment_events WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();
    let oldest_id: i64 = sqlx::query_scalar(
        "SELECT min(id) FROM environment_deployment_events WHERE environment_id = $1",
    )
    .bind(alpha_uuid)
    .fetch_one(pool)
    .await
    .unwrap();

    let timeline = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/environments/{alpha_id}/events"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(timeline.status, StatusCode::OK, "{}", timeline.text);
    let items = timeline.body["items"]
        .as_array()
        .expect("timeline items array");
    assert_eq!(items.len(), 500, "timeline window must stay bounded");
    let ids: Vec<i64> = items
        .iter()
        .map(|item| item["id"].as_i64().expect("event id"))
        .collect();
    let mut ascending = ids.clone();
    ascending.sort_unstable();
    assert_eq!(ids, ascending, "timeline must remain oldest-first");
    assert_eq!(
        ids.last().copied(),
        Some(newest_id),
        "newest recent event must stay visible beyond 500 total events"
    );
    assert_eq!(
        ids.first().copied(),
        Some(newest_id - 499),
        "window must contain the newest 500 events"
    );
    assert!(
        !ids.contains(&oldest_id),
        "oldest event beyond the bounded window should be excluded"
    );
    assert!(
        items
            .iter()
            .any(|item| item["event_type"] == "timeline_window_probe"),
        "recent probe events must be returned: {}",
        timeline.text
    );
}
