//! Worker visual proof round upload route (P5-06).
//!
//! `POST /api/v1/worker/runs/{run_id}/proof-rounds` accepts bounded multipart proof bundles from
//! an active worker lease:
//!
//! - `metadata` JSON part ([`ProofRoundUploadMetadata`]) must precede artifact file parts;
//! - `command_id`, `lease_id` and `lease_token` form fields authenticate the active lease/command;
//! - one file part per manifest artifact (`part_name`), streamed into the P4-01 content-addressed
//!   artifact store with MIME/size/secret-scan caps;
//! - optional `Idempotency-Key` header (same key + payload returns the cached round without
//!   duplicating artifacts/rounds/events; a different payload returns `409 idempotency_conflict`).
//!
//! Agent-token authentication, worker/project binding, lease ownership/expiry and run/task/capture
//! link checks are re-validated before any mutation and again under a row lock when the proof round
//! is created. Proof evidence never alters verify/review/merge state.

use std::collections::HashMap;

use atrium_contracts::HEADER_IDEMPOTENCY_KEY;
use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::capture::{CaptureKind, RoundArtifactKind};
use atrium_contracts::proof::{
    MAX_PROOF_METADATA_BYTES, ProofRoundUploadMetadata, proof_annotation_issues,
};
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::multipart::Field;
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, header};
use axum::response::Response;
use axum::routing::post;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{
    body_validation_failed, json_ok, malformed_body_error, parse_path_uuid,
    payload_too_large_error, unsupported_media_type_error, validation_failed_error,
};
use crate::artifacts::{
    ArtifactInspectionError, ArtifactService, ArtifactStoreError, StagedUpload, detect_upload_mime,
    validate_filename,
};
use crate::audit::redact_log_message;
use crate::auth::{Principal, RateLimitPolicy, RequestContext};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::grant::Check;
use crate::tokens::principal_has_any_scope;
use crate::visual::ProofRoundArtifactInput;
use crate::visual::evidence::{self, ProofFiles};
use crate::visual::media::visual_config;
use crate::visual::repo::{self, IdempotencyBegin};
use crate::visual_proof::service::{
    self, NewWorkerProofRoundInput, create_worker_proof_round_in_tx,
    validate_worker_proof_upload_context,
};

const MAX_FORM_FIELD_BYTES: usize = 1024;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const PROOF_UPLOAD_WINDOW_DEFAULT: i64 = 3600;

/// Returns the worker proof upload router merged by [`crate::worker_api::router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/worker/runs/{run_id}/proof-rounds",
            post(upload_proof_round),
        )
        .layer(DefaultBodyLimit::disable())
}

fn storage_error(error: &ArtifactStoreError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "proof artifact storage operation failed"
    );
    ApiError::new(
        ErrorCode::DependencyUnavailable,
        "Artifact storage is temporarily unavailable.",
    )
    .with_retry_after_ms(1_000)
}

fn inspection_error(error: ArtifactInspectionError) -> ApiError {
    match error {
        ArtifactInspectionError::TooLarge { max_bytes } => payload_too_large_error(max_bytes),
        ArtifactInspectionError::UnsupportedMediaType => ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Artifact media type is not supported.",
        ),
        ArtifactInspectionError::MalformedMedia(_) => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "invalid_media",
                "Artifact media is malformed.",
            )])
        }
        ArtifactInspectionError::MediaLimit(_) => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "out_of_range",
                "Artifact media exceeds configured limits.",
            )])
        }
        ArtifactInspectionError::SecretDetected => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "secret_detected",
                "Artifact contains secrets and was rejected.",
            )])
        }
        ArtifactInspectionError::Io => {
            tracing::error!("proof artifact inspection IO failed");
            ApiError::new(
                ErrorCode::DependencyUnavailable,
                "Artifact storage is temporarily unavailable.",
            )
            .with_retry_after_ms(1_000)
        }
    }
}

fn multipart_error() -> ApiError {
    ApiError::new(ErrorCode::MalformedRequest, "Malformed multipart request.")
}

