//! Preview serving/recovery HTTP routes (P4-07).

use atrium_contracts::preview::PreviewRebuildRequest;
use atrium_contracts::projects::{ProjectRole, ProjectStatus};
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::json;
use time::Duration;

use crate::AppState;
use crate::api::access::{
    authorize_project, check_pat_project, load_project_access,
    require_project_actor as require_actor,
};
use crate::api::http::{
    archived_error, body_validation_failed, database_error, forbidden_error, json_ok,
    parse_if_match, parse_path_uuid, read_json_body_or_default,
};
use crate::artifacts::{ArtifactService, authorize_brief_blobs};
use crate::auth::{Principal, RateLimitPolicy, RequestContext};
use crate::authz::{AccessPolicy, Capability};
use crate::error::{ApiError, ApiResult, ErrorCode};

use super::rebuild::{request_manual_rebuild, scan_project_recovery};
use super::serving::{
    InspectedArtifact, build_preview_response, describe_artifact, describe_variant,
    inspect_artifact_record, load_variant_preview_context, render_preview_payload,
};

const PREVIEW_SERVE_RATE_MAX: usize = 600;
const PREVIEW_SERVE_RATE_WINDOW_MINUTES: i64 = 1;
const PREVIEW_REBUILD_RATE_MAX: usize = 30;
const PREVIEW_REBUILD_RATE_WINDOW_MINUTES: i64 = 60;

