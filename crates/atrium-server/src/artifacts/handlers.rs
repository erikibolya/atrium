//! Artifact upload/download/metadata/list/delete/restore/retention and worker upload HTTP routes.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;

use atrium_contracts::artifacts::ArtifactView;
use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, Multipart, Path, Request, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use serde_json::{Value, json};
use sqlx::{FromRow, PgPool, Row};
use time::OffsetDateTime;
use tokio::sync::mpsc;
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    Actor, MutationCredential, authorize_project, load_run_authorized, lock_and_authorize_project,
    require_actor,
};
use crate::api::http::{
    body_validation_failed, check_expected_revision, database_error, datetime_from_timestamp,
    json_ok, json_response, parse_if_match, parse_path_uuid, parse_query_pairs, parse_query_u32,
    parse_query_uuid, payload_too_large_error, query_validation_failed, read_json_body,
    reject_unknown_query, single_query_value,
};
use crate::artifacts::model::{
    ARTIFACT_COLUMNS, ArtifactActor, ArtifactListFilter, ArtifactMetadataView, ArtifactRecord,
    IngestInput, WorkerIngestInput, map_artifact_row,
};
use crate::artifacts::service::{
    ARTIFACT_LIST_DEFAULT_LIMIT, ARTIFACT_LIST_MAX_LIMIT, ArtifactService, DERIVATION_ORIGIN,
    DerivedFiles, Mutation, PendingBlob, lock_artifact_in_tx, parse_kind_field, require_unexpired,
    validate_links_in_tx,
};
use crate::artifacts::storage::{
    ArtifactStoreError, StagedUpload, ascii_filename_fallback, detect_upload_mime,
    encode_content_disposition_filename, validate_filename, validate_kind,
};
use crate::audit::{AuditAction, AuditOutcome, AuditRecord};
use crate::auth::{Principal, RateLimitPolicy, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::principal_has_any_scope;

const MAX_SMALL_FIELD_BYTES: usize = 1024;
const MAX_KIND_FIELD_BYTES: usize = 256;
const ARTIFACT_UPLOAD_WINDOW_MINUTES: i64 = 15;
const ARTIFACT_UPLOAD_MAX: usize = 120;
const ARTIFACT_REJECTION_MAX: usize = 30;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

/// Returns the artifacts router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/runs/{run_id}/artifacts", post(upload_run_artifact))
        .route(
            "/api/v1/projects/{project_id}/artifacts",
            get(list_project_artifacts).post(upload_project_artifact),
        )
        .route(
            "/api/v1/artifacts/{artifact_id}",
            get(download_artifact).delete(mutate_artifact),
        )
        .route(
            "/api/v1/artifacts/{artifact_id}/metadata",
            get(get_artifact_metadata),
        )
        .route(
            "/api/v1/artifacts/{artifact_id}/restore",
            post(mutate_artifact),
        )
        .route(
            "/api/v1/artifacts/{artifact_id}/retention",
            put(mutate_artifact),
        )
        .route("/api/v1/worker/artifacts", post(upload_worker_artifact))
        .route(
            "/api/v1/worker/artifacts/{artifact_id}",
            get(download_worker_attachment),
        )
}

struct ParsedUpload {
    staged: StagedUpload,
    filename: Option<String>,
    fields: HashMap<String, String>,
}

fn artifact_actor(actor: &Actor<'_>) -> ArtifactActor {
    ArtifactActor::User {
        account_id: actor.account_id,
        token_id: actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
    }
}

fn storage_error(error: &ArtifactStoreError) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "artifact storage operation failed"
    );
    ApiError::new(
        ErrorCode::DependencyUnavailable,
        "Artifact storage is temporarily unavailable.",
    )
    .with_retry_after_ms(1_000)
}

fn multipart_error() -> ApiError {
    ApiError::new(ErrorCode::MalformedRequest, "Malformed multipart request.")
}

fn validation_issue(path: &str, code: &str, message: &str) -> ApiError {
    body_validation_failed(vec![ValidationIssue::body(path, code, message)])
}

fn body_uuid(raw: &str, path: &str) -> ApiResult<Uuid> {
    let trimmed = raw.trim();
    if trimmed.len() != 36 || trimmed != trimmed.to_ascii_lowercase() {
        return Err(validation_issue(
            path,
            "invalid_format",
            "Must be a canonical UUID.",
        ));
    }
    Uuid::parse_str(trimmed)
        .map_err(|_| validation_issue(path, "invalid_format", "Must be a canonical UUID."))
}