fn validation_issue(path: &str, code: &str, message: &str) -> ApiError {
    body_validation_failed(vec![ValidationIssue::body(path, code, message)])
}

fn parse_uuid_field(raw: Option<&String>, path: &str) -> ApiResult<Uuid> {
    let Some(raw) = raw else {
        return Err(validation_issue(path, "required", "Field is required."));
    };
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

fn parse_idempotency_key(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(HEADER_IDEMPOTENCY_KEY) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )])
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 || trimmed.chars().any(char::is_control)
    {
        return Err(body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )]));
    }
    Ok(Some(trimmed.to_owned()))
}

async fn read_bounded_field(mut field: Field<'_>, max_bytes: u64) -> ApiResult<Vec<u8>> {
    let mut data = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|_| multipart_error())? {
        let next_len = data.len().saturating_add(chunk.len());
        if u64::try_from(next_len).unwrap_or(u64::MAX) > max_bytes {
            return Err(payload_too_large_error(max_bytes));
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

async fn read_utf8_field(field: Field<'_>, max_bytes: u64) -> ApiResult<String> {
    let bytes = read_bounded_field(field, max_bytes).await?;
    String::from_utf8(bytes).map_err(|_| multipart_error())
}

struct ParsedProofUpload {
    metadata: ProofRoundUploadMetadata,
    fields: HashMap<String, String>,
    files: HashMap<String, StagedUpload>,
}

fn append_staged_chunk(
    state: &AppState,
    staged: &mut StagedUpload,
    cap_hint: &mut Option<u64>,
    sniff: &mut Vec<u8>,
    total_file_bytes: &mut u64,
    chunk: &[u8],
) -> ApiResult<()> {
    let config = state.artifact_store().config();
    if cap_hint.is_none() && sniff.len() < STREAM_CHUNK_BYTES {
        let remaining = STREAM_CHUNK_BYTES - sniff.len();
        sniff.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
        if let Some(mime) = detect_upload_mime(sniff) {
            *cap_hint = Some(config.effective_max_bytes(mime));
        }
    }
    let limit = cap_hint.unwrap_or(config.max_bytes);
    let next_file = staged
        .size_bytes()
        .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
    if next_file > limit {
        return Err(payload_too_large_error(limit));
    }
    let next_total =
        total_file_bytes.saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
    if next_total > config.max_bytes {
        return Err(payload_too_large_error(config.max_bytes));
    }
    staged
        .append(chunk)
        .map_err(|error| storage_error(&error))?;
    *total_file_bytes = next_total;
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn parse_proof_multipart(state: &AppState, request: Request) -> ApiResult<ParsedProofUpload> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !content_type.starts_with("multipart/form-data") {
        return Err(unsupported_media_type_error());
    }
    let config = state.artifact_store().config();
    let max_body = config
        .request_body_cap(config.max_bytes)
        .saturating_add(MAX_PROOF_METADATA_BYTES);
    if let Some(length) = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        && length > max_body
    {
        return Err(payload_too_large_error(config.max_bytes));
    }
    let mut multipart = Multipart::from_request(request, state)
        .await
        .map_err(|_| multipart_error())?;
    let mut metadata: Option<ProofRoundUploadMetadata> = None;
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut files: HashMap<String, StagedUpload> = HashMap::new();
    let mut total_file_bytes = 0_u64;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| multipart_error())?
    {
        let Some(name) = field.name().map(str::to_owned) else {
            return Err(multipart_error());
        };
        match name.as_str() {
            "metadata" => {
                if metadata.is_some() {
                    return Err(validation_issue(
                        "/metadata",
                        "duplicate",
                        "Only one metadata part is allowed.",
                    ));
                }
                let bytes = read_bounded_field(field, MAX_PROOF_METADATA_BYTES).await?;
                let parsed: ProofRoundUploadMetadata =
                    serde_json::from_slice(&bytes).map_err(|_| malformed_body_error())?;
                metadata = Some(parsed);
            }
            "command_id" | "lease_id" | "lease_token" => {
                if fields.contains_key(&name) {
                    return Err(validation_issue(
                        &format!("/{name}"),
                        "duplicate",
                        "Only one form field is allowed.",
                    ));
                }
                let value = read_utf8_field(field, MAX_FORM_FIELD_BYTES as u64).await?;
                fields.insert(name, value);
            }
            _ => {
                let Some(meta) = metadata.as_ref() else {
                    return Err(validation_issue(
                        "/metadata",
                        "required",
                        "The metadata part must precede artifact file parts.",
                    ));
                };
                if !meta
                    .artifacts
                    .iter()
                    .any(|artifact| artifact.part_name == name)
                {
                    return Err(validation_issue(
                        &format!("/{name}"),
                        "unknown_field",
                        "Unknown artifact part name.",
                    ));
                }
                if files.contains_key(&name) {
                    return Err(validation_issue(
                        &format!("/{name}"),
                        "duplicate",
                        "Only one file part per artifact is allowed.",
                    ));
                }
                let mut staged = state
                    .artifact_store()
                    .stage_upload()
                    .map_err(|error| storage_error(&error))?;
                let mut cap_hint = None;
                let mut sniff = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|_| {
                    let config = state.artifact_store().config();
                    payload_too_large_error(config.max_bytes)
                })? {
                    append_staged_chunk(
                        state,
                        &mut staged,
                        &mut cap_hint,
                        &mut sniff,
                        &mut total_file_bytes,
                        &chunk,
                    )?;
                }
                files.insert(name, staged);
            }
        }
    }
    let Some(metadata) = metadata else {
        return Err(validation_issue(
            "/metadata",
            "required",
            "A metadata JSON part is required.",
        ));
    };
    metadata.validate().map_err(validation_failed_error)?;
    for (index, artifact) in metadata.artifacts.iter().enumerate() {
        if !files.contains_key(&artifact.part_name) {
            return Err(validation_issue(
                &format!("/artifacts/{index}/part_name"),
                "required",
                "Artifact file part is missing.",
            ));
        }
    }
    Ok(ParsedProofUpload {
        metadata,
        fields,
        files,
    })
}

