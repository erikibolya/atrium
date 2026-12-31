//! HTTP handlers for P3-09 admin/ops update endpoints and worker update/checkout-sync routes.
//!
//! Admin routes under `/api/v1/ops/updates` require an owner/admin cookie session (with CSRF on
//! unsafe methods) or a PAT carrying `ops:admin` (writes) / `ops:admin|ops:read` (reads);
//! read-only PATs are denied mutations and agent tokens are rejected by the global token policy
//! and handler checks. Worker routes under `/api/v1/worker/*` require the bound agent token with
//! `worker:update` (update jobs) or `worker:execute` (checkout sync) scope; PATs/sessions are
//! rejected by the worker path policy. Every mutation is audited in the state transaction and
//! every error uses the shared REST error envelope.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::HEADER_ATRIUM_PROTOCOL;
use atrium_contracts::updates::{
    AbandonUpdateRequest, CheckoutSyncJobListResponse, CheckoutSyncStatus, ScheduleUpdateRequest,
    StaleBuildSnapshot, UpdateJobListResponse, WorkerCheckoutSyncClaimRequest,
    WorkerCheckoutSyncClaimResponse, WorkerCheckoutSyncJobDispatch,
    WorkerCheckoutSyncResultRequest, WorkerCheckoutSyncResultResponse, WorkerUpdateClaimRequest,
    WorkerUpdateJobResponse, WorkerUpdateStateReport, WorkerUpdateStateResponse,
    idempotency_key_issue,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::WORKER_PROTOCOL_VERSION;
use axum::Router;
use axum::body::to_bytes;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::de::DeserializeOwned;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, MutationCredential, require_actor};
use crate::api::http::{
    database_error, forbidden_error, insufficient_scope_error, is_json_content_type,
    malformed_body_error, parse_path_uuid, parse_query_pairs, parse_query_u32,
    payload_too_large_error, reject_unknown_query, unsupported_media_type_error,
    validation_failed_error,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::AccessPolicy;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::{principal_has_any_scope, principal_has_scope};
use crate::updates::error::UpdateError;
use crate::updates::stale::StaleBuildService;
use crate::updates::sync_jobs::{
    CheckoutSyncService, ClaimCheckoutSyncRequest, parse_job_id as parse_sync_job_id,
};
use crate::updates::update_jobs::UpdateJobService;
use crate::worker_api::http::worker_credential;

const MAX_UPDATE_BODY_BYTES: usize = 256 * 1024;
const MAX_IDEMPOTENCY_KEY_CHARS: usize = 200;
const HEADER_IDEMPOTENCY_KEY: &str = "idempotency-key";
const HEADER_IDEMPOTENT_REPLAY: &str = "x-atrium-idempotent-replay";

/// Returns the P3-09 updates router merged by `crate::build_router`.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/ops/updates",
            get(list_update_jobs).post(schedule_update),
        )
        .route("/api/v1/ops/updates/stale-builds", get(get_stale_builds))
        .route(
            "/api/v1/ops/updates/stale-builds/refresh",
            post(refresh_stale_builds),
        )
        .route(
            "/api/v1/ops/updates/checkout-sync",
            get(list_checkout_sync_jobs),
        )
        .route(
            "/api/v1/ops/updates/checkout-sync/reconcile",
            post(reconcile_checkout_sync_protected),
        )
        .route("/api/v1/ops/updates/{job_id}", get(get_update_job))
        .route("/api/v1/ops/updates/{job_id}/abandon", post(abandon_update))
        .route(
            "/api/v1/worker/update-jobs/claim",
            post(worker_claim_update_job),
        )
        .route(
            "/api/v1/worker/update-jobs/{job_id}/state",
            post(worker_report_update_state),
        )
        .route(
            "/api/v1/worker/checkout-sync/claim",
            post(worker_claim_checkout_sync),
        )
        .route(
            "/api/v1/worker/checkout-sync/{job_id}/result",
            post(worker_submit_checkout_sync_result),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn map_error(error: UpdateError) -> ApiError {
    error.into_api_error()
}

fn require_ops_actor(principal: &Principal, mutation: bool) -> ApiResult<Actor<'_>> {
    let actor = require_actor(principal)?;
    if !AccessPolicy::is_global_admin(actor.global_role) {
        return Err(forbidden_error());
    }
    match principal.kind {
        PrincipalKind::Session => {}
        PrincipalKind::Pat => {
            if mutation && principal.read_only {
                return Err(insufficient_scope_error("Token is read-only."));
            }
            let required: &[&str] = if mutation {
                &["ops:admin"]
            } else {
                &["ops:admin", "ops:read"]
            };
            if !principal_has_any_scope(principal, required) {
                return Err(insufficient_scope_error(
                    "Token lacks the required ops scope.",
                ));
            }
        }
        PrincipalKind::AgentToken => {
            return Err(insufficient_scope_error(
                "Agent tokens are restricted to worker routes.",
            ));
        }
    }
    Ok(actor)
}

