//! Bounded, read-only project snapshots. Audit and reauthorize separately
//! after expensive reads, before releasing any response bytes.
mod blobs;
mod data;

use axum::{
    Router,
    extract::{Path, Request, State},
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
    routing::get,
};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::MutationCredential;
use crate::api::http::{conflict_error, json_ok, parse_path_uuid};
use crate::audit::{AuditOutcome, AuditRecord};
use crate::auth::{Principal, RateLimitPolicy, RequestContext};
use crate::error::{ApiError, ApiResult, ErrorCode};

static SLOTS: Semaphore = Semaphore::const_new(3);

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ops/exports/projects/{project_id}", get(project))
        .route(
            "/api/v1/ops/exports/projects/{project_id}/artifacts/{artifact_id}",
            get(artifact),
        )
}

#[allow(clippy::needless_pass_by_value)] // map_err adapter
fn database(error: sqlx::Error) -> ApiError {
    crate::api::http::database_error(&error)
}
fn limit() -> ApiError {
    ApiError::new(
        ErrorCode::PayloadTooLarge,
        "Project exceeds portable export limits.",
    )
}

async fn project(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    respond(
        &state,
        &principal,
        &context,
        parse_path_uuid(&id)?,
        None,
        request,
    )
    .await
}

async fn artifact(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((id, blob)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    respond(
        &state,
        &principal,
        &context,
        parse_path_uuid(&id)?,
        Some(parse_path_uuid(&blob)?),
        request,
    )
    .await
}

async fn respond(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    project: Uuid,
    id: Option<Uuid>,
    request: Request,
) -> ApiResult<Response> {
    if request.uri().query().is_some() {
        return Err(ApiError::malformed_request());
    }
    let (action, kind, target, max) = match id {
        Some(blob) => ("migration.export_artifact", "artifact", blob, 2048),
        None => ("migration.export_project", "project", project, 12),
    };
    let (actor, credential) =
        super::authorize(state, principal, context, request.headers(), action).await?;
    let key = format!("{action}:{}", actor.account_id);
    let policy = RateLimitPolicy::new(max, time::Duration::minutes(1));
    let limiter = state.auth().rate_limiter();
    let now = state.auth().now();
    limiter.check(&key, policy, now).map_err(|e| {
        ApiError::new(ErrorCode::RateLimited, "Export rate limit reached.")
            .with_retry_after_ms(e.retry_after_ms())
    })?;
    limiter.record_failure(&key, policy, now);
    let _slot = SLOTS
        .try_acquire()
        .map_err(|_| ApiError::dependency_unavailable())?;
    let record = AuditRecord::custom(actor.audit_actor(), action)
        .with_target_ref(kind, target)
        .with_request_id(context.request_id);
    let result = prepare(
        state,
        project,
        id,
        &credential,
        record.clone().with_project_id(project),
    )
    .await;
    if result.is_err() {
        state
            .auth()
            .record_audit(&record.with_outcome(AuditOutcome::Failure))
            .await?;
    }
    result
}

async fn prepare(
    state: &AppState,
    project: Uuid,
    id: Option<Uuid>,
    credential: &MutationCredential<'_>,
    record: AuditRecord,
) -> ApiResult<Response> {
    let mut tx = state.pool().begin().await.map_err(database)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let now = state.auth().now();
    let export = if id.is_none() {
        Some(data::snapshot(&mut tx, project, now).await?)
    } else {
        None
    };
    let sources = blobs::sources(&mut tx, project, now, id, false).await?;
    tx.commit().await.map_err(database)?;

    let mut budget = 512 * 1024 * 1024;
    let mut response = if let Some(mut export) = export {
        for source in &sources {
            if let Some((entry, _)) = source.verified(state, &mut budget).await? {
                export.manifest.artifacts.push(entry);
            }
        }
        let count = export.manifest.artifacts.len() as u64;
        export.manifest.counts.insert("artifacts".into(), count);
        let omitted = export.manifest.counts["artifact_refs"]
            .checked_sub(count)
            .ok_or_else(ApiError::internal_error)?;
        export
            .manifest
            .exclusions
            .push(format!("{omitted} artifact references have metadata only."));
        json_ok(&export, None)?
    } else {
        let (_, bytes) = sources
            .first()
            .ok_or_else(ApiError::not_found)?
            .verified(state, &mut budget)
            .await?
            .ok_or_else(ApiError::not_found)?;
        (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CONTENT_DISPOSITION, "attachment"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            bytes,
        )
            .into_response()
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    let mut audit = state.pool().begin().await.map_err(database)?;
    sqlx::query("SELECT id FROM projects WHERE id=$1 AND deleted_at IS NULL FOR SHARE NOWAIT")
        .bind(project)
        .fetch_optional(&mut *audit)
        .await
        .map_err(database)?
        .ok_or_else(ApiError::not_found)?;
    state.auth().record_audit_in_tx(&mut audit, &record).await?;
    if blobs::sources(&mut audit, project, state.auth().now(), id, true).await? != sources {
        return Err(conflict_error("Project artifacts changed during export."));
    }
    let checked = credential.check_global(state, &mut audit).await?;
    if !sources.iter().all(|s| s.live(checked)) {
        return Err(ApiError::not_found());
    }
    audit.commit().await.map_err(database)?;
    Ok(response)
}