fn filename_issue(message: &str) -> ApiError {
    validation_issue("/file", "invalid_format", message)
}

fn upload_policy() -> RateLimitPolicy {
    RateLimitPolicy::new(
        ARTIFACT_UPLOAD_MAX,
        time::Duration::minutes(ARTIFACT_UPLOAD_WINDOW_MINUTES),
    )
}

fn rejection_policy() -> RateLimitPolicy {
    RateLimitPolicy::new(
        ARTIFACT_REJECTION_MAX,
        time::Duration::minutes(ARTIFACT_UPLOAD_WINDOW_MINUTES),
    )
}

fn rate_limited_error(exceeded: &crate::auth::RateLimitExceeded) -> ApiError {
    ApiError::new(ErrorCode::RateLimited, "Too many requests. Retry later.")
        .with_retry_after_ms(exceeded.retry_after_ms())
}

async fn record_rate_limit_audit(
    state: &AppState,
    actor: ArtifactActor,
    context: &RequestContext,
    retry_after_ms: u64,
) {
    let record = AuditRecord::new(actor.audit_actor(), AuditAction::AuthRateLimited)
        .with_outcome(AuditOutcome::Denied)
        .with_request_id(context.request_id)
        .with_metadata(json!({
            "scope": "artifact.upload",
            "retry_after_ms": retry_after_ms,
        }));
    if let Err(error) = state.auth().audit().record(&record).await {
        tracing::error!(
            error = %crate::audit::redact_log_message(&error.to_string()),
            "failed to record artifact upload rate limit audit"
        );
    }
}

async fn enforce_upload_rate_limit(
    state: &AppState,
    actor: ArtifactActor,
    context: &RequestContext,
) -> ApiResult<()> {
    let key = match actor {
        ArtifactActor::User { account_id, .. } => format!("account:{account_id}"),
        ArtifactActor::Worker { worker_id, .. } => format!("worker:{worker_id}"),
        ArtifactActor::System => "system".to_owned(),
    };
    let now = state.auth().now();
    let limiter = state.auth().rate_limiter();
    if let Err(exceeded) = limiter.check(&format!("artifact.upload:{key}"), upload_policy(), now) {
        let retry_after_ms = exceeded.retry_after_ms();
        record_rate_limit_audit(state, actor, context, retry_after_ms).await;
        return Err(rate_limited_error(&exceeded));
    }
    if let Err(exceeded) =
        limiter.check(&format!("artifact.rejected:{key}"), rejection_policy(), now)
    {
        let retry_after_ms = exceeded.retry_after_ms();
        record_rate_limit_audit(state, actor, context, retry_after_ms).await;
        return Err(rate_limited_error(&exceeded));
    }
    limiter.record_failure(&format!("artifact.upload:{key}"), upload_policy(), now);
    Ok(())
}

async fn record_upload_rejection(
    state: &AppState,
    actor: ArtifactActor,
    project_id: Option<Uuid>,
    context: &RequestContext,
    error: &ApiError,
) {
    if !error.status().is_client_error() {
        return;
    }
    let key = match actor {
        ArtifactActor::User { account_id, .. } => format!("account:{account_id}"),
        ArtifactActor::Worker { worker_id, .. } => format!("worker:{worker_id}"),
        ArtifactActor::System => "system".to_owned(),
    };
    let now = state.auth().now();
    state.auth().rate_limiter().record_failure(
        &format!("artifact.rejected:{key}"),
        rejection_policy(),
        now,
    );
    let mut record = AuditRecord::custom(actor.audit_actor(), "artifact.upload_rejected")
        .with_outcome(AuditOutcome::Denied)
        .with_request_id(context.request_id)
        .with_metadata(json!({
            "reason": error.code().as_str(),
            "status": error.status().as_u16(),
        }));
    if let Some(project_id) = project_id {
        record = record.with_project_id(project_id);
    }
    if let Err(audit_error) = state.auth().audit().record(&record).await {
        tracing::error!(
            error = %crate::audit::redact_log_message(&audit_error.to_string()),
            "failed to record artifact upload rejection audit"
        );
    }
}

fn create_staged(state: &AppState) -> ApiResult<StagedUpload> {
    state
        .artifact_store()
        .stage_upload()
        .map_err(|error| storage_error(&error))
}

