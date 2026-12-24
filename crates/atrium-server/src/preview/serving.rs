//! Sanitized static preview serving, artifact state inspection and descriptors (P4-07).

use std::collections::BTreeSet;

use atrium_contracts::common::Metadata;
use atrium_contracts::ids::{ArtifactId, DesignStudyId, DesignVariantId, ProjectId, Sha256Hash};
use atrium_contracts::preview::{
    PreviewArtifactDescriptor, PreviewArtifactRole, PreviewArtifactState, PreviewCspMetadata,
    PreviewDescriptor, PreviewHeaderContract,
};
use atrium_contracts::renderer::RENDER_PREVIEW_CSP;
use atrium_renderer::sanitize::{
    DEFAULT_SANITIZER_MAX_BYTES, sanitize_css, sanitize_html, sanitize_svg,
};
use axum::body::Body;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::Response;
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::artifacts::{ArtifactRecord, ArtifactService, ArtifactStore, StoredBlobCheck};
use crate::error::{ApiError, ApiResult};

use super::PreviewConfig;

/// Maximum bytes read and sanitized for HTML/CSS/SVG preview documents.
pub(crate) const MAX_PREVIEW_DOCUMENT_BYTES: u64 = DEFAULT_SANITIZER_MAX_BYTES as u64;
/// Maximum bytes served for verified preview raster images (screenshots).
pub(crate) const MAX_PREVIEW_IMAGE_BYTES: u64 = 25 * 1024 * 1024;

/// Fixed preview CSP metadata (exact SECURITY §4.5 baseline).
#[must_use]
pub fn build_preview_csp_metadata() -> PreviewCspMetadata {
    PreviewCspMetadata::default()
}

/// Fixed preview header contract.
#[must_use]
pub fn preview_header_contract() -> PreviewHeaderContract {
    PreviewHeaderContract::default()
}

/// Design variant fields required by preview serving and rebuild orchestration.
#[derive(Debug, Clone)]
pub(crate) struct VariantPreviewContext {
    pub project_id: Uuid,
    pub study_id: Uuid,
    pub round_id: Uuid,
    pub variant_id: Uuid,
    pub variant_key: String,
    pub name: String,
    pub state: String,
    pub viewport: Value,
    pub route: Option<String>,
    pub theme: Option<String>,
    pub preview_artifact_id: Option<Uuid>,
    pub screenshot_artifact_id: Option<Uuid>,
    pub manifest_artifact_id: Option<Uuid>,
    pub render_job_id: Option<Uuid>,
    pub metadata: Metadata,
    pub study_state: String,
    pub study_revision: u64,
    pub task_id: Option<Uuid>,
}

/// Loads a design variant joined with its study metadata for preview serving.
///
/// # Errors
///
/// Returns a redacted internal error on database/row decode failures.
pub(crate) const VARIANT_CONTEXT_SELECT: &str = concat!(
    "v.id, v.study_id, v.round_id, v.variant_key, v.name, v.state, v.viewport, v.route, ",
    "v.theme, v.preview_artifact_id, v.screenshot_artifact_id, v.manifest_artifact_id, ",
    "v.render_job_id, v.metadata, s.project_id, s.state AS study_state, ",
    "s.revision AS study_revision, s.task_id"
);