fn require_worker_write(
    principal: &Principal,
    requested_worker_id: Uuid,
    required_scope: &'static str,
) -> ApiResult<Uuid> {
    if principal.kind != PrincipalKind::AgentToken {
        return Err(insufficient_scope_error(
            "Worker routes require an agent token.",
        ));
    }
    let Some(bound_worker) = principal.worker_id else {
        return Err(ApiError::not_found());
    };
    if bound_worker.as_uuid() != requested_worker_id {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "Worker identity does not match the bound agent token.",
        ));
    }
    if !principal_has_scope(principal, required_scope) {
        return Err(insufficient_scope_error(
            "Token lacks the required worker scope.",
        ));
    }
    Ok(bound_worker.as_uuid())
}

async fn ensure_worker_not_revoked(state: &AppState, worker_id: Uuid) -> ApiResult<()> {
    let revoked: Option<Option<OffsetDateTime>> =
        sqlx::query_scalar("SELECT revoked_at FROM workers WHERE id = $1")
            .bind(worker_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| {
                tracing::error!(
                    error = %crate::audit::redact_log_message(&error.to_string()),
                    "worker revocation lookup failed"
                );
                ApiError::internal_error()
            })?;
    match revoked {
        None => Err(ApiError::not_found()),
        Some(Some(_)) => Err(ApiError::new(
            ErrorCode::Forbidden,
            "Worker registration is revoked.",
        )),
        Some(None) => Ok(()),
    }
}

fn require_protocol_header(headers: &HeaderMap) -> ApiResult<()> {
    let Some(value) = headers.get(HEADER_ATRIUM_PROTOCOL) else {
        return Ok(());
    };
    let text = value.to_str().map_err(|_| protocol_error())?.trim();
    let parsed = text.parse::<u32>().map_err(|_| protocol_error())?;
    if parsed != WORKER_PROTOCOL_VERSION {
        return Err(protocol_error());
    }
    Ok(())
}

fn protocol_error() -> ApiError {
    ApiError::new(
        ErrorCode::ProtocolUnsupported,
        "Unsupported worker protocol version.",
    )
    .with_details(json!({ "supported_protocol_version": WORKER_PROTOCOL_VERSION }))
}

async fn read_update_json_body<T: DeserializeOwned>(request: Request) -> ApiResult<T> {
    if !is_json_content_type(request.headers()) {
        return Err(unsupported_media_type_error());
    }
    let bytes = to_bytes(request.into_body(), MAX_UPDATE_BODY_BYTES)
        .await
        .map_err(|_| payload_too_large_error(MAX_UPDATE_BODY_BYTES as u64))?;
    serde_json::from_slice::<T>(&bytes).map_err(|_| malformed_body_error())
}

fn idempotency_key_from_headers(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(HEADER_IDEMPOTENCY_KEY) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        validation_failed_error(vec![atrium_contracts::validation::ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be printable text.",
        )])
    })?;
    if let Some(issue) = idempotency_key_issue(raw) {
        return Err(validation_failed_error(vec![issue]));
    }
    if raw.chars().count() > MAX_IDEMPOTENCY_KEY_CHARS {
        return Err(validation_failed_error(vec![
            atrium_contracts::validation::ValidationIssue::header(
                "/Idempotency-Key",
                "too_long",
                "Idempotency-Key is too long.",
            ),
        ]));
    }
    Ok(Some(raw.to_owned()))
}