fn check_content_length(state: &AppState, request: &Request) -> ApiResult<()> {
    let config = state.artifact_store().config();
    let max_body = config.request_body_cap(config.max_bytes);
    if let Some(length) = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        && length > max_body
    {
        return Err(payload_too_large_error(config.max_bytes));
    }
    Ok(())
}

fn append_file_chunk(
    state: &AppState,
    staged: &mut StagedUpload,
    cap_hint: &mut Option<u64>,
    chunk: &[u8],
) -> ApiResult<()> {
    let config = state.artifact_store().config();
    if cap_hint.is_none() {
        let probe = &chunk[..chunk.len().min(STREAM_CHUNK_BYTES)];
        if let Some(mime) = detect_upload_mime(probe) {
            *cap_hint = Some(config.effective_max_bytes(mime));
        }
    }
    let limit = cap_hint.unwrap_or(config.max_bytes);
    let next = staged
        .size_bytes()
        .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
    if next > limit {
        return Err(payload_too_large_error(limit));
    }
    staged.append(chunk).map_err(|error| storage_error(&error))
}

#[allow(clippy::too_many_lines)]
async fn parse_multipart_upload(
    state: &AppState,
    request: Request,
    extra_fields: &[&str],
) -> ApiResult<ParsedUpload> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !content_type.starts_with("multipart/form-data") {
        return Err(ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Content-Type must be multipart/form-data.",
        ));
    }
    check_content_length(state, &request)?;
    let mut multipart = Multipart::from_request(request, state)
        .await
        .map_err(|_| multipart_error())?;
    let mut staged = create_staged(state)?;
    let mut filename: Option<String> = None;
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut cap_hint: Option<u64> = None;
    let mut saw_file = false;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| multipart_error())?
    {
        let Some(name) = field.name().map(str::to_owned) else {
            return Err(multipart_error());
        };
        if name == "file" {
            if saw_file {
                return Err(validation_issue(
                    "/file",
                    "duplicate",
                    "Only one file part is allowed.",
                ));
            }
            saw_file = true;
            filename = field.file_name().map(str::to_owned);
            while let Some(chunk) = field.chunk().await.map_err(|_| {
                let config = state.artifact_store().config();
                payload_too_large_error(config.max_bytes)
            })? {
                append_file_chunk(state, &mut staged, &mut cap_hint, &chunk)?;
            }
            continue;
        }
        if name == "kind" || extra_fields.contains(&name.as_str()) {
            if fields.contains_key(&name) {
                return Err(validation_issue(
                    &format!("/{name}"),
                    "duplicate",
                    "Only one form field is allowed.",
                ));
            }
            let max_bytes = if name == "kind" {
                MAX_KIND_FIELD_BYTES
            } else {
                MAX_SMALL_FIELD_BYTES
            };
            let mut data = Vec::new();
            while let Some(chunk) = field.chunk().await.map_err(|_| multipart_error())? {
                if data.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(validation_issue(
                        &format!("/{name}"),
                        "too_long",
                        "Form field is too long.",
                    ));
                }
                data.extend_from_slice(&chunk);
            }
            let text = String::from_utf8(data).map_err(|_| {
                validation_issue(
                    &format!("/{name}"),
                    "invalid_format",
                    "Form field must be UTF-8.",
                )
            })?;
            fields.insert(name, text);
            continue;
        }
        return Err(validation_issue(
            &format!("/{name}"),
            "unknown_field",
            "Unknown multipart form field.",
        ));
    }
    if !saw_file {
        return Err(validation_issue(
            "/file",
            "required",
            "A file part is required.",
        ));
    }
    Ok(ParsedUpload {
        staged,
        filename,
        fields,
    })
}

async fn parse_raw_upload(state: &AppState, request: Request) -> ApiResult<ParsedUpload> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !content_type.starts_with("application/octet-stream") {
        return Err(ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Content-Type must be multipart/form-data or application/octet-stream.",
        ));
    }
    check_content_length(state, &request)?;
    let filename = request
        .headers()
        .get(HeaderName::from_static("x-artifact-filename"))
        .map(|value| {
            value
                .to_str()
                .map(str::to_owned)
                .map_err(|_| filename_issue("File name must be valid UTF-8."))
        })
        .transpose()?;
    let kind = request
        .headers()
        .get(HeaderName::from_static("x-artifact-kind"))
        .map(|value| {
            value
                .to_str()
                .map(str::to_owned)
                .map_err(|_| validation_issue("/kind", "invalid_format", "Kind must be UTF-8."))
        })
        .transpose()?;
    let mut staged = create_staged(state)?;
    let mut cap_hint: Option<u64> = None;
    let mut stream = request.into_body().into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| multipart_error())?;
        append_file_chunk(state, &mut staged, &mut cap_hint, &chunk)?;
    }
    let mut fields = HashMap::new();
    if let Some(kind) = kind {
        fields.insert("kind".to_owned(), kind);
    }
    Ok(ParsedUpload {
        staged,
        filename,
        fields,
    })
}