pub(crate) async fn load_variant_preview_context(
    pool: &PgPool,
    variant_id: Uuid,
) -> ApiResult<Option<VariantPreviewContext>> {
    let sql = format!(
        "SELECT {VARIANT_CONTEXT_SELECT} FROM design_variants v \
         JOIN design_studies s ON s.id = v.study_id WHERE v.id = $1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(variant_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| crate::api::http::database_error(&error))?;
    row.as_ref().map(map_variant_context).transpose()
}

pub(crate) fn map_variant_context(row: &sqlx::postgres::PgRow) -> ApiResult<VariantPreviewContext> {
    let revision_raw: i64 = row
        .try_get("study_revision")
        .map_err(|_| ApiError::internal_error())?;
    let study_revision = u64::try_from(revision_raw).map_err(|_| ApiError::internal_error())?;
    let metadata_json: Json<Value> = row
        .try_get("metadata")
        .map_err(|_| ApiError::internal_error())?;
    let Value::Object(metadata) = metadata_json.0 else {
        return Err(ApiError::internal_error());
    };
    let viewport_json: Json<Value> = row
        .try_get("viewport")
        .map_err(|_| ApiError::internal_error())?;
    Ok(VariantPreviewContext {
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        round_id: row
            .try_get("round_id")
            .map_err(|_| ApiError::internal_error())?,
        variant_id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        variant_key: row
            .try_get("variant_key")
            .map_err(|_| ApiError::internal_error())?,
        name: row
            .try_get("name")
            .map_err(|_| ApiError::internal_error())?,
        state: row
            .try_get("state")
            .map_err(|_| ApiError::internal_error())?,
        viewport: viewport_json.0,
        route: row
            .try_get("route")
            .map_err(|_| ApiError::internal_error())?,
        theme: row
            .try_get("theme")
            .map_err(|_| ApiError::internal_error())?,
        preview_artifact_id: row
            .try_get("preview_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        screenshot_artifact_id: row
            .try_get("screenshot_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        manifest_artifact_id: row
            .try_get("manifest_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        render_job_id: row
            .try_get("render_job_id")
            .map_err(|_| ApiError::internal_error())?,
        metadata,
        study_state: row
            .try_get("study_state")
            .map_err(|_| ApiError::internal_error())?,
        study_revision,
        task_id: row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?,
    })
}

/// Inspection outcome for one artifact.
#[derive(Debug, Clone)]
pub(crate) struct InspectedArtifact {
    pub state: PreviewArtifactState,
    pub record: Option<ArtifactRecord>,
}

/// Inspects an artifact row + blob against its recorded hash/size/retention/delete state.
pub(crate) fn inspect_artifact_record(
    store: &ArtifactStore,
    record: Option<ArtifactRecord>,
    now: OffsetDateTime,
) -> InspectedArtifact {
    let Some(record) = record else {
        return InspectedArtifact {
            state: PreviewArtifactState::Missing,
            record: None,
        };
    };
    if record.is_purged() {
        return InspectedArtifact {
            state: PreviewArtifactState::Purged,
            record: Some(record),
        };
    }
    if record.is_deleted() {
        return InspectedArtifact {
            state: PreviewArtifactState::Deleted,
            record: Some(record),
        };
    }
    if record.is_retention_expired(now) {
        return InspectedArtifact {
            state: PreviewArtifactState::Expired,
            record: Some(record),
        };
    }
    let Ok(check) = store.inspect_stored_blob(&record.storage_key) else {
        return InspectedArtifact {
            state: PreviewArtifactState::Corrupt,
            record: Some(record),
        };
    };
    let state = match check {
        StoredBlobCheck::Present {
            size_bytes,
            sha256_hex,
        } => {
            let expected_hex = record
                .sha256
                .strip_prefix("sha256:")
                .unwrap_or(record.sha256.as_str());
            if size_bytes == record.size_bytes && sha256_hex.eq_ignore_ascii_case(expected_hex) {
                PreviewArtifactState::Available
            } else {
                PreviewArtifactState::Corrupt
            }
        }
        StoredBlobCheck::Missing => PreviewArtifactState::Missing,
        StoredBlobCheck::Unsafe => PreviewArtifactState::Corrupt,
    };
    InspectedArtifact {
        state,
        record: Some(record),
    }
}

/// Extracts `(role, artifact_id)` pairs referenced by a design variant in deterministic order.
pub(crate) fn variant_artifact_ids(
    context: &VariantPreviewContext,
) -> Vec<(PreviewArtifactRole, Uuid)> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push = |role: PreviewArtifactRole, id: Uuid| {
        if seen.insert((role, id)) {
            result.push((role, id));
        }
    };
    if let Some(id) = context.preview_artifact_id {
        push(PreviewArtifactRole::Preview, id);
    }
    if let Some(id) = context.screenshot_artifact_id {
        push(PreviewArtifactRole::Screenshot, id);
    }
    if let Some(id) = context.manifest_artifact_id {
        push(PreviewArtifactRole::Manifest, id);
    }
    if let Some(Value::Array(items)) = context.metadata.get("artifacts") {
        for item in items {
            let Some(id_str) = item.get("artifact_id").and_then(Value::as_str) else {
                continue;
            };
            let Ok(id) = Uuid::parse_str(id_str) else {
                continue;
            };
            let role = item
                .get("role")
                .and_then(Value::as_str)
                .and_then(PreviewArtifactRole::parse)
                .unwrap_or(PreviewArtifactRole::Asset);
            push(role, id);
        }
    }
    result
}

/// Gap detection outcome for a variant.
#[derive(Debug, Clone)]
pub(crate) struct VariantGapStatus {
    pub missing: bool,
    pub primary_state: PreviewArtifactState,
    pub artifacts: Vec<(PreviewArtifactRole, Uuid, PreviewArtifactState)>,
}

/// Checks all artifacts referenced by a variant for missing/deleted/purged/corrupt state.
pub(crate) async fn inspect_variant_gap(
    state: &AppState,
    context: &VariantPreviewContext,
    now: OffsetDateTime,
) -> ApiResult<VariantGapStatus> {
    let ids = variant_artifact_ids(context);
    let mut artifacts = Vec::with_capacity(ids.len());
    let mut missing = context.preview_artifact_id.is_none();
    let mut primary_state = if context.preview_artifact_id.is_some() {
        PreviewArtifactState::Available
    } else {
        PreviewArtifactState::Missing
    };
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    for (role, id) in ids {
        let record = service
            .get_artifact(id)
            .await?
            .filter(|record| record.project_id == context.project_id);
        let inspected = inspect_artifact_record(state.artifact_store(), record, now);
        if role == PreviewArtifactRole::Preview
            || id == context.preview_artifact_id.unwrap_or(Uuid::nil())
        {
            primary_state = inspected.state;
        }
        if !inspected.state.is_available() {
            missing = true;
        }
        artifacts.push((role, id, inspected.state));
    }
    Ok(VariantGapStatus {
        missing,
        primary_state,
        artifacts,
    })
}

pub(crate) fn preview_url_for_variant(variant_id: Uuid) -> String {
    format!("/api/v1/design/variants/{variant_id}/preview")
}

pub(crate) fn preview_url_for_artifact(artifact_id: Uuid) -> String {
    format!("/api/v1/artifacts/{artifact_id}/preview")
}

fn sha256_from_record(record: &ArtifactRecord) -> ApiResult<Sha256Hash> {
    Sha256Hash::parse(&record.sha256).map_err(|_| ApiError::internal_error())
}

/// Builds a preview descriptor for an artifact (used by the raw artifact preview route).
pub(crate) async fn describe_artifact(
    state: &AppState,
    record: &ArtifactRecord,
    config: &PreviewConfig,
    now: OffsetDateTime,
) -> ApiResult<PreviewDescriptor> {
    let inspected = inspect_artifact_record(state.artifact_store(), Some(record.clone()), now);
    let (mime, sha256, size_bytes) = match &inspected.record {
        Some(current) => (
            Some(current.mime.clone()),
            Some(sha256_from_record(current)?),
            Some(current.size_bytes),
        ),
        None => (None, None, None),
    };
    Ok(PreviewDescriptor {
        project_id: ProjectId::from_uuid(record.project_id),
        study_id: None,
        variant_id: None,
        artifact_id: Some(ArtifactId::from_uuid(record.id)),
        role: None,
        state: inspected.state,
        mime,
        sha256,
        size_bytes,
        preview_url: Some(preview_url_for_artifact(record.id)),
        artifacts: Vec::new(),
        csp: build_preview_csp_metadata(),
        headers: preview_header_contract(),
        delivery: config.delivery(),
        preview_origin: config.preview_origin.clone(),
        live_preview: config.live_contract(),
        handoff_pending_rebuild: false,
        latest_rebuild: None,
    })
}

/// Builds a full preview descriptor for a design variant.
pub(crate) async fn describe_variant(
    state: &AppState,
    context: &VariantPreviewContext,
    config: &PreviewConfig,
    now: OffsetDateTime,
) -> ApiResult<PreviewDescriptor> {
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let mut descriptors = Vec::new();
    let mut primary_state = PreviewArtifactState::Missing;
    let mut primary_record = None;
    for (role, id) in variant_artifact_ids(context) {
        let record = service
            .get_artifact(id)
            .await?
            .filter(|record| record.project_id == context.project_id);
        let inspected = inspect_artifact_record(state.artifact_store(), record, now);
        let current = inspected.record.clone();
        let (mime, sha256, size_bytes) = match &current {
            Some(record) => (
                Some(record.mime.clone()),
                Some(sha256_from_record(record)?),
                Some(record.size_bytes),
            ),
            None => (None, None, None),
        };
        if role == PreviewArtifactRole::Preview {
            primary_state = inspected.state;
            primary_record.clone_from(&current);
        }
        descriptors.push(PreviewArtifactDescriptor {
            role,
            artifact_id: ArtifactId::from_uuid(id),
            state: inspected.state,
            mime,
            sha256,
            size_bytes,
            preview_url: Some(if role == PreviewArtifactRole::Preview {
                preview_url_for_variant(context.variant_id)
            } else {
                preview_url_for_artifact(id)
            }),
        });
    }
    let (mime, sha256, size_bytes) = match &primary_record {
        Some(record) => (
            Some(record.mime.clone()),
            Some(sha256_from_record(record)?),
            Some(record.size_bytes),
        ),
        None => (None, None, None),
    };
    let handoff_pending: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM design_handoffs \
         WHERE project_id = $1 AND variant_id = $2 AND pending_rebuild)",
    )
    .bind(context.project_id)
    .bind(context.variant_id)
    .fetch_one(state.pool())
    .await
    .map_err(|error| crate::api::http::database_error(&error))?;
    let latest_rebuild = super::rebuild::latest_job_view(state.pool(), context.variant_id).await?;
    Ok(PreviewDescriptor {
        project_id: ProjectId::from_uuid(context.project_id),
        study_id: Some(DesignStudyId::from_uuid(context.study_id)),
        variant_id: Some(DesignVariantId::from_uuid(context.variant_id)),
        artifact_id: context.preview_artifact_id.map(ArtifactId::from_uuid),
        role: Some(PreviewArtifactRole::Preview),
        state: primary_state,
        mime,
        sha256,
        size_bytes,
        preview_url: Some(preview_url_for_variant(context.variant_id)),
        artifacts: descriptors,
        csp: build_preview_csp_metadata(),
        headers: preview_header_contract(),
        delivery: config.delivery(),
        preview_origin: config.preview_origin.clone(),
        live_preview: config.live_contract(),
        handoff_pending_rebuild: handoff_pending,
        latest_rebuild,
    })
}

/// Rendered preview response payload before HTTP headers are attached.
#[derive(Debug, Clone)]
pub(crate) struct PreviewPayload {
    pub status: StatusCode,
    pub content_type: &'static str,
    pub state: PreviewArtifactState,
    pub body: Vec<u8>,
}

/// Safe, helpful HTML page served when a preview artifact is missing/corrupt/unavailable.
pub(crate) fn placeholder_payload(state: PreviewArtifactState) -> PreviewPayload {
    let label = state.as_str();
    let body = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>Preview unavailable</title></head><body><main>\
         <h1>Preview unavailable</h1>\
         <p>This design preview artifact is currently unavailable ({label}).</p>\
         <p>Request a rebuild from Design Studio to regenerate sanitized preview artifacts.</p>\
         </main></body></html>"
    );
    PreviewPayload {
        status: StatusCode::OK,
        content_type: "text/html; charset=utf-8",
        state,
        body: body.into_bytes(),
    }
}