fn parse_limit(request: &Request) -> ApiResult<u32> {
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit"])?;
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        let issue = atrium_contracts::validation::ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        );
        return Err(
            ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
                .with_details(json!({ "issues": [issue] })),
        );
    }
    Ok(limit)
}

fn replay_header(mut response: Response, replayed: bool) -> Response {
    if replayed {
        response.headers_mut().insert(
            HeaderName::from_static(HEADER_IDEMPOTENT_REPLAY),
            HeaderValue::from_static("true"),
        );
    }
    response
}

async fn schedule_update(
    State(state): State<AppState>,
    principal: Principal,
    _context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_ops_actor(&principal, true)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let idempotency_key = idempotency_key_from_headers(request.headers())?;
    let body: ScheduleUpdateRequest = read_update_json_body(request).await?;
    body.validate().map_err(validation_failed_error)?;
    let expectation = state.config().expected_platform();
    let now = state.auth().now();
    let manifest = &body.signed_manifest.manifest;
    if let Some(issue) = manifest.target_issue(expectation) {
        return Err(validation_failed_error(vec![issue]));
    }
    let check_validity = |at: OffsetDateTime| {
        let millis = at.unix_timestamp_nanos().div_euclid(1_000_000);
        if millis < i128::from(manifest.issued_at.unix_millis()) {
            return Err(validation_failed_error(vec![
                atrium_contracts::validation::ValidationIssue::body(
                    "/signed_manifest/manifest/issued_at",
                    "invalid_value",
                    "Update manifest is not yet valid.",
                ),
            ]));
        }
        if millis < i128::from(manifest.expires_at.unix_millis()) {
            return Ok(());
        }
        Err(validation_failed_error(vec![
            atrium_contracts::validation::ValidationIssue::body(
                "/signed_manifest/manifest/expires_at",
                "invalid_value",
                "Update manifest is expired.",
            ),
        ]))
    };
    check_validity(now)?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let outcome = UpdateJobService::schedule_request_in_tx(
        &mut tx,
        &body,
        crate::queue::QueueActor::User(actor.account_id),
        actor.account_id,
        idempotency_key.as_deref(),
        now,
    )
    .await
    .map_err(map_error)?;
    let response = crate::api::http::json_ok(&outcome.response, None)?;
    check_validity(credential.check_global(&state, tx.as_mut()).await?)?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    Ok(replay_header(response, outcome.replayed))
}

async fn list_update_jobs(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_actor(&principal, false)?;
    let limit = parse_limit(&request)?;
    let service = UpdateJobService::new(state.pool().clone());
    let items = service.list_jobs(limit).await.map_err(map_error)?;
    let response = UpdateJobListResponse { items };
    crate::api::http::json_ok(&response, None)
}

async fn get_update_job(
    State(state): State<AppState>,
    principal: Principal,
    Path(job_id): Path<String>,
) -> ApiResult<Response> {
    require_ops_actor(&principal, false)?;
    let job_id = parse_path_uuid(&job_id)?;
    let service = UpdateJobService::new(state.pool().clone());
    let job = service
        .get_job(job_id)
        .await
        .map_err(map_error)?
        .ok_or_else(ApiError::not_found)?;
    crate::api::http::json_ok(&job, None)
}