/// Returns the preview router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/design/variants/{variant_id}/preview",
            get(variant_preview_handler),
        )
        .route(
            "/api/v1/design/variants/{variant_id}/preview/descriptor",
            get(variant_descriptor_handler),
        )
        .route(
            "/api/v1/artifacts/{artifact_id}/preview",
            get(artifact_preview_handler),
        )
        .route(
            "/api/v1/artifacts/{artifact_id}/preview/descriptor",
            get(artifact_descriptor_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/variants/{variant_id}/rebuild",
            post(rebuild_variant_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/previews/recovery-scan",
            post(recovery_scan_handler),
        )
        .route("/api/v1/preview/live", get(live_preview_stub_handler))
        .route(
            "/api/v1/preview/live/{session_id}/{signature}",
            get(super::live_proxy::live_preview_proxy_root)
                .head(super::live_proxy::live_preview_proxy_root),
        )
        .route(
            "/api/v1/preview/live/{session_id}/{signature}/{*rest}",
            get(super::live_proxy::live_preview_proxy_path)
                .head(super::live_proxy::live_preview_proxy_path),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn enforce_rate_limit(
    state: &AppState,
    key: &str,
    max: usize,
    window_minutes: i64,
) -> ApiResult<()> {
    let now = state.auth().now();
    let policy = RateLimitPolicy::new(max, Duration::minutes(window_minutes));
    let limiter = state.auth().rate_limiter();
    limiter.check(key, policy, now).map_err(|exceeded| {
        ApiError::new(ErrorCode::RateLimited, "Too many requests. Retry later.")
            .with_retry_after_ms(exceeded.retry_after_ms())
            .with_details(json!({ "retry_after_ms": exceeded.retry_after_ms() }))
    })?;
    limiter.record_failure(key, policy, now);
    Ok(())
}

async fn authorize_preview_variant(
    state: &AppState,
    actor: &crate::api::access::Actor<'_>,
    project_id: uuid::Uuid,
) -> ApiResult<()> {
    authorize_project(
        state,
        actor,
        project_id,
        Capability::DesignRead,
        &["design:read", "artifact:read"],
    )
    .await?;
    Ok(())
}

async fn authorize_preview_artifact(
    state: &AppState,
    actor: &crate::api::access::Actor<'_>,
    project_id: uuid::Uuid,
) -> ApiResult<()> {
    authorize_project(
        state,
        actor,
        project_id,
        Capability::ArtifactRead,
        &["artifact:read", "design:read"],
    )
    .await?;
    Ok(())
}

/// Manager+/owner/admin `design:write` authorization with the standard 404/403/archived order.
async fn authorize_rebuild_manager(
    state: &AppState,
    actor: &crate::api::access::Actor<'_>,
    project_id: uuid::Uuid,
) -> ApiResult<()> {
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    authorize_rebuild_manager_conn(&mut conn, actor, project_id).await
}

pub(super) async fn authorize_rebuild_manager_conn(
    conn: &mut sqlx::PgConnection,
    actor: &crate::api::access::Actor<'_>,
    project_id: uuid::Uuid,
) -> ApiResult<()> {
    let Some((status, role)) = load_project_access(conn, project_id, actor.account_id).await?
    else {
        return Err(ApiError::not_found());
    };
    check_pat_project(actor.principal, project_id, &["design:write"], true)?;
    let allowed_role = AccessPolicy::is_global_admin(actor.global_role)
        || matches!(role, Some(ProjectRole::Manager));
    if !allowed_role {
        return Err(forbidden_error());
    }
    if status == ProjectStatus::Archived {
        return Err(archived_error());
    }
    Ok(())
}

fn with_json_no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn variant_preview_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(variant_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let variant_id = parse_path_uuid(&variant_id_raw)?;
    let Some(ctx) = load_variant_preview_context(state.pool(), variant_id).await? else {
        return Err(ApiError::not_found());
    };
    authorize_preview_variant(&state, &actor, ctx.project_id).await?;
    authorize_brief_blobs(
        &state,
        &actor,
        ctx.project_id,
        ctx.preview_artifact_id.as_slice(),
    )
    .await?;
    enforce_rate_limit(
        &state,
        &format!("preview.serve:{}", actor.account_id),
        PREVIEW_SERVE_RATE_MAX,
        PREVIEW_SERVE_RATE_WINDOW_MINUTES,
    )?;
    let now = state.auth().now();
    let inspected = match ctx.preview_artifact_id {
        Some(artifact_id) => {
            let service =
                ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
            let record = service
                .get_artifact(artifact_id)
                .await?
                .filter(|record| record.project_id == ctx.project_id);
            inspect_artifact_record(state.artifact_store(), record, now)
        }
        None => InspectedArtifact {
            state: atrium_contracts::preview::PreviewArtifactState::Missing,
            record: None,
        },
    };
    let payload = render_preview_payload(state.artifact_store(), &inspected);
    build_preview_response(payload)
}

async fn variant_descriptor_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(variant_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let variant_id = parse_path_uuid(&variant_id_raw)?;
    let Some(ctx) = load_variant_preview_context(state.pool(), variant_id).await? else {
        return Err(ApiError::not_found());
    };
    authorize_preview_variant(&state, &actor, ctx.project_id).await?;
    let ids: Vec<_> = super::serving::variant_artifact_ids(&ctx)
        .into_iter()
        .map(|(_, id)| id)
        .collect();
    authorize_brief_blobs(&state, &actor, ctx.project_id, &ids).await?;
    enforce_rate_limit(
        &state,
        &format!("preview.serve:{}", actor.account_id),
        PREVIEW_SERVE_RATE_MAX,
        PREVIEW_SERVE_RATE_WINDOW_MINUTES,
    )?;
    let config = state.config().preview_config();
    let now = state.auth().now();
    let descriptor = describe_variant(&state, &ctx, &config, now).await?;
    let response = json_ok(&descriptor, None)?;
    Ok(with_json_no_store(response))
}

async fn artifact_preview_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(artifact_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let artifact_id = parse_path_uuid(&artifact_id_raw)?;
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let Some(record) = service.get_artifact(artifact_id).await? else {
        return Err(ApiError::not_found());
    };
    authorize_preview_artifact(&state, &actor, record.project_id).await?;
    authorize_brief_blobs(&state, &actor, record.project_id, &[artifact_id]).await?;
    enforce_rate_limit(
        &state,
        &format!("preview.serve:{}", actor.account_id),
        PREVIEW_SERVE_RATE_MAX,
        PREVIEW_SERVE_RATE_WINDOW_MINUTES,
    )?;
    let now = state.auth().now();
    let inspected = inspect_artifact_record(state.artifact_store(), Some(record), now);
    let payload = render_preview_payload(state.artifact_store(), &inspected);
    build_preview_response(payload)
}

async fn artifact_descriptor_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(artifact_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let artifact_id = parse_path_uuid(&artifact_id_raw)?;
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let Some(record) = service.get_artifact(artifact_id).await? else {
        return Err(ApiError::not_found());
    };
    authorize_preview_artifact(&state, &actor, record.project_id).await?;
    authorize_brief_blobs(&state, &actor, record.project_id, &[artifact_id]).await?;
    enforce_rate_limit(
        &state,
        &format!("preview.serve:{}", actor.account_id),
        PREVIEW_SERVE_RATE_MAX,
        PREVIEW_SERVE_RATE_WINDOW_MINUTES,
    )?;
    let config = state.config().preview_config();
    let now = state.auth().now();
    let descriptor = describe_artifact(&state, &record, &config, now).await?;
    let response = json_ok(&descriptor, None)?;
    Ok(with_json_no_store(response))
}

fn idempotency_key_header(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get("idempotency-key") else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be text.",
        )])
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 300 {
        return Err(body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=300 characters.",
        )]));
    }
    Ok(Some(trimmed.to_owned()))
}