fn map_read_error(error: &crate::artifacts::ArtifactStoreError) -> PreviewArtifactState {
    match error {
        crate::artifacts::ArtifactStoreError::Io(io)
            if io.kind() == std::io::ErrorKind::NotFound =>
        {
            PreviewArtifactState::Missing
        }
        _ => PreviewArtifactState::Corrupt,
    }
}

/// Re-sanitizes and renders preview bytes from an inspected artifact (defense in depth).
pub(crate) fn render_preview_payload(
    store: &ArtifactStore,
    inspected: &InspectedArtifact,
) -> PreviewPayload {
    if !inspected.state.is_available() {
        return placeholder_payload(inspected.state);
    }
    let Some(record) = inspected.record.as_ref() else {
        return placeholder_payload(PreviewArtifactState::Missing);
    };
    let mime = record.mime.to_ascii_lowercase();
    match mime.as_str() {
        "text/html" => sanitize_text_preview(
            store,
            record,
            PreviewSanitizeKind::Html,
            "text/html; charset=utf-8",
        ),
        "text/css" => sanitize_text_preview(
            store,
            record,
            PreviewSanitizeKind::Css,
            "text/css; charset=utf-8",
        ),
        "image/svg+xml" => sanitize_text_preview(
            store,
            record,
            PreviewSanitizeKind::Svg,
            "image/svg+xml; charset=utf-8",
        ),
        "image/png" => image_preview(store, record, "image/png"),
        "image/jpeg" => image_preview(store, record, "image/jpeg"),
        "image/webp" => image_preview(store, record, "image/webp"),
        _ => placeholder_payload(PreviewArtifactState::Unsupported),
    }
}

