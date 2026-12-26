//! Atrium Brief reference images (AT-S06): private originals live in the shared artifact store,
//! revisions stay metadata-only, only the selected image is fetched on demand, and previews stay
//! available when an original goes missing.
//!
//! Routes (under `/api/v1/projects/{project_id}/briefs/{brief_id}/images`):
//! - `GET /` — metadata list (no bytes/data URLs)
//! - `POST /` — multipart import (`file`, optional `preview`, `title`, `regions` JSON)
//! - `GET /{image_id}` — metadata + normalized/pixel-mapped active regions
//! - `PATCH /{image_id}` — title/region metadata update (never copies binary data)
//! - `GET /{image_id}/content` — original bytes (project/brief/artifact access-checked)
//! - `GET /{image_id}/preview` — preserved preview bytes when the original is unavailable

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;

use atrium_contracts::brief::{
    BriefImageImportResponse, BriefImageRegionInput, BriefImageRegionView, BriefImageView,
    UpdateBriefImageRequest, brief_events,
};
use atrium_contracts::common::CursorPage;
use atrium_contracts::ids::{AccountId, ProjectId};
use atrium_contracts::validation::ValidationIssue;
use atrium_core::brief as core_brief;
use axum::body::{Body, Bytes};
use axum::extract::{FromRequest, Multipart, Path, Request, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, authorize_project, lock_and_authorize_project, require_actor};
use crate::api::http::{
    body_validation_failed, check_expected_revision, database_error, json_ok, json_response,
    parse_if_match, parse_path_uuid, payload_too_large_error, read_json_body,
    timestamp_from_datetime, validate_body,
};
use crate::artifacts::{
    ALLOWED_MIME_TYPES, ARTIFACT_COLUMNS, ArtifactActor, ArtifactInspectionError, ArtifactRecord,
    ArtifactService, ArtifactStoreError, IngestInput, StagedUpload, StoredBlobCheck,
    StoredBlobProbe, ascii_filename_fallback, encode_content_disposition_filename,
    map_artifact_row, validate_filename,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::brief::{
    append_brief_event_in_tx, audit_brief_in_tx, load_brief_in_tx, lock_brief_in_tx,
};
use crate::error::{ApiError, ApiResult, ErrorCode};

mod preview;

const READ_SCOPES: &[&str] = &["task:read", "project:read"];
const WRITE_SCOPES: &[&str] = &["task:write"];
const IMAGE_COLUMNS: &str = concat!(
    "id, brief_id, project_id, artifact_id, preview_artifact_id, sha256, filename, mime, ",
    "size_bytes, width, height, title, revision, created_by, created_at, updated_at"
);
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const MAX_FIELD_BYTES: usize = 1024;
const MAX_REGIONS_FIELD_BYTES: usize = 64 * 1024;
const IMAGE_MIME_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Persisted brief image metadata row (never carries bytes or storage keys).
#[derive(Debug, Clone)]
struct ImageRecord {
    id: Uuid,
    brief_id: Uuid,
    project_id: Uuid,
    artifact_id: Uuid,
    preview_artifact_id: Option<Uuid>,
    sha256: String,
    filename: String,
    mime: String,
    size_bytes: u64,
    width: u32,
    height: u32,
    title: String,
    revision: u64,
    created_by: Option<Uuid>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

fn map_image_row(row: &PgRow) -> ApiResult<ImageRecord> {
    let size_raw: i64 = row
        .try_get("size_bytes")
        .map_err(|_| ApiError::internal_error())?;
    let size_bytes = u64::try_from(size_raw).map_err(|_| ApiError::internal_error())?;
    let width_raw: i32 = row
        .try_get("width")
        .map_err(|_| ApiError::internal_error())?;
    let height_raw: i32 = row
        .try_get("height")
        .map_err(|_| ApiError::internal_error())?;
    let revision_raw: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(ImageRecord {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        brief_id: row
            .try_get("brief_id")
            .map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        artifact_id: row
            .try_get("artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        preview_artifact_id: row
            .try_get("preview_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        sha256: row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?,
        filename: row
            .try_get("filename")
            .map_err(|_| ApiError::internal_error())?,
        mime: row
            .try_get("mime")
            .map_err(|_| ApiError::internal_error())?,
        size_bytes,
        width: u32::try_from(width_raw).map_err(|_| ApiError::internal_error())?,
        height: u32::try_from(height_raw).map_err(|_| ApiError::internal_error())?,
        title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        revision: u64::try_from(revision_raw).map_err(|_| ApiError::internal_error())?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

async fn load_image_in_tx(
    connection: &mut sqlx::PgConnection,
    project_id: Uuid,
    brief_id: Uuid,
    image_id: Uuid,
    lock: bool,
) -> ApiResult<Option<ImageRecord>> {
    let suffix = if lock { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT {IMAGE_COLUMNS} FROM brief_images \
         WHERE id = $1 AND brief_id = $2 AND project_id = $3{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(image_id)
        .bind(brief_id)
        .bind(project_id)
        .fetch_optional(connection)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_image_row).transpose()
}

async fn load_image(
    state: &AppState,
    project_id: Uuid,
    brief_id: Uuid,
    image_id: Uuid,
) -> ApiResult<ImageRecord> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    load_image_in_tx(&mut connection, project_id, brief_id, image_id, false)
        .await?
        .ok_or_else(ApiError::not_found)
}

async fn load_regions(
    pool: &PgPool,
    image_id: Uuid,
    image_width: u32,
    image_height: u32,
) -> ApiResult<Vec<BriefImageRegionView>> {
    let rows = sqlx::query(
        "SELECT id, label, note, active, html_selector, x, y, width, height \
         FROM brief_image_regions WHERE image_id = $1 ORDER BY position ASC, id ASC",
    )
    .bind(image_id)
    .fetch_all(pool)
    .await
    .map_err(|error| database_error(&error))?;
    let mut regions = Vec::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let region = core_brief::BriefImageRegion {
            label: row
                .try_get("label")
                .map_err(|_| ApiError::internal_error())?,
            note: row
                .try_get("note")
                .map_err(|_| ApiError::internal_error())?,
            active: row
                .try_get("active")
                .map_err(|_| ApiError::internal_error())?,
            html_selector: row
                .try_get("html_selector")
                .map_err(|_| ApiError::internal_error())?,
            x: row.try_get("x").map_err(|_| ApiError::internal_error())?,
            y: row.try_get("y").map_err(|_| ApiError::internal_error())?,
            width: row
                .try_get("width")
                .map_err(|_| ApiError::internal_error())?,
            height: row
                .try_get("height")
                .map_err(|_| ApiError::internal_error())?,
        };
        regions.push(BriefImageRegionView::from_core(
            id.to_string(),
            &region,
            image_width,
            image_height,
        ));
    }
    Ok(regions)
}

fn artifact_unavailable_reason(
    state: &AppState,
    record: Option<ArtifactRecord>,
    project_id: Uuid,
    now: OffsetDateTime,
    verify_content: bool,
) -> Option<String> {
    let Some(record) = record else {
        return Some("missing_artifact".to_owned());
    };
    if record.project_id != project_id {
        return Some("missing_artifact".to_owned());
    }
    if record.is_purged() {
        return Some("artifact_purged".to_owned());
    }
    if record.is_deleted() {
        return Some("artifact_deleted".to_owned());
    }
    if record.is_retention_expired(now) {
        return Some("artifact_expired".to_owned());
    }
    if verify_content {
        match state
            .artifact_store()
            .inspect_stored_blob(&record.storage_key)
        {
            Ok(StoredBlobCheck::Present {
                size_bytes,
                sha256_hex,
            }) => {
                let expected = record
                    .sha256
                    .strip_prefix("sha256:")
                    .unwrap_or(record.sha256.as_str());
                if size_bytes == record.size_bytes && sha256_hex.eq_ignore_ascii_case(expected) {
                    None
                } else {
                    Some("artifact_corrupt".to_owned())
                }
            }
            Ok(StoredBlobCheck::Missing) => Some("missing_blob".to_owned()),
            Ok(StoredBlobCheck::Unsafe) => Some("unsafe_blob".to_owned()),
            Err(error) => {
                tracing::error!(
                    error = %crate::audit::redact_log_message(&error.to_string()),
                    "brief image blob inspection failed"
                );
                Some("unavailable_storage".to_owned())
            }
        }
    } else {
        match state
            .artifact_store()
            .probe_stored_blob(&record.storage_key)
        {
            Ok(StoredBlobProbe::Present { size_bytes }) => {
                if size_bytes == record.size_bytes {
                    None
                } else {
                    Some("artifact_corrupt".to_owned())
                }
            }
            Ok(StoredBlobProbe::Missing) => Some("missing_blob".to_owned()),
            Ok(StoredBlobProbe::Unsafe) => Some("unsafe_blob".to_owned()),
            Err(error) => {
                tracing::error!(
                    error = %crate::audit::redact_log_message(&error.to_string()),
                    "brief image blob probe failed"
                );
                Some("unavailable_storage".to_owned())
            }
        }
    }
}

async fn build_image_view(
    state: &AppState,
    record: &ImageRecord,
    now: OffsetDateTime,
    verify_blobs: bool,
) -> ApiResult<BriefImageView> {
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let original = service.get_artifact(record.artifact_id).await?;
    let unavailable_reason =
        artifact_unavailable_reason(state, original, record.project_id, now, verify_blobs);
    let available = unavailable_reason.is_none();
    let preview_record = match record.preview_artifact_id {
        Some(id) => service
            .get_artifact(id)
            .await?
            .filter(|row| row.project_id == record.project_id),
        None => None,
    };
    let preview_available = record.preview_artifact_id.is_some()
        && artifact_unavailable_reason(state, preview_record, record.project_id, now, verify_blobs)
            .is_none();
    let regions = load_regions(state.pool(), record.id, record.width, record.height).await?;
    let base = format!(
        "/api/v1/projects/{}/briefs/{}/images/{}",
        record.project_id, record.brief_id, record.id
    );
    Ok(BriefImageView {
        id: record.id.to_string(),
        brief_id: record.brief_id.to_string(),
        project_id: ProjectId::from_uuid(record.project_id),
        artifact_id: record.artifact_id.to_string(),
        sha256: record.sha256.clone(),
        filename: record.filename.clone(),
        mime: record.mime.clone(),
        size_bytes: record.size_bytes,
        width: record.width,
        height: record.height,
        title: record.title.clone(),
        available,
        unavailable_reason,
        preview_available,
        content_url: format!("{base}/content"),
        preview_url: preview_available.then(|| format!("{base}/preview")),
        regions,
        revision: record.revision,
        created_by: record.created_by.map(AccountId::from_uuid),
        created_at: timestamp_from_datetime(record.created_at)?,
        updated_at: timestamp_from_datetime(record.updated_at)?,
    })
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

fn storage_failure(error: &ArtifactStoreError) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "brief image storage operation failed"
    );
    ApiError::new(
        ErrorCode::DependencyUnavailable,
        "Artifact storage is temporarily unavailable.",
    )
    .with_retry_after_ms(1_000)
}

fn inspection_failure(error: &ArtifactInspectionError) -> ApiError {
    match error {
        ArtifactInspectionError::TooLarge { max_bytes } => payload_too_large_error(*max_bytes),
        ArtifactInspectionError::UnsupportedMediaType => ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Unsupported image media type.",
        ),
        ArtifactInspectionError::MalformedMedia(_) => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "invalid_media",
                "Image header is malformed.",
            )])
        }
        ArtifactInspectionError::MediaLimit(_) => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "invalid_media",
                "Image dimensions exceed configured limits.",
            )])
        }
        ArtifactInspectionError::SecretDetected => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "secret_detected",
                "Upload contains secret material.",
            )])
        }
        ArtifactInspectionError::Io => ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Artifact storage is temporarily unavailable.",
        )
        .with_retry_after_ms(1_000),
    }
}