fn parse_kind_from_fields(fields: &HashMap<String, String>) -> ApiResult<Option<String>> {
    parse_kind_field(fields.get("kind").map(String::as_str))
}

fn parse_retention_field(raw: Option<&String>) -> ApiResult<Option<OffsetDateTime>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let timestamp = Timestamp::parse(trimmed).map_err(|_| {
        validation_issue(
            "/retention_until",
            "invalid_format",
            "Must be an RFC 3339 UTC timestamp.",
        )
    })?;
    datetime_from_timestamp(timestamp).map(Some)
}

async fn publish_user_upload(
    state: &AppState,
    actor: &Actor<'_>,
    credential: &MutationCredential<'_>,
    context: &RequestContext,
    staged: StagedUpload,
    input: IngestInput,
) -> ApiResult<ArtifactMetadataView> {
    let project = input.project_id;
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    lock_and_authorize_project(
        tx.as_mut(),
        actor,
        project,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
    let (view, blob) = service
        .stage_user_in_tx(
            &mut tx,
            staged,
            input,
            state.auth().now(),
            Some(context),
            actor.allowed_team_ids().as_deref(),
        )
        .await?;
    let end = view
        .retention_until
        .map(datetime_from_timestamp)
        .transpose()?;
    let checked = credential
        .check(state, tx.as_mut(), project, Capability::ArtifactWrite)
        .await?;
    require_unexpired(end, checked)?;
    let published = PendingBlob::publish_all(service.store(), vec![blob])?;
    let checked = credential
        .check(state, tx.as_mut(), project, Capability::ArtifactWrite)
        .await?;
    require_unexpired(end, checked)?;
    published.before_commit();
    tx.commit().await.map_err(|e| database_error(&e))?;
    Ok(view)
}

async fn upload_run_artifact(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(run_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id_raw)?;
    let access = load_run_authorized(
        &state,
        &actor,
        run_id,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
    let artifact_actor = artifact_actor(&actor);
    enforce_upload_rate_limit(&state, artifact_actor, &context).await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let result = async {
        let parsed = parse_multipart_upload(&state, request, &[]).await?;
        let filename = validate_filename(parsed.filename.as_deref()).map_err(filename_issue)?;
        let kind = parse_kind_from_fields(&parsed.fields)?;
        let input = IngestInput {
            project_id: access.task.project_id,
            task_id: Some(access.task.id),
            run_id: Some(run_id),
            filename,
            kind,
            source: "run".to_owned(),
            retention_until: None,
            actor: artifact_actor,
        };
        let view = publish_user_upload(&state, &actor, &credential, &context, parsed.staged, input)
            .await?;
        json_ok(&view, Some(view.revision))
    }
    .await;
    if let Err(error) = &result {
        record_upload_rejection(
            &state,
            artifact_actor,
            Some(access.task.project_id),
            &context,
            error,
        )
        .await;
    }
    result
}

#[allow(clippy::too_many_lines)]
async fn upload_project_artifact(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id_raw)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
    let artifact_actor = artifact_actor(&actor);
    enforce_upload_rate_limit(&state, artifact_actor, &context).await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let result = async {
        let content_type = request
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let parsed = if content_type.starts_with("application/octet-stream") {
            parse_raw_upload(&state, request).await?
        } else {
            parse_multipart_upload(&state, request, &["task_id", "run_id", "retention_until"])
                .await?
        };
        let filename = validate_filename(parsed.filename.as_deref()).map_err(filename_issue)?;
        let kind = parse_kind_from_fields(&parsed.fields)?;
        let task_id = parsed
            .fields
            .get("task_id")
            .map(|raw| body_uuid(raw, "/task_id"))
            .transpose()?;
        let run_id = parsed
            .fields
            .get("run_id")
            .map(|raw| body_uuid(raw, "/run_id"))
            .transpose()?;
        check_artifact_team(state.pool(), &principal, task_id).await?;
        let retention_until = parse_retention_field(parsed.fields.get("retention_until"))?;
        let input = IngestInput {
            project_id,
            task_id,
            run_id,
            filename,
            kind,
            source: "upload".to_owned(),
            retention_until,
            actor: artifact_actor,
        };
        let view = publish_user_upload(&state, &actor, &credential, &context, parsed.staged, input)
            .await?;
        json_response(StatusCode::CREATED, &view, Some(view.revision))
    }
    .await;
    if let Err(error) = &result {
        record_upload_rejection(&state, artifact_actor, Some(project_id), &context, error).await;
    }
    result
}

#[allow(clippy::too_many_lines)]
async fn upload_worker_artifact(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    if principal.kind != PrincipalKind::AgentToken {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Worker routes require an agent token.",
        ));
    }
    if !principal_has_any_scope(&principal, &["worker:execute", "worker:result"]) {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Token lacks the required scope.",
        ));
    }
    let Some(worker_id) = principal.worker_id else {
        return Err(ApiError::not_found());
    };
    let worker_uuid = worker_id.as_uuid();
    let agent_token_id = principal
        .agent_token_id
        .map(atrium_contracts::ids::AgentTokenId::as_uuid);
    let artifact_actor = ArtifactActor::Worker {
        worker_id: worker_uuid,
        agent_token_id,
    };
    let credential =
        crate::worker_api::http::worker_credential(&state, &principal, request.headers())?;
    enforce_upload_rate_limit(&state, artifact_actor, &context).await?;
    let mut known_project = None;
    let result = async {
        let parsed =
            parse_multipart_upload(&state, request, &["command_id", "lease_id", "lease_token"])
                .await?;
        let command_raw = parsed.fields.get("command_id").ok_or_else(|| {
            validation_issue("/command_id", "required", "command_id is required.")
        })?;
        let lease_raw = parsed
            .fields
            .get("lease_id")
            .ok_or_else(|| validation_issue("/lease_id", "required", "lease_id is required."))?;
        let lease_token = parsed
            .fields
            .get("lease_token")
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty() && value.len() <= 512)
            .ok_or_else(|| {
                validation_issue(
                    "/lease_token",
                    "required",
                    "A non-empty lease_token is required.",
                )
            })?;
        let command_id = body_uuid(command_raw, "/command_id")?;
        let lease_id = body_uuid(lease_raw, "/lease_id")?;
        let command_project: Option<(Uuid, String)> =
            sqlx::query_as("SELECT project_id, kind FROM worker_commands WHERE id = $1")
                .bind(command_id)
                .fetch_optional(state.pool())
                .await
                .map_err(|error| database_error(&error))?;
        let Some((command_project, kind)) = command_project else {
            return Err(ApiError::new(
                ErrorCode::LeaseLost,
                "Lease is no longer active.",
            ));
        };
        // The only write a private discussion lease authorizes is its fenced result.
        if kind == "capture.chat" {
            return Err(ApiError::not_found());
        }
        known_project = Some(command_project);
        if !principal
            .project_ids
            .iter()
            .any(|project| project.as_uuid() == command_project)
        {
            return Err(ApiError::not_found());
        }
        crate::worker_api::http::check_command_teams(state.pool(), &principal, command_id).await?;
        let filename = validate_filename(parsed.filename.as_deref()).map_err(filename_issue)?;
        let kind = parse_kind_from_fields(&parsed.fields)?;
        let input = WorkerIngestInput {
            command_id,
            lease_id,
            lease_token,
            worker_id: worker_uuid,
            agent_token_id,
            filename,
            kind,
        };
        let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
        let now = state.auth().now();
        let view = service
            .ingest_worker(parsed.staged, input, now, Some(&context), Some(&credential))
            .await?;
        json_response(StatusCode::CREATED, &view, Some(view.revision))
    }
    .await;
    if let Err(error) = &result {
        record_upload_rejection(&state, artifact_actor, known_project, &context, error).await;
    }
    result
}