#[derive(Debug, Clone, Copy)]
enum PreviewSanitizeKind {
    Html,
    Css,
    Svg,
}

fn sanitize_text_preview(
    store: &ArtifactStore,
    record: &ArtifactRecord,
    kind: PreviewSanitizeKind,
    content_type: &'static str,
) -> PreviewPayload {
    if record.size_bytes > MAX_PREVIEW_DOCUMENT_BYTES {
        return placeholder_payload(PreviewArtifactState::TooLarge);
    }
    let bytes = match store.read_blob_verified(
        &record.storage_key,
        &record.sha256,
        Some(record.size_bytes),
    ) {
        Ok(bytes) => bytes,
        Err(error) => return placeholder_payload(map_read_error(&error)),
    };
    if bytes.len() as u64 > MAX_PREVIEW_DOCUMENT_BYTES {
        return placeholder_payload(PreviewArtifactState::TooLarge);
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return placeholder_payload(PreviewArtifactState::Corrupt);
    };
    let outcome = match kind {
        PreviewSanitizeKind::Html => sanitize_html(&text, DEFAULT_SANITIZER_MAX_BYTES),
        PreviewSanitizeKind::Css => sanitize_css(&text, DEFAULT_SANITIZER_MAX_BYTES),
        PreviewSanitizeKind::Svg => sanitize_svg(&text, DEFAULT_SANITIZER_MAX_BYTES),
    };
    match outcome {
        Ok(outcome) => PreviewPayload {
            status: StatusCode::OK,
            content_type,
            state: PreviewArtifactState::Available,
            body: outcome.output.into_bytes(),
        },
        Err(_) => placeholder_payload(PreviewArtifactState::TooLarge),
    }
}