struct PreparedArtifact {
    kind: RoundArtifactKind,
    duration_ms: Option<u64>,
    part_name: String,
    filename: String,
    kind_label: String,
    sha256: String,
    size_bytes: u64,
    staged: StagedUpload,
}

fn proof_mime_allowed(kind: RoundArtifactKind, mime: &str) -> bool {
    match kind {
        RoundArtifactKind::Screenshot
        | RoundArtifactKind::AnnotatedPng
        | RoundArtifactKind::ContactSheet => {
            matches!(mime, "image/png" | "image/jpeg" | "image/webp")
        }
        RoundArtifactKind::Video => matches!(mime, "video/mp4" | "video/webm"),
        RoundArtifactKind::Trace | RoundArtifactKind::Manifest => mime == "application/json",
    }
}

fn round_artifact_kind_label(kind: RoundArtifactKind) -> &'static str {
    match kind {
        RoundArtifactKind::AnnotatedPng => "annotated_png",
        RoundArtifactKind::Screenshot => "screenshot",
        RoundArtifactKind::Video => "video",
        RoundArtifactKind::ContactSheet => "contact_sheet",
        RoundArtifactKind::Trace => "trace",
        RoundArtifactKind::Manifest => "manifest",
    }
}

fn extension_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "application/json" => "json",
        _ => "bin",
    }
}

