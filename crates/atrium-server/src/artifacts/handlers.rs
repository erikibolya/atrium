//! Artifact upload/download HTTP handlers.

use std::fmt::Write as _;

use atrium_contracts::artifacts::ArtifactView;
use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::ids::{AccountId, ArtifactId, ProjectId, RunId, TaskId};
use atrium_contracts::validation::{ValidationIssue, sort_issues};
use axum::Router;
use axum::body::Body;
use axum::extract::{FromRequest, Multipart, Path, Request, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    Actor, load_run_authorized, map_queue_error, record_audit_in_tx, require_actor,
};
use crate::api::http::{
    body_validation_failed, database_error, json_ok, parse_path_uuid, payload_too_large_error,
    timestamp_from_datetime,
};
use crate::artifacts::storage::{
    ArtifactStoreError, ascii_filename_fallback, detect_mime, encode_content_disposition_filename,
    validate_filename, validate_kind,
};
use crate::audit::AuditRecord;
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::{NewEvent, append_event_in_tx};

const ARTIFACT_COLUMNS: &str = concat!(
    "id, project_id, task_id, run_id, uploaded_by, filename, mime, size_bytes, sha256, ",
    "storage_key, kind, created_at, deleted_at"
);
const MAX_KIND_FIELD_BYTES: usize = 256;
const MAX_RUN_ARTIFACTS: i64 = 100;

/// Returns the artifacts router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/runs/{run_id}/artifacts", post(upload_artifact))
        .route("/api/v1/artifacts/{artifact_id}", get(download_artifact))
}

#[derive(Debug, Clone)]
struct ArtifactRow {
    id: Uuid,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    uploaded_by: Option<Uuid>,
    filename: String,
    mime: String,
    size_bytes: u64,
    sha256: String,
    storage_key: String,
    kind: Option<String>,
    created_at: OffsetDateTime,
    deleted_at: Option<OffsetDateTime>,
}