fn multipart_error() -> ApiError {
    ApiError::new(ErrorCode::MalformedRequest, "Malformed multipart request.")
}

fn field_issue(path: &str, code: &str, message: &str) -> ApiError {
    body_validation_failed(vec![ValidationIssue::body(path, code, message)])
}

fn append_chunk(staged: &mut StagedUpload, chunk: &[u8], cap: u64) -> ApiResult<()> {
    let next = staged
        .size_bytes()
        .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
    if next > cap {
        return Err(payload_too_large_error(cap));
    }
    staged
        .append(chunk)
        .map_err(|error| storage_failure(&error))
}

async fn read_text_field(
    field: &mut axum::extract::multipart::Field<'_>,
    max_bytes: usize,
    name: &str,
) -> ApiResult<String> {
    let mut data = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|_| multipart_error())? {
        if data.len().saturating_add(chunk.len()) > max_bytes {
            return Err(field_issue(
                &format!("/{name}"),
                "too_long",
                "Form field is too long.",
            ));
        }
        data.extend_from_slice(&chunk);
    }
    String::from_utf8(data).map_err(|_| {
        field_issue(
            &format!("/{name}"),
            "invalid_format",
            "Form field must be UTF-8.",
        )
    })
}

struct ImageUpload {
    original: StagedUpload,
    preview: Option<StagedUpload>,
    filename: Option<String>,
    preview_filename: Option<String>,
    fields: HashMap<String, String>,
}