#[allow(clippy::too_many_lines)]
fn prepare_artifacts(
    state: &AppState,
    metadata: &ProofRoundUploadMetadata,
    mut files: HashMap<String, StagedUpload>,
) -> ApiResult<Vec<PreparedArtifact>> {
    let mut issues = Vec::new();
    let mut prepared = Vec::with_capacity(metadata.artifacts.len());
    for (index, descriptor) in metadata.artifacts.iter().enumerate() {
        let Some(mut staged) = files.remove(&descriptor.part_name) else {
            issues.push(ValidationIssue::body(
                format!("/artifacts/{index}/part_name"),
                "required",
                "Artifact file part is missing.",
            ));
            continue;
        };
        staged.finish().map_err(|error| storage_error(&error))?;
        let inspected = state
            .artifact_store()
            .inspect_staged(&staged)
            .map_err(inspection_error)?;
        if inspected.active_content || !proof_mime_allowed(descriptor.kind, inspected.mime) {
            return Err(ApiError::new(
                ErrorCode::UnsupportedMediaType,
                "Artifact media type is not allowed for this proof artifact kind.",
            ));
        }
        let sha256 = staged.content_hash();
        let size_bytes = staged.size_bytes();
        if let Some(expected) = descriptor.sha256.as_ref()
            && expected.as_str() != sha256
        {
            issues.push(ValidationIssue::body(
                format!("/artifacts/{index}/sha256"),
                "invalid_value",
                "Declared sha256 does not match the uploaded file.",
            ));
        }
        if let Some(expected) = descriptor.size_bytes
            && expected != size_bytes
        {
            issues.push(ValidationIssue::body(
                format!("/artifacts/{index}/size_bytes"),
                "invalid_value",
                "Declared size_bytes does not match the uploaded file.",
            ));
        }
        if let Some(expected) = descriptor.mime.as_deref()
            && expected != inspected.mime
        {
            issues.push(ValidationIssue::body(
                format!("/artifacts/{index}/mime"),
                "invalid_value",
                "Declared mime does not match the sniffed media type.",
            ));
        }
        let filename = match descriptor.filename.as_deref() {
            Some(raw) => match validate_filename(Some(raw)) {
                Ok(name) => name,
                Err(message) => {
                    issues.push(ValidationIssue::body(
                        format!("/artifacts/{index}/filename"),
                        "invalid_format",
                        message,
                    ));
                    display_filename(index, inspected.mime)
                }
            },
            None => display_filename(index, inspected.mime),
        };
        prepared.push(PreparedArtifact {
            kind: descriptor.kind,
            duration_ms: inspected.media.duration_ms,
            part_name: descriptor.part_name.clone(),
            filename,
            kind_label: round_artifact_kind_label(descriptor.kind).to_owned(),
            sha256,
            size_bytes,
            staged,
        });
    }
    if !issues.is_empty() {
        return Err(validation_failed_error(issues));
    }
    if !files.is_empty() {
        return Err(validation_issue(
            "/artifacts",
            "invalid_value",
            "Uploaded file parts do not match the metadata manifest.",
        ));
    }
    Ok(prepared)
}

fn validate_proof_timeline(
    metadata: &ProofRoundUploadMetadata,
    prepared: &[PreparedArtifact],
) -> ApiResult<()> {
    // The metadata validator already checked untimed round notes. V1 has no per-file target.
    let Some(index) = metadata
        .annotations
        .iter()
        .position(|note| note.time.is_some())
    else {
        return Ok(());
    };
    let mut visuals = prepared.iter().filter(|file| {
        matches!(
            file.kind,
            RoundArtifactKind::Video
                | RoundArtifactKind::Screenshot
                | RoundArtifactKind::AnnotatedPng
                | RoundArtifactKind::ContactSheet
        )
    });
    let (Some(video), None) = (
        visuals
            .next()
            .filter(|file| file.kind == RoundArtifactKind::Video),
        visuals.next(),
    ) else {
        return Err(validation_issue(
            &format!("/annotations/{index}/time"),
            "invalid_value",
            "Timecodes require a single proof video as the only visual artifact.",
        ));
    };
    let issues =
        proof_annotation_issues(&metadata.annotations, CaptureKind::Video, video.duration_ms);
    if !issues.is_empty() {
        return Err(validation_failed_error(issues));
    }
    Ok(())
}