/// Downloads one intake attachment linked to a task visible to the bound worker token.
///
/// Only agent tokens with `worker:execute`/`worker:result` scopes and a project allowlist
/// covering the artifact project may call this route. Only `intake_attachment` artifacts are
/// exposed through the worker path.
async fn download_worker_attachment(
    State(state): State<AppState>,
    principal: Principal,
    Path(artifact_id_raw): Path<String>,
) -> ApiResult<Response> {
    if principal.kind != PrincipalKind::AgentToken {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Worker routes require an agent token.",
        ));
    }
    if !principal_has_any_scope(&principal, &["worker:execute", "worker:result"]) {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Token lacks the required scope.",
        ));
    }
    let artifact_id = parse_path_uuid(&artifact_id_raw)?;
    let Some(record) = load_artifact_record(state.pool(), artifact_id).await? else {
        return Err(ApiError::not_found());
    };
    if record.source == "visual"
        || record.kind.as_deref() != Some("intake_attachment")
        || !principal
            .project_ids
            .iter()
            .any(|project_id| project_id.as_uuid() == record.project_id)
    {
        return Err(ApiError::not_found());
    }
    check_artifact_team(state.pool(), &principal, record.task_id).await?;
    let now = state.auth().now();
    if record.is_deleted() || record.is_retention_expired(now) {
        return Err(ApiError::not_found());
    }
    let store = state.artifact_store();
    store
        .verify_blob(&record.storage_key, &record.sha256, Some(record.size_bytes))
        .map_err(|error| storage_error(&error))?;
    let path = store
        .open_blob_path(&record.storage_key)
        .map_err(|error| storage_error(&error))?;
    let bytes = tokio::fs::read(&path).await.map_err(|error| {
        tracing::error!(
            error = %crate::audit::redact_log_message(&error.to_string()),
            "worker attachment read failed"
        );
        ApiError::internal_error()
    })?;
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