fn with_replay_header(mut response: Response, replayed: bool) -> Response {
    if replayed {
        response.headers_mut().insert(
            header::HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    response
}

async fn rebuild_variant_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id_raw, variant_id_raw)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id_raw)?;
    let variant_id = parse_path_uuid(&variant_id_raw)?;
    authorize_rebuild_manager(&state, &actor, project_id).await?;
    enforce_rate_limit(
        &state,
        &format!("preview.rebuild:{}", actor.account_id),
        PREVIEW_REBUILD_RATE_MAX,
        PREVIEW_REBUILD_RATE_WINDOW_MINUTES,
    )?;
    let if_match = parse_if_match(request.headers())?;
    let idempotency_key = idempotency_key_header(request.headers())?;
    let body: PreviewRebuildRequest = read_json_body_or_default(request).await?;
    let response = request_manual_rebuild(
        &state,
        &actor,
        &context,
        project_id,
        variant_id,
        &body,
        idempotency_key.as_deref(),
        if_match,
    )
    .await?;
    let replayed = response.replayed;
    let response = json_ok(&response, None)?;
    Ok(with_json_no_store(with_replay_header(response, replayed)))
}

async fn recovery_scan_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id_raw)?;
    authorize_rebuild_manager(&state, &actor, project_id).await?;
    enforce_rate_limit(
        &state,
        &format!("preview.rebuild:{}", actor.account_id),
        PREVIEW_REBUILD_RATE_MAX,
        PREVIEW_REBUILD_RATE_WINDOW_MINUTES,
    )?;
    let report = scan_project_recovery(&state, &actor, &context, project_id).await?;
    let response = json_ok(&report, None)?;
    Ok(with_json_no_store(response))
}

async fn live_preview_stub_handler(
    State(state): State<AppState>,
    principal: Principal,
) -> ApiResult<Response> {
    let _actor = require_actor(&principal)?;
    let config = state.config().preview_config();
    if !config.live_preview_available() {
        let reason = if config.live_preview_enabled {
            "live_preview_not_configured"
        } else {
            "live_preview_disabled"
        };
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "Live preview is disabled or not configured.",
        )
        .with_details(json!({
            "reason": reason,
            "enabled": config.live_preview_enabled,
        })));
    }
    Err(ApiError::new(
        ErrorCode::DependencyUnavailable,
        "Live preview host is not available.",
    )
    .with_details(json!({
        "reason": "live_preview_not_configured",
        "enabled": true,
    })))
}