fn image_extension_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "png",
    }
}

async fn parse_image_upload(state: &AppState, request: Request) -> ApiResult<ImageUpload> {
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
    let config = state.artifact_store().config();
    let image_cap = config.effective_max_bytes("image/png");
    let max_body = config.request_body_cap(image_cap).saturating_mul(2);
    if let Some(length) = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        && length > max_body
    {
        return Err(payload_too_large_error(image_cap));
    }
    let mut multipart = Multipart::from_request(request, state)
        .await
        .map_err(|_| multipart_error())?;
    let mut original = Some(
        state
            .artifact_store()
            .stage_upload()
            .map_err(|error| storage_failure(&error))?,
    );
    let mut preview: Option<StagedUpload> = None;
    let mut filename: Option<String> = None;
    let mut preview_filename: Option<String> = None;
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut saw_original = false;
    let mut saw_preview = false;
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
                if saw_original {
                    return Err(field_issue(
                        "/file",
                        "duplicate",
                        "Only one file part is allowed.",
                    ));
                }
                saw_original = true;
                filename = field.file_name().map(str::to_owned);
                let staged = original.as_mut().ok_or_else(multipart_error)?;
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|_| payload_too_large_error(image_cap))?
                {
                    append_chunk(staged, &chunk, image_cap)?;
                }
            }
            "preview" => {
                if saw_preview {
                    return Err(field_issue(
                        "/preview",
                        "duplicate",
                        "Only one preview part is allowed.",
                    ));
                }
                saw_preview = true;
                preview_filename = field.file_name().map(str::to_owned);
                let staged = state
                    .artifact_store()
                    .stage_upload()
                    .map_err(|error| storage_failure(&error))?;
                preview = Some(staged);
                let staged = preview.as_mut().ok_or_else(multipart_error)?;
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|_| payload_too_large_error(image_cap))?
                {
                    append_chunk(staged, &chunk, image_cap)?;
                }
            }
            "title" | "regions" => {
                if fields.contains_key(&name) {
                    return Err(field_issue(
                        &format!("/{name}"),
                        "duplicate",
                        "Only one form field is allowed.",
                    ));
                }
                let max_bytes = if name == "regions" {
                    MAX_REGIONS_FIELD_BYTES
                } else {
                    MAX_FIELD_BYTES
                };
                let value = read_text_field(&mut field, max_bytes, &name).await?;
                fields.insert(name, value);
            }
            _ => {
                return Err(field_issue(
                    &format!("/{name}"),
                    "unknown_field",
                    "Unknown multipart form field.",
                ));
            }
        }
    }
    let original = original.take().ok_or_else(multipart_error)?;
    if !saw_original {
        return Err(field_issue("/file", "required", "A file part is required."));
    }
    if !saw_preview {
        preview = None;
    }
    Ok(ImageUpload {
        original,
        preview,
        filename,
        preview_filename,
        fields,
    })
}