async fn check_artifact_team(
    pool: &PgPool,
    principal: &Principal,
    task_id: Option<Uuid>,
) -> ApiResult<()> {
    if principal.team_ids.is_empty() {
        return Ok(());
    }
    let team: Option<Uuid> =
        sqlx::query_scalar("SELECT team_id FROM tasks WHERE id=$1 AND deleted_at IS NULL")
            .bind(task_id)
            .fetch_optional(pool)
            .await
            .map_err(|error| database_error(&error))?
            .flatten();
    if !principal.allows_team(team) {
        return Err(ApiError::not_found());
    }
    Ok(())
}

async fn load_artifact_record(
    pool: &PgPool,
    artifact_id: Uuid,
) -> ApiResult<Option<ArtifactRecord>> {
    let sql = format!("SELECT {ARTIFACT_COLUMNS} FROM artifacts WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(artifact_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_artifact_row).transpose()
}

/// Shared by downloads, metadata, previews and variant references. A Design
/// credential alone cannot read a capture. Brief protection also covers the
/// preview's original content, even when re-uploaded under another id.
pub(crate) async fn authorize_brief_blobs(
    state: &AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    ids: &[Uuid],
) -> ApiResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "SELECT id,project_id,source,storage_key,sha256,size_bytes,origin.*,{} AS protected FROM artifacts {DERIVATION_ORIGIN}
         WHERE (project_id=$1 OR source='visual') AND id=ANY($2)",
        super::service::BRIEF_BLOB
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(ids)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let mut protected = false;
    let mut previews = Vec::new();
    for row in &rows {
        protected |= row
            .try_get::<bool, _>("protected")
            .map_err(|e| database_error(&e))?;
        if row
            .try_get::<&str, _>("source")
            .map_err(|e| database_error(&e))?
            == "visual"
        {
            let files = DerivedFiles::from_row(row).map_err(|e| database_error(&e))?;
            if files.project_id != project_id {
                return Err(ApiError::not_found());
            }
            previews.push(files);
        }
    }
    if protected {
        authorize_project(
            state,
            actor,
            project_id,
            Capability::TaskRead,
            crate::brief::READ_SCOPES,
        )
        .await?;
    }
    if protected || !previews.is_empty() {
        authorize_project(
            state,
            actor,
            project_id,
            Capability::ArtifactRead,
            &["artifact:read"],
        )
        .await?;
    }
    // Bound a multi-reference descriptor independently of variant metadata size.
    if previews.len() > 8 {
        return Err(ApiError::not_found());
    }
    for files in previews {
        if !files
            .verify(state.artifact_store(), state.auth().now())
            .await
        {
            return Err(ApiError::not_found());
        }
    }
    Ok(())
}