async fn abandon_update(
    State(state): State<AppState>,
    principal: Principal,
    Path(job_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_ops_actor(&principal, true)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let job_id = parse_path_uuid(&job_id)?;
    let body: AbandonUpdateRequest = read_update_json_body(request).await?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let view = UpdateJobService::abandon_in_tx(
        &mut tx,
        job_id,
        &body,
        actor.account_id,
        state.auth().now(),
        state.config().worker_offline_after(),
    )
    .await?;
    let response = crate::api::http::json_ok(&view, None)?;
    credential.check_global(&state, tx.as_mut()).await?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    Ok(response)
}

async fn get_stale_builds(
    State(state): State<AppState>,
    principal: Principal,
) -> ApiResult<Response> {
    require_ops_actor(&principal, false)?;
    let expectation = state.config().expected_platform().clone();
    let service = StaleBuildService::new(state.pool().clone(), expectation);
    let snapshot = service
        .snapshot(state.auth().now())
        .await
        .map_err(map_error)?;
    crate::api::http::json_ok(&snapshot, None)
}

async fn refresh_stale_builds(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_actor(&principal, true)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let expectation = state.config().expected_platform().clone();
    let service = StaleBuildService::new(state.pool().clone(), expectation);
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let now = state.auth().now();
    let workers = service
        .evaluate_all_in_tx(&mut tx, now)
        .await
        .map_err(map_error)?;
    let expected = service.expectation().clone();
    let snapshot = StaleBuildSnapshot {
        server_time: crate::api::http::timestamp_from_datetime(now)?,
        expected_version: expected.expected_version,
        expected_commit: expected.expected_commit,
        expected_renderers: expected.expected_renderers,
        workers,
    };
    let response = crate::api::http::json_ok(&snapshot, None)?;
    credential.check_global(&state, tx.as_mut()).await?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    Ok(response)
}

async fn list_checkout_sync_jobs(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_actor(&principal, false)?;
    let limit = parse_limit(&request)?;
    let service = CheckoutSyncService::new(state.pool().clone());
    let projects = (principal.kind == PrincipalKind::Pat).then(|| {
        if principal.team_ids.is_empty() {
            principal
                .project_ids
                .iter()
                .map(|id| id.as_uuid())
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        }
    });
    let items = service
        .list_jobs_for_projects(limit, projects.as_deref())
        .await
        .map_err(map_error)?;
    let response = CheckoutSyncJobListResponse { items };
    crate::api::http::json_ok(&response, None)
}

async fn reconcile_checkout_sync_protected(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_ops_actor(&principal, true)?;
    if principal.kind != PrincipalKind::Session {
        return Err(forbidden_error());
    }
    reject_unknown_query(&parse_query_pairs(request.uri()), &[])?;
    let _: atrium_contracts::updates::CheckoutSyncReconcileRequest =
        read_update_json_body(request).await?;
    let service = CheckoutSyncService::with_gitea_pull_requests(
        state.pool().clone(),
        state.environment_providers().clone(),
        state.gitea_pull_requests().clone(),
    );
    let report = service
        .reconcile_protected_integrations(state.auth().now())
        .await
        .map_err(map_error)?;
    crate::api::http::json_ok(&report, None)
}

async fn worker_claim_update_job(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let credential = worker_credential(&state, &principal, request.headers())?;
    let body: WorkerUpdateClaimRequest = read_update_json_body(request).await?;
    body.validate().map_err(validation_failed_error)?;
    let worker_id = require_worker_write(&principal, body.worker_id.as_uuid(), "worker:update")?;
    ensure_worker_not_revoked(&state, worker_id).await?;
    let service = UpdateJobService::new(state.pool().clone());
    let job = service
        .claim_scoped(
            worker_id,
            state.auth().now(),
            Some(&credential),
            body.expected_job_id.as_deref(),
        )
        .await
        .map_err(map_error)?;
    match job {
        Some(job) => {
            let response = WorkerUpdateJobResponse { job };
            crate::api::http::json_ok(&response, None)
        }
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

async fn worker_report_update_state(
    State(state): State<AppState>,
    principal: Principal,
    Path(job_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let job_id = parse_path_uuid(&job_id)?;
    let credential = worker_credential(&state, &principal, request.headers())?;
    let body: WorkerUpdateStateReport = read_update_json_body(request).await?;
    body.validate().map_err(validation_failed_error)?;
    let worker_id = require_worker_write(&principal, body.worker_id.as_uuid(), "worker:update")?;
    ensure_worker_not_revoked(&state, worker_id).await?;
    let service = UpdateJobService::new(state.pool().clone());
    let (job, replayed) = service
        .report_scoped(
            job_id,
            worker_id,
            &body,
            state.auth().now(),
            Some(&credential),
        )
        .await
        .map_err(map_error)?;
    let response = crate::api::http::json_ok(&WorkerUpdateStateResponse { job }, None)?;
    Ok(replay_header(response, replayed))
}

async fn worker_claim_checkout_sync(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let credential = worker_credential(&state, &principal, request.headers())?;
    let body: WorkerCheckoutSyncClaimRequest = read_update_json_body(request).await?;
    body.validate().map_err(validation_failed_error)?;
    let worker_id = require_worker_write(&principal, body.worker_id.as_uuid(), "worker:execute")?;
    ensure_worker_not_revoked(&state, worker_id).await?;
    // Checkout sync publishes a project branch, including changes from
    // other teams. Team workers remain eligible for ordinary task claims.
    if !principal.team_ids.is_empty() {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let allowed_projects: Vec<Uuid> = principal
        .project_ids
        .iter()
        .map(|project_id| project_id.as_uuid())
        .collect();
    let service = CheckoutSyncService::new(state.pool().clone());
    let issued_at = state.auth().now();
    let claimed = service
        .claim_for_worker(
            &ClaimCheckoutSyncRequest {
                worker_id,
                allowed_project_ids: allowed_projects,
                now: issued_at,
            },
            body.protected_integration_v1,
            Some((&credential, state.config().worker_offline_after())),
        )
        .await
        .map_err(map_error)?;
    let Some(claimed) = claimed else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let job_view = &claimed.job;
    let job = WorkerCheckoutSyncJobDispatch {
        job_id: job_view.job_id.clone(),
        idempotency_key: format!(
            "checkout_sync:{}:{}",
            job_view.job_id, job_view.target_commit
        ),
        project_id: job_view.project_id,
        task_id: job_view.task_id,
        run_id: job_view.run_id,
        target_branch: job_view.target_branch.clone(),
        target_commit: job_view.target_commit.clone(),
        repository_url: claimed.repository_url.clone(),
        sync_mode: job_view.sync_mode,
        sync_phase: job_view.sync_phase,
        integration_branch: job_view.integration_branch.clone(),
        protected_base_branch: job_view.protected_base_branch.clone(),
        local_merge_commit: job_view.local_merge_commit.clone(),
        remote_merge_commit: job_view.remote_merge_commit.clone(),
        reviewed_base_commit: job_view.reviewed_base_commit.clone(),
        reviewed_head_commit: job_view.reviewed_head_commit.clone(),
        lease_id: claimed.lease_id.to_string(),
        lease_token: claimed.lease_token,
        lease_issued_at: Some(crate::api::http::timestamp_from_datetime(issued_at)?),
        lease_expires_at: crate::api::http::timestamp_from_datetime(claimed.lease_expires_at)?,
        attempt: job_view.attempt,
    };
    let response = WorkerCheckoutSyncClaimResponse { job };
    crate::api::http::json_ok(&response, None)
}

async fn worker_submit_checkout_sync_result(
    State(state): State<AppState>,
    principal: Principal,
    Path(job_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    require_protocol_header(request.headers())?;
    let job_id = parse_sync_job_id(&job_id).map_err(map_error)?;
    let credential = worker_credential(&state, &principal, request.headers())?;
    let body: WorkerCheckoutSyncResultRequest = read_update_json_body(request).await?;
    body.validate().map_err(validation_failed_error)?;
    let worker_id = require_worker_write(&principal, body.worker_id.as_uuid(), "worker:execute")?;
    ensure_worker_not_revoked(&state, worker_id).await?;
    if !principal.team_ids.is_empty() {
        return Err(ApiError::not_found());
    }
    let service = CheckoutSyncService::with_gitea_pull_requests(
        state.pool().clone(),
        state.environment_providers().clone(),
        state.gitea_pull_requests().clone(),
    );
    let outcome = service
        .complete_scoped_request(
            job_id,
            &body,
            state.auth().now(),
            Some((&credential, &principal.project_ids)),
        )
        .await
        .map_err(|error| match error {
            UpdateError::Database(ref db) if crate::queue::error::lock_unavailable(db) => {
                ApiError::new(ErrorCode::Conflict, "Checkout evidence is being updated.")
                    .with_retryable(true)
                    .with_retry_after_ms(250)
            }
            other => map_error(other),
        })?;
    let status: CheckoutSyncStatus = outcome.job.status;
    let response = WorkerCheckoutSyncResultResponse {
        job_id: outcome.job.job_id.clone(),
        status,
        replayed: outcome.replayed,
        job: outcome.job,
    };
    let response = crate::api::http::json_ok(&response, None)?;
    Ok(replay_header(response, outcome.replayed))
}