fn image_preview(
    store: &ArtifactStore,
    record: &ArtifactRecord,
    content_type: &'static str,
) -> PreviewPayload {
    if record.size_bytes > MAX_PREVIEW_IMAGE_BYTES {
        return placeholder_payload(PreviewArtifactState::TooLarge);
    }
    match store.read_blob_verified(&record.storage_key, &record.sha256, Some(record.size_bytes)) {
        Ok(bytes) if bytes.len() as u64 <= MAX_PREVIEW_IMAGE_BYTES => PreviewPayload {
            status: StatusCode::OK,
            content_type,
            state: PreviewArtifactState::Available,
            body: bytes,
        },
        Ok(_) => placeholder_payload(PreviewArtifactState::TooLarge),
        Err(error) => placeholder_payload(map_read_error(&error)),
    }
}

/// Attaches the exact restrictive preview security headers to a rendered payload.
pub(crate) fn build_preview_response(payload: PreviewPayload) -> ApiResult<Response> {
    let length = payload.body.len().to_string();
    let state_value =
        HeaderValue::from_str(payload.state.as_str()).map_err(|_| ApiError::internal_error())?;
    let mut response = Response::builder()
        .status(payload.status)
        .header(header::CONTENT_TYPE, payload.content_type)
        .header(header::CONTENT_DISPOSITION, "inline")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_SECURITY_POLICY, RENDER_PREVIEW_CSP)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        )
        .header(HeaderName::from_static("referrer-policy"), "no-referrer")
        .header(
            HeaderName::from_static("x-atrium-preview-state"),
            state_value,
        )
        .header(header::CONTENT_LENGTH, length)
        .body(Body::from(payload.body))
        .map_err(|_| ApiError::internal_error())?;
    // Ensure stored/dynamic metadata can never replace the fixed CSP header value.
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(RENDER_PREVIEW_CSP),
    );
    Ok(response)
}