async fn list_project_artifacts(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id_raw)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ArtifactRead,
        &["artifact:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(
        &params,
        &[
            "limit",
            "cursor",
            "run_id",
            "task_id",
            "kind",
            "include_deleted",
        ],
    )?;
    let limit = parse_query_u32(&params, "limit")?;
    if let Some(limit) = limit
        && (limit == 0 || limit > ARTIFACT_LIST_MAX_LIMIT)
    {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let run_id = parse_query_uuid(&params, "run_id")?;
    let task_id = parse_query_uuid(&params, "task_id")?;
    check_artifact_team(state.pool(), &principal, task_id).await?;
    let kind = match single_query_value(&params, "kind")? {
        None => None,
        Some(raw) => Some(validate_kind(raw).map_err(|_| {
            crate::api::http::invalid_query_value("kind", "Invalid artifact kind.")
        })?),
    };
    let include_deleted = match single_query_value(&params, "include_deleted")? {
        Some("true") => true,
        None | Some("false") => false,
        Some(_) => {
            return Err(crate::api::http::invalid_query_value(
                "include_deleted",
                "Must be true or false.",
            ));
        }
    };
    let include_brief_images = match authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        crate::brief::READ_SCOPES,
    )
    .await
    {
        Ok(_) => true,
        Err(e)
            if matches!(
                e.code(),
                ErrorCode::Forbidden | ErrorCode::InsufficientScope
            ) =>
        {
            false
        }
        Err(e) => return Err(e),
    };
    let filter = ArtifactListFilter {
        run_id,
        task_id,
        kind,
        include_deleted,
        include_brief_images,
    };
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let page = service
        .list_for_project(
            project_id,
            &filter,
            cursor.as_deref(),
            Some(limit.unwrap_or(ARTIFACT_LIST_DEFAULT_LIMIT)),
        )
        .await?;
    json_ok(&page, None)
}

async fn get_artifact_metadata(
    State(state): State<AppState>,
    principal: Principal,
    Path(artifact_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let artifact_id = parse_path_uuid(&artifact_id_raw)?;
    let Some(record) = load_artifact_record(state.pool(), artifact_id).await? else {
        return Err(ApiError::not_found());
    };
    check_artifact_team(state.pool(), &principal, record.task_id).await?;
    if record.is_purged() {
        return Err(ApiError::not_found());
    }
    authorize_project(
        &state,
        &actor,
        record.project_id,
        Capability::ArtifactRead,
        &["artifact:read"],
    )
    .await?;
    authorize_brief_blobs(&state, &actor, record.project_id, &[artifact_id]).await?;
    let view = record.metadata_view()?;
    json_ok(&view, Some(view.revision))
}

async fn download_artifact(
    State(state): State<AppState>,
    principal: Principal,
    Path(artifact_id_raw): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let artifact_id = parse_path_uuid(&artifact_id_raw)?;
    let Some(record) = load_artifact_record(state.pool(), artifact_id).await? else {
        return Err(ApiError::not_found());
    };
    check_artifact_team(state.pool(), &principal, record.task_id).await?;
    let now = state.auth().now();
    if record.is_deleted() || record.is_retention_expired(now) {
        return Err(ApiError::not_found());
    }
    authorize_project(
        &state,
        &actor,
        record.project_id,
        Capability::ArtifactRead,
        &["artifact:read"],
    )
    .await?;
    authorize_brief_blobs(&state, &actor, record.project_id, &[artifact_id]).await?;
    let store = state.artifact_store();
    store
        .verify_blob(&record.storage_key, &record.sha256, Some(record.size_bytes))
        .map_err(|error| storage_error(&error))?;
    let path = store
        .open_blob_path(&record.storage_key)
        .map_err(|error| storage_error(&error))?;
    let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(4);
    tokio::task::spawn_blocking(move || {
        let mut file = match File::open(&path) {
            Ok(file) => file,
            Err(error) => {
                let _ = tx.blocking_send(Err(error));
                return;
            }
        };
        let mut buffer = vec![0_u8; STREAM_CHUNK_BYTES];
        loop {
            match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    let chunk = Bytes::copy_from_slice(&buffer[..read]);
                    if tx.blocking_send(Ok(chunk)).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = tx.blocking_send(Err(error));
                    break;
                }
            }
        }
    });
    let content_disposition = format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_filename_fallback(&record.filename),
        encode_content_disposition_filename(&record.filename)
    );
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, record.mime.as_str())
        .header(header::CONTENT_DISPOSITION, content_disposition)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        )
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; sandbox",
        )
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .map_err(|_| ApiError::internal_error())?;
    if let Ok(length) = HeaderValue::from_str(&record.size_bytes.to_string()) {
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, length);
    }
    if let Ok(etag) = HeaderValue::from_str(&format!("\"{}\"", record.sha256)) {
        response.headers_mut().insert(header::ETAG, etag);
    }
    Ok(response.into_response())
}