fn parse_regions_field(raw: Option<&str>) -> ApiResult<Option<Vec<core_brief::BriefImageRegion>>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let inputs: Vec<BriefImageRegionInput> = serde_json::from_str(raw).map_err(|_| {
        field_issue(
            "/regions",
            "invalid_format",
            "Regions must be a strict JSON array of region objects.",
        )
    })?;
    let regions: Vec<core_brief::BriefImageRegion> = inputs
        .into_iter()
        .map(core_brief::BriefImageRegion::from)
        .collect();
    let errors = core_brief::validate_image_regions(&regions);
    if !errors.is_empty() {
        return Err(body_validation_failed(
            errors
                .into_iter()
                .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
                .collect(),
        ));
    }
    Ok(Some(regions))
}

fn validate_image_title(raw: Option<&str>) -> ApiResult<String> {
    let title = raw.unwrap_or_default().trim().to_owned();
    let errors = core_brief::validate_image_title(&title);
    if !errors.is_empty() {
        return Err(body_validation_failed(
            errors
                .into_iter()
                .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
                .collect(),
        ));
    }
    Ok(title)
}

async fn insert_regions_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    image_id: Uuid,
    brief_id: Uuid,
    project_id: Uuid,
    regions: &[core_brief::BriefImageRegion],
    now: OffsetDateTime,
) -> ApiResult<()> {
    for (index, region) in regions.iter().enumerate() {
        sqlx::query(
            "INSERT INTO brief_image_regions \
             (id, image_id, brief_id, project_id, label, note, active, html_selector, x, y, \
              width, height, position, created_at, updated_at) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$14)",
        )
        .bind(Uuid::now_v7())
        .bind(image_id)
        .bind(brief_id)
        .bind(project_id)
        .bind(&region.label)
        .bind(&region.note)
        .bind(region.active)
        .bind(&region.html_selector)
        .bind(region.x)
        .bind(region.y)
        .bind(region.width)
        .bind(region.height)
        .bind(i32::try_from(index).map_err(|_| ApiError::internal_error())?)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }
    Ok(())
}

async fn existing_brief_image(
    connection: &mut sqlx::PgConnection,
    project_id: Uuid,
    brief_id: Uuid,
    sha256: &str,
) -> ApiResult<Option<ImageRecord>> {
    let sql = format!(
        "SELECT {IMAGE_COLUMNS} FROM brief_images \
         WHERE brief_id = $1 AND project_id = $2 AND sha256 = $3"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(brief_id)
        .bind(project_id)
        .bind(sha256)
        .fetch_optional(connection)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_image_row).transpose()
}