fn display_filename(index: usize, mime: &str) -> String {
    format!("proof-{index}.{}", extension_for_mime(mime))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn proof_upload_request_hash(
    run_id: Uuid,
    metadata: &ProofRoundUploadMetadata,
    artifacts: &[PreparedArtifact],
) -> ApiResult<String> {
    let mut hasher = Sha256::new();
    hasher.update(b"proof-round:v1:");
    hasher.update(run_id.as_bytes());
    hasher.update(b"\nmetadata:");
    let metadata_bytes = serde_json::to_vec(metadata).map_err(|_| ApiError::internal_error())?;
    hasher.update(metadata_bytes);
    for artifact in artifacts {
        hasher.update(b"\nartifact:");
        hasher.update(artifact.part_name.as_bytes());
        hasher.update(b":");
        hasher.update(artifact.sha256.as_bytes());
        hasher.update(b":");
        hasher.update(artifact.size_bytes.to_string().as_bytes());
    }
    Ok(format!("sha256:{}", hex_lower(&hasher.finalize())))
}

fn proof_json_ok<T: serde::Serialize>(body: &T, replayed: bool) -> ApiResult<Response> {
    let mut response = json_ok(body, None)?;
    if replayed {
        response.headers_mut().insert(
            HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    Ok(response)
}

fn enforce_upload_rate_limit(state: &AppState, worker_id: Uuid) -> ApiResult<()> {
    let caps = &visual_config().caps;
    let policy = RateLimitPolicy::new(
        caps.max_uploads_per_window.max(1),
        time::Duration::seconds(
            i64::try_from(caps.upload_window_secs).unwrap_or(PROOF_UPLOAD_WINDOW_DEFAULT),
        ),
    );
    let key = format!("worker_proof_upload:{worker_id}");
    let now = state.auth().now();
    if let Err(exceeded) = state.auth().rate_limiter().check(&key, policy, now) {
        let retry_after_ms = exceeded.retry_after_ms();
        return Err(
            ApiError::new(ErrorCode::RateLimited, "Upload rate limit exceeded.")
                .with_retry_after_ms(retry_after_ms),
        );
    }
    state
        .auth()
        .rate_limiter()
        .record_failure(&key, policy, now);
    Ok(())
}

/// Worker proof round upload handler (`POST /api/v1/worker/runs/{run_id}/proof-rounds`).
///
/// # Errors
///
/// Returns typed API errors for auth/scope, lease/ownership, validation, capped uploads,
/// unsupported media, artifact/secret inspection, idempotency conflict or storage/database
/// failures. All errors use the shared envelope and never echo lease credentials or file content.
#[allow(clippy::too_many_lines)]
async fn upload_proof_round(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(run_id_raw): Path<String>,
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
    let run_id = parse_path_uuid(&run_id_raw)?;
    enforce_upload_rate_limit(&state, worker_uuid)?;
    let credential = super::http::worker_credential(&state, &principal, request.headers())?;
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let parsed = parse_proof_multipart(&state, request).await?;
    let ParsedProofUpload {
        metadata,
        fields,
        files,
    } = parsed;
    let command_id = parse_uuid_field(fields.get("command_id"), "/command_id")?;
    let lease_id = parse_uuid_field(fields.get("lease_id"), "/lease_id")?;
    let lease_token = fields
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
    let now = state.auth().now();
    super::http::check_command_teams(state.pool(), &principal, command_id).await?;
    let worker_ctx = validate_worker_proof_upload_context(
        state.pool(),
        worker_uuid,
        &principal.project_ids,
        run_id,
        command_id,
        lease_id,
        &lease_token,
        metadata.capture_id,
        now,
    )
    .await?;
    let sanitized_annotations = metadata
        .annotations
        .iter()
        .map(|annotation| service::sanitize_proof_annotation(annotation, worker_uuid, now))
        .collect::<ApiResult<Vec<_>>>()?;
    let prepared = prepare_artifacts(&state, &metadata, files)?;
    let request_hash = proof_upload_request_hash(run_id, &metadata, &prepared)?;
    let submission = service::sha256_hex(
        format!(
            "{request_hash}:{}",
            idempotency_key.as_deref().unwrap_or_default()
        )
        .as_bytes(),
    );
    let route = format!("POST /api/v1/worker/runs/{run_id}/proof-rounds");
    let actor_key = format!("worker:{worker_uuid}");
    let artifact_service =
        ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let mut upload = artifact_service
        .begin_worker_upload(
            command_id,
            worker_uuid,
            lease_id,
            &lease_token,
            now,
            Some(&credential),
        )
        .await?;
    if let Some(key) = idempotency_key.as_deref() {
        match repo::begin_idempotency_in_tx(
            &mut upload.tx,
            &actor_key,
            &route,
            key,
            &request_hash,
            state.auth().now(),
        )
        .await?
        {
            IdempotencyBegin::New => {}
            IdempotencyBegin::Replay { body, status, .. } => {
                let response: atrium_contracts::proof::ProofRoundUploadResponse =
                    serde_json::from_value(body).map_err(|_| {
                        crate::api::http::conflict_error("The proof receipt is incomplete.")
                    })?;
                if status != 200
                    || response.artifacts.len() != prepared.len()
                    || !response
                        .artifacts
                        .iter()
                        .zip(&prepared)
                        .all(|(stored, requested)| {
                            stored.kind == requested.kind
                                && stored.filename == requested.filename
                                && stored.sha256.as_str() == requested.sha256
                                && stored.size_bytes == requested.size_bytes
                        })
                {
                    return Err(crate::api::http::conflict_error(
                        "The proof receipt does not match the submission.",
                    ));
                }
                upload.evidence_expires_at = evidence::worker_proof(
                    upload.tx.as_mut(),
                    state.artifact_store(),
                    &worker_ctx,
                    &response,
                    &submission,
                    ProofFiles::Published,
                )
                .await?;
                upload.check(Check::Delivery).await?;
                return proof_json_ok(&response, true);
            }
            IdempotencyBegin::Conflict => {
                return Err(ApiError::new(
                    ErrorCode::IdempotencyConflict,
                    "Idempotency key was reused with a different request payload.",
                ));
            }
        }
    }
    // Existing receipts predate proof-relative timecodes. Only validate new submissions.
    validate_proof_timeline(&metadata, &prepared)?;
    let mut artifact_inputs = Vec::with_capacity(prepared.len());
    for artifact in prepared {
        let view = upload
            .stage(
                artifact.staged,
                &artifact.filename,
                Some(&artifact.kind_label),
                agent_token_id,
                Some(&context),
            )
            .await?;
        artifact_inputs.push(ProofRoundArtifactInput {
            kind: artifact.kind,
            artifact_id: view.artifact.id.as_uuid(),
        });
    }
    let final_now = state.auth().now();
    let response = create_worker_proof_round_in_tx(
        &mut upload.tx,
        NewWorkerProofRoundInput {
            project_id: worker_ctx.project_id,
            task_id: worker_ctx.task_id,
            run_id: worker_ctx.run_id,
            capture_id: worker_ctx.capture_id,
            worker_id: worker_uuid,
            command_id,
            lease_id,
            lease_token: &lease_token,
            agent_token_id,
            summary: metadata.summary.clone(),
            source_client: metadata.source_client.clone(),
            annotations: sanitized_annotations,
            artifacts: artifact_inputs,
            submission_sha256: &submission,
            context: &context,
            now: final_now,
        },
    )
    .await?;
    if let Some(key) = idempotency_key.as_deref() {
        let body = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        repo::complete_idempotency_in_tx(&mut upload.tx, &actor_key, &route, key, 200, &body)
            .await?;
    }
    upload.evidence_expires_at = evidence::worker_proof(
        upload.tx.as_mut(),
        state.artifact_store(),
        &worker_ctx,
        &response,
        &submission,
        ProofFiles::Staged,
    )
    .await?;
    upload.commit().await?;
    proof_json_ok(&response, false)
}