async fn mutate_artifact(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(artifact_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let artifact_id = parse_path_uuid(&artifact_id_raw)?;
    let Some(record) = load_artifact_record(state.pool(), artifact_id).await? else {
        return Err(ApiError::not_found());
    };
    check_artifact_team(state.pool(), &principal, record.task_id).await?;
    authorize_project(
        &state,
        &actor,
        record.project_id,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let revision = parse_if_match(request.headers())?;
    let change = match *request.method() {
        Method::DELETE => Mutation::Delete,
        Method::POST => Mutation::Restore,
        Method::PUT => Mutation::Retention(read_retention(request).await?),
        _ => return Err(ApiError::not_found()),
    };
    let project = record.project_id;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
    validate_links_in_tx(
        &mut tx,
        project,
        record.task_id,
        record.run_id,
        actor.allowed_team_ids().as_deref(),
    )
    .await?;
    let current = lock_artifact_in_tx(&mut tx, artifact_id)
        .await?
        .filter(|file| {
            file.project_id == project
                && file.task_id == record.task_id
                && file.run_id == record.run_id
        })
        .ok_or_else(ApiError::not_found)?;
    check_expected_revision(
        None,
        revision,
        u64::try_from(current.revision).map_err(|_| ApiError::internal_error())?,
    )?;
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let view = service
        .mutate_locked(
            &mut tx,
            &current,
            change,
            artifact_actor(&actor),
            state.auth().now(),
            Some(&context),
        )
        .await?;
    let checked = credential
        .check(&state, tx.as_mut(), project, Capability::ArtifactWrite)
        .await?;
    if matches!(change, Mutation::Restore) {
        require_unexpired(current.retention_until, checked)?;
    }
    tx.commit().await.map_err(|e| database_error(&e))?;
    json_ok(&view, Some(view.revision))
}

async fn read_retention(request: Request) -> ApiResult<Option<OffsetDateTime>> {
    let body: Value = read_json_body(request).await?;
    let object = body.as_object().ok_or_else(|| {
        validation_issue("", "invalid_body", "Request body must be a JSON object.")
    })?;
    if object.keys().any(|key| key != "retention_until") || !object.contains_key("retention_until")
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/retention_until",
            "required",
            "retention_until is required and other fields are not allowed.",
        )]));
    }
    let retention_until = match &object["retention_until"] {
        Value::Null => None,
        Value::String(raw) => {
            let timestamp = Timestamp::parse(raw).map_err(|_| {
                validation_issue(
                    "/retention_until",
                    "invalid_format",
                    "Must be an RFC 3339 UTC timestamp or null.",
                )
            })?;
            Some(datetime_from_timestamp(timestamp)?)
        }
        _ => {
            return Err(validation_issue(
                "/retention_until",
                "invalid_format",
                "Must be an RFC 3339 UTC timestamp or null.",
            ));
        }
    };
    Ok(retention_until)
}

/// Lists non-deleted artifact metadata for one run (newest first, bounded to 100 rows).
///
/// Used by the P2-07 run detail/evidence routes and MCP run reads.
///
/// # Errors
///
/// Returns a redacted internal error when PostgreSQL fails or a stored row is malformed.
pub(crate) async fn list_artifacts_for_run(
    pool: &PgPool,
    run_id: Uuid,
) -> ApiResult<Vec<ArtifactView>> {
    let sql = format!(
        "SELECT {ARTIFACT_COLUMNS} FROM artifacts \
         WHERE run_id = $1 AND deleted_at IS NULL AND purged_at IS NULL AND source<>'visual' \
         ORDER BY created_at DESC, id DESC LIMIT 100"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(run_id)
        .fetch_all(pool)
        .await
        .map_err(|error| database_error(&error))?;
    let mut views = Vec::with_capacity(rows.len());
    for row in &rows {
        let artifact = map_artifact_row(row)?;
        views.push(artifact.base_view()?);
    }
    Ok(views)
}

/// Helper kept for tests: parses an optional JSON retention timestamp shape.
#[allow(dead_code)]
fn _retention_type_check(_: &OffsetDateTime) {}