async fn find_reusable_artifact(
    state: &AppState,
    connection: &mut sqlx::PgConnection,
    project_id: Uuid,
    sha256: &str,
    now: OffsetDateTime,
) -> ApiResult<Option<Uuid>> {
    let sql = format!(
        "SELECT {ARTIFACT_COLUMNS} FROM artifacts \
         WHERE project_id = $1 AND sha256 = $2 AND deleted_at IS NULL AND purged_at IS NULL \
         ORDER BY created_at ASC, id ASC LIMIT 20"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(sha256)
        .fetch_all(connection)
        .await
        .map_err(|error| database_error(&error))?;
    for row in rows {
        let record = map_artifact_row(&row)?;
        if artifact_unavailable_reason(state, Some(record.clone()), project_id, now, true).is_none()
        {
            return Ok(Some(record.id));
        }
    }
    Ok(None)
}

async fn lock_import_content_hashes(
    tx: &mut Transaction<'_, Postgres>,
    hashes: &[String],
) -> ApiResult<()> {
    let mut unique: Vec<&str> = hashes.iter().map(String::as_str).collect();
    unique.sort_unstable();
    unique.dedup();
    for hash in unique {
        crate::artifacts::service::acquire_blob_lock(tx, hash).await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn resolve_uploaded_artifact(
    state: &AppState,
    tx: &mut Transaction<'_, Postgres>,
    staged: StagedUpload,
    filename: &str,
    kind: &str,
    source: &str,
    project_id: Uuid,
    actor: &Actor<'_>,
    context: &RequestContext,
    now: OffsetDateTime,
    expected_sha256: &str,
) -> ApiResult<Uuid> {
    if let Some(existing) =
        find_reusable_artifact(state, tx.as_mut(), project_id, expected_sha256, now).await?
    {
        drop(staged);
        return Ok(existing);
    }
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let input = IngestInput {
        project_id,
        task_id: None,
        run_id: None,
        filename: filename.to_owned(),
        kind: Some(kind.to_owned()),
        source: source.to_owned(),
        retention_until: None,
        actor: artifact_actor(actor),
    };
    let view = service
        .ingest_staged_user_in_tx(tx, staged, input, now, Some(context))
        .await?;
    Ok(view.artifact.id.as_uuid())
}

async fn import_image(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, brief_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskWrite,
        WRITE_SCOPES,
    )
    .await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let brief = load_brief_in_tx(&mut connection, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    if brief.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    if brief.status == atrium_contracts::brief::BriefStatus::InReview {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is in review and read-only.",
        ));
    }

    let upload = parse_image_upload(&state, request).await?;
    let title = validate_image_title(upload.fields.get("title").map(String::as_str))?;
    let regions = parse_regions_field(upload.fields.get("regions").map(String::as_str))?;
    let filename = validate_filename(upload.filename.as_deref())
        .map_err(|message| field_issue("/file", "invalid_format", message))?;
    let mut original = upload.original;
    original.finish().map_err(|error| storage_failure(&error))?;
    let inspected = state
        .artifact_store()
        .inspect_staged(&original)
        .map_err(|error| inspection_failure(&error))?;
    if !IMAGE_MIME_TYPES.contains(&inspected.mime) || !ALLOWED_MIME_TYPES.contains(&inspected.mime)
    {
        return Err(ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Unsupported image media type.",
        ));
    }
    let width = inspected.media.width.ok_or_else(|| {
        field_issue(
            "/file",
            "invalid_media",
            "Image dimensions could not be determined.",
        )
    })?;
    let height = inspected.media.height.ok_or_else(|| {
        field_issue(
            "/file",
            "invalid_media",
            "Image dimensions could not be determined.",
        )
    })?;
    let sha256 = original.content_hash();
    let size_bytes = original.size_bytes();

    // Validate the optional preview before ingesting the original so invalid previews leave no
    // orphan artifact behind.
    let mut preview_staged: Option<(StagedUpload, String, String)> = None;
    let mut generated_preview = false;
    if let Some(mut preview) = upload.preview {
        preview.finish().map_err(|error| storage_failure(&error))?;
        let preview_inspected = state
            .artifact_store()
            .inspect_staged(&preview)
            .map_err(|error| inspection_failure(&error))?;
        if !IMAGE_MIME_TYPES.contains(&preview_inspected.mime) {
            return Err(ApiError::new(
                ErrorCode::UnsupportedMediaType,
                "Unsupported preview media type.",
            ));
        }
        if preview.content_hash() == sha256 && preview_inspected.mime == "image/png" {
            preview = preview::independent_png(state.artifact_store().clone(), preview).await?;
            generated_preview = true;
        }
        let preview_sha = preview.content_hash();
        if preview_sha != sha256 {
            let extension = image_extension_for_mime(preview_inspected.mime);
            let source_name = upload
                .filename
                .as_deref()
                .or(upload.preview_filename.as_deref());
            let preview_name = source_name
                .map(|name| name.rsplit_once('.').map_or(name, |(stem, _)| stem))
                .filter(|stem| !stem.is_empty())
                .map_or_else(
                    || format!("brief-image-preview.{extension}"),
                    |stem| format!("{stem}-preview.{extension}"),
                );
            let fallback_name = format!("brief-image-preview.{extension}");
            let preview_name =
                validate_filename(Some(&preview_name)).unwrap_or_else(|_| fallback_name.clone());
            preview_staged = Some((preview, preview_name, preview_sha));
        }
    }

    let mut lock_hashes = vec![sha256.clone()];
    if let Some((_, _, preview_sha)) = preview_staged.as_ref() {
        lock_hashes.push(preview_sha.clone());
    }
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    // Serialize content-addressed artifact reuse/insertion and attachment creation. The project
    // row lock matches the generic artifact writer's order; per-content locks are taken in sorted
    // order so concurrent imports (including swapped original/preview hashes) cannot deadlock.
    // Re-authorize and re-check the brief state inside the transaction: membership/role/project
    // changes or a review/archive transition can commit while the multipart body is in flight.
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::TaskWrite,
        WRITE_SCOPES,
    )
    .await?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ArtifactWrite,
        &["artifact:write"],
    )
    .await?;
    let brief = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if brief.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    if brief.status == atrium_contracts::brief::BriefStatus::InReview {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is in review and read-only.",
        ));
    }
    lock_import_content_hashes(&mut tx, &lock_hashes).await?;
    let now = state.auth().now();

    // Repeated import of identical bytes returns the existing attachment without creating any
    // duplicate artifact/attachment/region rows, even when the requests arrive concurrently.
    if let Some(mut existing) =
        existing_brief_image(tx.as_mut(), project_id, brief_id, &sha256).await?
    {
        // A pre-fix upload may lack a preview. Only repair it from the exact
        // original bytes, never by substituting an arbitrary reimport's image.
        if generated_preview
            && existing.preview_artifact_id.is_none()
            && let Some((preview, name, hash)) = preview_staged
        {
            let preview_id = resolve_uploaded_artifact(
                &state,
                &mut tx,
                preview,
                &name,
                "brief_image_preview",
                "brief_image_preview",
                project_id,
                &actor,
                &context,
                now,
                &hash,
            )
            .await?;
            let sql = format!(
                "UPDATE brief_images SET preview_artifact_id=$1, revision=revision+1, updated_at=$2
                 WHERE id=$3 AND preview_artifact_id IS NULL RETURNING {IMAGE_COLUMNS}"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(preview_id)
                .bind(now)
                .bind(existing.id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
            existing = map_image_row(&row)?;
            append_brief_event_in_tx(
                &mut tx,
                brief_events::BRIEF_IMAGE_UPDATED,
                project_id,
                brief_id,
                brief.revision,
                actor.queue_actor(),
                json!({
                    "revision": brief.revision, "image_id": existing.id,
                    "image_revision": existing.revision, "preview_added": true,
                }),
                now,
            )
            .await?;
            audit_brief_in_tx(
                &mut tx, &context, project_id, &actor, "brief.image_updated", "brief_image",
                existing.id, json!({
                    "brief_id": brief_id, "image_revision": existing.revision, "preview_added": true,
                }),
            ).await?;
        }
        tx.commit().await.map_err(|error| database_error(&error))?;
        let view = build_image_view(&state, &existing, now, true).await?;
        return json_ok(
            &BriefImageImportResponse {
                image: view.clone(),
                deduplicated: true,
            },
            Some(view.revision),
        );
    }

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM brief_images WHERE brief_id = $1")
        .bind(brief_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    if usize::try_from(count).unwrap_or(usize::MAX) >= core_brief::MAX_BRIEF_IMAGES {
        return Err(field_issue(
            "/file",
            "too_many",
            "Brief image limit reached.",
        ));
    }

    let artifact_id = resolve_uploaded_artifact(
        &state,
        &mut tx,
        original,
        &filename,
        "brief_image",
        "brief_image",
        project_id,
        &actor,
        &context,
        now,
        &sha256,
    )
    .await?;
    let mut preview_artifact_id: Option<Uuid> = None;
    if let Some((preview, preview_name, preview_sha)) = preview_staged {
        let preview_id = resolve_uploaded_artifact(
            &state,
            &mut tx,
            preview,
            &preview_name,
            "brief_image_preview",
            "brief_image_preview",
            project_id,
            &actor,
            &context,
            now,
            &preview_sha,
        )
        .await?;
        if preview_id != artifact_id {
            preview_artifact_id = Some(preview_id);
        }
    }

    let image_id = Uuid::now_v7();
    let sql = format!(
        "INSERT INTO brief_images \
         (id, brief_id, project_id, artifact_id, preview_artifact_id, sha256, filename, mime, \
          size_bytes, width, height, title, revision, created_by, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,1,$13,$14,$14) \
         ON CONFLICT (brief_id, sha256) DO NOTHING RETURNING {IMAGE_COLUMNS}"
    );
    let inserted = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(image_id)
        .bind(brief_id)
        .bind(project_id)
        .bind(artifact_id)
        .bind(preview_artifact_id)
        .bind(&sha256)
        .bind(&filename)
        .bind(inspected.mime)
        .bind(i64::try_from(size_bytes).map_err(|_| ApiError::internal_error())?)
        .bind(i32::try_from(width).map_err(|_| ApiError::internal_error())?)
        .bind(i32::try_from(height).map_err(|_| ApiError::internal_error())?)
        .bind(&title)
        .bind(actor.account_id)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = inserted else {
        tx.rollback()
            .await
            .map_err(|error| database_error(&error))?;
        let mut connection = state
            .pool()
            .acquire()
            .await
            .map_err(|error| database_error(&error))?;
        let existing = existing_brief_image(&mut connection, project_id, brief_id, &sha256)
            .await?
            .ok_or_else(ApiError::internal_error)?;
        let view = build_image_view(&state, &existing, now, true).await?;
        return json_ok(
            &BriefImageImportResponse {
                image: view.clone(),
                deduplicated: true,
            },
            Some(view.revision),
        );
    };
    let record = map_image_row(&row)?;
    if let Some(regions) = regions.as_deref() {
        insert_regions_in_tx(&mut tx, image_id, brief_id, project_id, regions, now).await?;
    }
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_IMAGE_IMPORTED,
        project_id,
        brief_id,
        brief.revision,
        actor.queue_actor(),
        json!({
            "revision": brief.revision,
            "image_id": record.id.to_string(),
            "artifact_id": record.artifact_id.to_string(),
            "sha256": record.sha256,
            "width": record.width,
            "height": record.height,
            "regions": regions.as_ref().map_or(0, Vec::len),
        }),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        "brief.image_imported",
        "brief_image",
        record.id,
        json!({
            "brief_id": brief_id.to_string(),
            "revision": brief.revision,
            "artifact_id": record.artifact_id.to_string(),
            "width": record.width,
            "height": record.height,
            "regions": regions.as_ref().map_or(0, Vec::len),
        }),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = build_image_view(&state, &record, now, true).await?;
    json_response(
        StatusCode::CREATED,
        &BriefImageImportResponse {
            image: view.clone(),
            deduplicated: false,
        },
        Some(view.revision),
    )
}

async fn list_images(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    load_brief_in_tx(&mut connection, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    let sql = format!(
        "SELECT {IMAGE_COLUMNS} FROM brief_images \
         WHERE brief_id = $1 AND project_id = $2 ORDER BY created_at ASC, id ASC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(brief_id)
        .bind(project_id)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let now = state.auth().now();
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let record = map_image_row(row)?;
        // Metadata list responses only probe filesystem metadata; content is read and hash
        // verified on demand when a client selects/downloads one image.
        items.push(build_image_view(&state, &record, now, false).await?);
    }
    json_ok(&CursorPage::from_items(items), None)
}

async fn get_image(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id, image_id)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let image_id = parse_path_uuid(&image_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let record = load_image(&state, project_id, brief_id, image_id).await?;
    let view = build_image_view(&state, &record, state.auth().now(), true).await?;
    json_response(StatusCode::OK, &view, Some(view.revision))
}

async fn update_image(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id, image_id)): Path<(String, String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let image_id = parse_path_uuid(&image_id)?;
    let if_match = parse_if_match(request.headers())?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::TaskWrite,
        WRITE_SCOPES,
    )
    .await?;
    let body: UpdateBriefImageRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let brief = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if brief.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    if brief.status == atrium_contracts::brief::BriefStatus::InReview {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is in review and read-only.",
        ));
    }
    let current = load_image_in_tx(tx.as_mut(), project_id, brief_id, image_id, true)
        .await?
        .ok_or_else(ApiError::not_found)?;
    check_expected_revision(body.expected_revision, if_match, current.revision)?;
    let new_title = body.title.unwrap_or_else(|| current.title.clone());
    let new_revision = current
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::internal_error)?;
    let revision_i64 = i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?;
    let now = state.auth().now();
    sqlx::query("UPDATE brief_images SET title = $1, revision = $2, updated_at = $3 WHERE id = $4")
        .bind(&new_title)
        .bind(revision_i64)
        .bind(now)
        .bind(image_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let region_count = if let Some(inputs) = body.regions {
        let regions: Vec<core_brief::BriefImageRegion> = inputs
            .into_iter()
            .map(core_brief::BriefImageRegion::from)
            .collect();
        sqlx::query("DELETE FROM brief_image_regions WHERE image_id = $1")
            .bind(image_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        insert_regions_in_tx(&mut tx, image_id, brief_id, project_id, &regions, now).await?;
        Some(regions.len())
    } else {
        None
    };
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_IMAGE_UPDATED,
        project_id,
        brief_id,
        brief.revision,
        actor.queue_actor(),
        json!({
            "revision": brief.revision,
            "image_id": image_id.to_string(),
            "image_revision": new_revision,
            "regions": region_count,
        }),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        "brief.image_updated",
        "brief_image",
        image_id,
        json!({
            "brief_id": brief_id.to_string(),
            "image_revision": new_revision,
        }),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let updated = ImageRecord {
        title: new_title,
        revision: new_revision,
        updated_at: now,
        ..current
    };
    let view = build_image_view(&state, &updated, now, true).await?;
    json_response(StatusCode::OK, &view, Some(view.revision))
}

async fn resolve_content_artifact(
    state: &AppState,
    record: &ImageRecord,
    preview: bool,
) -> ApiResult<ArtifactRecord> {
    let artifact_id = if preview {
        record.preview_artifact_id.ok_or_else(|| {
            ApiError::new(ErrorCode::NotFound, "Image preview is unavailable.")
                .with_details(json!({"reason": "missing_preview"}))
        })?
    } else {
        record.artifact_id
    };
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let artifact = service.get_artifact(artifact_id).await?;
    let now = state.auth().now();
    if let Some(reason) =
        artifact_unavailable_reason(state, artifact.clone(), record.project_id, now, true)
    {
        let message = if preview {
            "Image preview is unavailable."
        } else {
            "Image content is unavailable."
        };
        return Err(
            ApiError::new(ErrorCode::NotFound, message).with_details(json!({"reason": reason}))
        );
    }
    artifact.ok_or_else(|| ApiError::new(ErrorCode::NotFound, "Image content is unavailable."))
}

fn serve_image_bytes(state: &AppState, artifact: &ArtifactRecord) -> ApiResult<Response> {
    let store = state.artifact_store();
    let path = store
        .open_blob_path(&artifact.storage_key)
        .map_err(|error| storage_failure(&error))?;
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
        "inline; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_filename_fallback(&artifact.filename),
        encode_content_disposition_filename(&artifact.filename)
    );
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, artifact.mime.as_str())
        .header(header::CONTENT_DISPOSITION, content_disposition)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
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
    if let Ok(length) = HeaderValue::from_str(&artifact.size_bytes.to_string()) {
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, length);
    }
    if let Ok(etag) = HeaderValue::from_str(&format!("\"{}\"", artifact.sha256)) {
        response.headers_mut().insert(header::ETAG, etag);
    }
    Ok(response.into_response())
}