fn map_artifact_row(row: &PgRow) -> ApiResult<ArtifactRow> {
    let size_raw: i64 = row
        .try_get("size_bytes")
        .map_err(|_| ApiError::internal_error())?;
    let size_bytes = u64::try_from(size_raw).map_err(|_| ApiError::internal_error())?;
    Ok(ArtifactRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        task_id: row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?,
        run_id: row
            .try_get("run_id")
            .map_err(|_| ApiError::internal_error())?,
        uploaded_by: row
            .try_get("uploaded_by")
            .map_err(|_| ApiError::internal_error())?,
        filename: row
            .try_get("filename")
            .map_err(|_| ApiError::internal_error())?,
        mime: row
            .try_get("mime")
            .map_err(|_| ApiError::internal_error())?,
        size_bytes,
        sha256: row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?,
        storage_key: row
            .try_get("storage_key")
            .map_err(|_| ApiError::internal_error())?,
        kind: row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        deleted_at: row
            .try_get("deleted_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

fn artifact_view(row: &ArtifactRow) -> ApiResult<ArtifactView> {
    let hash = Sha256Hash::parse(&row.sha256).map_err(|_| ApiError::internal_error())?;
    Ok(ArtifactView {
        id: ArtifactId::from_uuid(row.id),
        project_id: ProjectId::from_uuid(row.project_id),
        task_id: row.task_id.map(TaskId::from_uuid),
        run_id: row.run_id.map(RunId::from_uuid),
        uploaded_by: row.uploaded_by.map(AccountId::from_uuid),
        filename: row.filename.clone(),
        mime: row.mime.clone(),
        size_bytes: row.size_bytes,
        sha256: hash,
        kind: row.kind.clone(),
        created_at: timestamp_from_datetime(row.created_at)?,
    })
}

/// Lists non-deleted artifact metadata for one run.
pub(crate) async fn list_artifacts_for_run(
    pool: &PgPool,
    run_id: Uuid,
) -> ApiResult<Vec<ArtifactView>> {
    let sql = format!(
        "SELECT {ARTIFACT_COLUMNS} FROM artifacts \
         WHERE run_id = $1 AND deleted_at IS NULL \
         ORDER BY created_at DESC, id DESC LIMIT $2"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(run_id)
        .bind(MAX_RUN_ARTIFACTS)
        .fetch_all(pool)
        .await
        .map_err(|error| database_error(&error))?;
    let mut views = Vec::with_capacity(rows.len());
    for row in &rows {
        let artifact = map_artifact_row(row)?;
        views.push(artifact_view(&artifact)?);
    }
    Ok(views)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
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

fn field_too_large(max_bytes: u64) -> ApiError {
    payload_too_large_error(max_bytes)
}

fn validation_issue(path: &str, code: &str, message: &str) -> ApiError {
    let mut issues = vec![ValidationIssue::body(path, code, message)];
    sort_issues(&mut issues);
    body_validation_failed(issues)
}

#[allow(clippy::too_many_lines)]
async fn upload_artifact(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(run_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor: Actor<'_> = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id)?;
    let access = load_run_authorized(
        &state,
        &actor,
        run_id,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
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
    let max_bytes = state.artifact_store().config().max_bytes;
    let mut multipart = Multipart::from_request(request, &state)
        .await
        .map_err(|_| multipart_error())?;
    let mut file: Option<(Option<String>, Vec<u8>)> = None;
    let mut kind: Option<String> = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| multipart_error())?
    {
        let Some(name) = field.name().map(str::to_owned) else {
            return Err(multipart_error());
        };
        match name.as_str() {
            "file" => {
                if file.is_some() {
                    return Err(validation_issue(
                        "/file",
                        "duplicate",
                        "Only one file part is allowed.",
                    ));
                }
                let filename = field.file_name().map(str::to_owned);
                let mut data = Vec::new();
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|_| field_too_large(max_bytes))?
                {
                    let next_len = data.len().saturating_add(chunk.len());
                    if u64::try_from(next_len).unwrap_or(u64::MAX) > max_bytes {
                        return Err(field_too_large(max_bytes));
                    }
                    data.extend_from_slice(&chunk);
                }
                file = Some((filename, data));
            }
            "kind" => {
                if kind.is_some() {
                    return Err(validation_issue(
                        "/kind",
                        "duplicate",
                        "Only one kind field is allowed.",
                    ));
                }
                let mut data = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|_| multipart_error())? {
                    if data.len().saturating_add(chunk.len()) > MAX_KIND_FIELD_BYTES {
                        return Err(validation_issue(
                            "/kind",
                            "too_long",
                            "Artifact kind must be at most 64 characters.",
                        ));
                    }
                    data.extend_from_slice(&chunk);
                }
                let text = String::from_utf8(data).map_err(|_| {
                    validation_issue("/kind", "invalid_format", "Artifact kind must be UTF-8.")
                })?;
                kind = Some(
                    validate_kind(&text)
                        .map_err(|message| validation_issue("/kind", "invalid_format", message))?,
                );
            }
            other => {
                return Err(validation_issue(
                    &format!("/{other}"),
                    "unknown_field",
                    "Unknown multipart form field.",
                ));
            }
        }
    }
    let Some((filename_raw, data)) = file else {
        return Err(validation_issue(
            "/file",
            "required",
            "A file part is required.",
        ));
    };
    let filename = validate_filename(filename_raw.as_deref())
        .map_err(|message| validation_issue("/file", "invalid_format", message))?;
    if u64::try_from(data.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(field_too_large(max_bytes));
    }
    let mime = detect_mime(&data).ok_or_else(|| {
        ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Artifact media type is not supported.",
        )
    })?;
    let digest = Sha256::digest(&data);
    let hex = hex_lower(&digest);
    let storage_key = state
        .artifact_store()
        .store_blob(&hex, &data)
        .map_err(|error| storage_error(&error))?;

    let artifact_id = Uuid::now_v7();
    let now = state.auth().now();
    let size_bytes = i64::try_from(data.len()).map_err(|_| ApiError::internal_error())?;
    let sha256 = format!("sha256:{hex}");
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let insert_sql = format!(
        "INSERT INTO artifacts (id, project_id, task_id, run_id, uploaded_by, filename, mime, \
         size_bytes, sha256, storage_key, kind, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) \
         RETURNING {ARTIFACT_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(artifact_id)
        .bind(access.task.project_id)
        .bind(access.task.id)
        .bind(run_id)
        .bind(actor.account_id)
        .bind(&filename)
        .bind(mime)
        .bind(size_bytes)
        .bind(&sha256)
        .bind(&storage_key)
        .bind(kind.as_deref())
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let artifact = map_artifact_row(&row)?;
    let view = artifact_view(&artifact)?;

    let event = NewEvent::new(
        "artifact.created",
        Some(access.task.project_id),
        actor.queue_actor(),
        json!({
            "artifact_id": artifact.id.to_string(),
            "kind": artifact.kind,
            "mime": artifact.mime,
            "size_bytes": artifact.size_bytes,
            "sha256": artifact.sha256,
            "task_id": access.task.id.to_string(),
            "run_id": run_id.to_string(),
        }),
        now,
    )
    .with_links(Some(access.task.id), Some(run_id), None)
    .with_resource("artifact", artifact.id.to_string(), Some(1));
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(map_queue_error)?;
    let audit = AuditRecord::custom(actor.audit_actor(), "artifact.created")
        .with_project_id(access.task.project_id)
        .with_target_ref("artifact", artifact.id)
        .with_metadata(json!({
            "artifact_id": artifact.id.to_string(),
            "run_id": run_id.to_string(),
            "mime": artifact.mime,
            "size_bytes": artifact.size_bytes,
            "sha256": artifact.sha256,
            "kind": artifact.kind,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&view, None)
}

async fn download_artifact(
    State(state): State<AppState>,
    principal: Principal,
    Path(artifact_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let artifact_id = parse_path_uuid(&artifact_id)?;
    let sql = format!("SELECT {ARTIFACT_COLUMNS} FROM artifacts WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(artifact_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let artifact = map_artifact_row(&row)?;
    if artifact.deleted_at.is_some() {
        return Err(ApiError::not_found());
    }
    crate::api::access::authorize_project(
        &state,
        &actor,
        artifact.project_id,
        Capability::ArtifactRead,
        &["artifact:read"],
    )
    .await?;
    let bytes = state
        .artifact_store()
        .read_blob(&artifact.storage_key)
        .map_err(|error| storage_error(&error))?;
    let content_disposition = format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_filename_fallback(&artifact.filename),
        encode_content_disposition_filename(&artifact.filename)
    );
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, artifact.mime.as_str())
        .header(header::CONTENT_DISPOSITION, content_disposition)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        )
        .body(Body::from(bytes))
        .map_err(|_| ApiError::internal_error())?;
    if let Ok(length) = HeaderValue::from_str(&artifact.size_bytes.to_string()) {
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, length);
    }
    Ok(response.into_response())
}