async fn get_image_content(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id, image_id)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let image_id = parse_path_uuid(&image_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ArtifactRead,
        &["artifact:read"],
    )
    .await?;
    let record = load_image(&state, project_id, brief_id, image_id).await?;
    let artifact = resolve_content_artifact(&state, &record, false).await?;
    serve_image_bytes(&state, &artifact)
}

async fn get_image_preview(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id, image_id)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let image_id = parse_path_uuid(&image_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ArtifactRead,
        &["artifact:read"],
    )
    .await?;
    let record = load_image(&state, project_id, brief_id, image_id).await?;
    let artifact = resolve_content_artifact(&state, &record, true).await?;
    serve_image_bytes(&state, &artifact)
}

/// Merges the brief image routes into the Brief router.
pub(super) fn router() -> axum::Router<AppState> {
    use axum::routing::get;
    axum::Router::new()
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/images",
            // Axum defaults to 2 MiB. Bound the envelope as well as both streamed parts.
            get(list_images)
                .post(import_image)
                .layer(axum::extract::DefaultBodyLimit::max(51 * 1024 * 1024)),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/images/{image_id}",
            get(get_image).patch(update_image),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/images/{image_id}/content",
            get(get_image_content),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/images/{image_id}/preview",
            get(get_image_preview),
        )
}
