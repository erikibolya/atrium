//! Transactional visual capture/proof/intake/comments/notifications/confirm/STOP services
//! (P5-02 / P5-07).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use atrium_contracts::capture::{
    Annotation, AnnotationShape, AnnotationTime, CaptureKind, CaptureSource, RoundArtifactKind,
    RoundKind,
};
use atrium_contracts::common::{ActorRef, CursorPage};
use atrium_contracts::domain::{TaskKind as WireTaskKind, TaskStatus as WireTaskStatus};
use atrium_contracts::ids::{
    AccountId, ArtifactId, CaptureId, ProjectId, RoundId, RunId, Sha256Hash, TaskId,
};
use atrium_contracts::tasks::TaskView;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue, sort_issues};
use atrium_contracts::visual::{
    CaptureListQuery, CapturePage, CaptureUploadMetadata, CaptureUploadResponse, CaptureView,
    CommentId, CommentListQuery, CommentPage, CommentTargetKind, CommentView, ConfirmProofRequest,
    ConfirmProofResponse, CreateCommentRequest, CreateRoundRequest, CreateTaskFromCaptureRequest,
    CreateTaskFromCaptureResponse, DerivationSummaryView, IntakeLinkKind, IntakeTaskLinkView,
    NeedsAttentionCountView, NeedsAttentionItemView, NeedsAttentionReason, NeedsAttentionView,
    NotificationCreatedPayload, NotificationKind, NotificationListQuery, NotificationPage,
    NotificationView, ProofCompareSummaryView, RoundListQuery, RoundPage, RoundView,
    StopTaskRequest, StopTaskResponse, UpdateCommentRequest, UploadPartMetadata,
    VisualConfirmationView,
};
use atrium_core::redaction::{RedactionConfig, bound_text};
use atrium_core::visual as core_visual;
use atrium_core::{TaskKind, TaskStatus};
use axum::http::HeaderValue;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, MutationCredential, record_audit_in_tx};
use crate::api::http::{
    CursorPosition, body_validation_failed, conflict_error, database_error, datetime_from_micros,
    datetime_from_timestamp, datetime_micros, decode_cursor, encode_cursor, forbidden_error,
    timestamp_from_datetime, validation_failed_error,
};
use crate::artifacts::ArtifactStoreError;
use crate::audit::{AuditActor, AuditRecord};
use crate::auth::RequestContext;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::model::{CancelTaskRequest, CreateTaskInput, QueueActor, TaskRecord};
use crate::queue::rows::{TASK_COLUMNS, map_task_row};
use crate::queue::{
    EnqueueRunTaskRequest, NewEvent, QueueError, TaskTransitionInput, append_event_in_tx,
    create_task_in_tx, enqueue_run_task_in_tx, lock_task_in_tx, transition_task_in_tx,
};
use crate::visual::media::{
    ParsedCaptureUpload, ScrubbedTraceDocument, detect_and_validate_media, parse_and_scrub_trace,
    visual_config,
};
use crate::visual::repo::{
    self, IdempotencyBegin, NewAnnotationRow, NewCaptureRow, NewRoundRow, RoundRow,
};

const MAX_NEEDS_ATTENTION_ITEMS: usize = 200;

/// Input for creating a bounded/redacted account notification idempotently.
#[derive(Debug, Clone)]
pub struct NewNotification {
    /// Destination account (own-only notifications; never another account unless generated for them).
    pub account_id: Uuid,
    /// Owning project reference when applicable.
    pub project_id: Option<Uuid>,
    /// Task reference when applicable.
    pub task_id: Option<Uuid>,
    /// Run reference when applicable.
    pub run_id: Option<Uuid>,
    /// Round reference when applicable.
    pub round_id: Option<Uuid>,
    /// Capture reference when applicable.
    pub capture_id: Option<Uuid>,
    /// Notification kind.
    pub kind: NotificationKind,
    /// Plain-text title (redacted/bounded before persistence).
    pub title: String,
    /// Plain-text summary (redacted/bounded before persistence).
    pub summary: String,
    /// Optional de-duplication key unique per account.
    pub dedupe_key: Option<String>,
    /// Creation timestamp.
    pub now: OffsetDateTime,
}

/// Outcome of a service call with idempotency replay metadata.
#[derive(Debug, Clone)]
pub struct ServiceOutcome<T> {
    /// Result value.
    pub value: T,
    /// True when returned from the idempotency cache without new state.
    pub replayed: bool,
}

fn validation_from_core(issues: Vec<core_visual::VisualIssue>) -> ApiError {
    let issues: Vec<ValidationIssue> = issues
        .into_iter()
        .map(|issue| ValidationIssue::body(issue.path, issue.code, issue.message))
        .collect();
    body_validation_failed(issues)
}

fn storage_error(error: &ArtifactStoreError) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "visual artifact storage operation failed"
    );
    ApiError::new(
        ErrorCode::DependencyUnavailable,
        "Artifact storage is temporarily unavailable.",
    )
    .with_retry_after_ms(1_000)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

fn sha256_prefixed(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

fn generated_filename(mime: &str, trace: bool) -> &'static str {
    if trace {
        return "capture-trace.json";
    }
    match mime {
        "image/png" => "capture.png",
        "image/jpeg" => "capture.jpg",
        "image/webp" => "capture.webp",
        "video/mp4" => "capture.mp4",
        "video/webm" => "capture.webm",
        "application/json" => "capture-trace.json",
        _ => "capture.bin",
    }
}

fn datetime_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(0)
}

fn actor_string(actor: &Actor<'_>) -> (ActorRef, String, String, Option<Uuid>) {
    let reference = ActorRef::user(actor.account_id.to_string());
    let (kind, id) = repo::actor_ref_columns(&reference);
    (reference, kind, id, Some(actor.account_id))
}

fn format_audit_actor(actor: &Actor<'_>) -> AuditActor {
    actor.audit_actor()
}

fn request_context_default() -> RequestContext {
    RequestContext {
        request_id: Uuid::now_v7(),
        ip_address: None,
        user_agent: None,
    }
}

/// Sanitizes a plain-text field by redacting secrets and bounding characters.
#[must_use]
pub fn sanitize_text(value: &str, max_chars: usize) -> String {
    let redaction = RedactionConfig::default();
    core_visual::sanitize_plain_text(value, max_chars, &redaction)
}

fn validate_metadata_for_config(
    metadata: &CaptureUploadMetadata,
    caps: &core_visual::VisualCaps,
) -> ApiResult<()> {
    metadata.validate().map_err(body_validation_failed)?;
    let mut issues = Vec::new();
    for issue in core_visual::media_cap_issues(
        metadata.media.width,
        metadata.media.height,
        metadata.kind == CaptureKind::Video,
        metadata.media.duration_ms,
        metadata.media.fps,
        metadata.media.frame_count,
        caps,
    ) {
        issues.push(ValidationIssue::body(issue.path, issue.code, issue.message));
    }
    let note_lengths: Vec<usize> = metadata
        .annotations
        .iter()
        .map(|annotation| {
            annotation
                .note
                .as_deref()
                .map_or(0, |note| note.chars().count())
        })
        .collect();
    for issue in core_visual::annotation_cap_issues(
        metadata.annotations.len(),
        &note_lengths,
        metadata
            .summary
            .as_deref()
            .map(|summary| summary.chars().count()),
        caps,
    ) {
        issues.push(ValidationIssue::body(issue.path, issue.code, issue.message));
    }
    if !issues.is_empty() {
        sort_issues(&mut issues);
        return Err(validation_failed_error(issues));
    }
    Ok(())
}

fn upload_request_hash(
    metadata: &CaptureUploadMetadata,
    upload: &ParsedCaptureUpload,
) -> ApiResult<String> {
    let metadata_bytes = serde_json::to_vec(metadata).map_err(|_| ApiError::internal_error())?;
    let mut hasher = Sha256::new();
    hasher.update(metadata_bytes);
    hasher.update(b"\nmedia:");
    if let Some(media) = &upload.media {
        hasher.update(sha256_hex(media).as_bytes());
        hasher.update(b":");
        hasher.update(media.len().to_string().as_bytes());
    } else {
        hasher.update(b"none");
    }
    hasher.update(b"\ntrace:");
    if let Some(trace) = &upload.trace {
        hasher.update(sha256_hex(trace).as_bytes());
        hasher.update(b":");
        hasher.update(trace.len().to_string().as_bytes());
    } else {
        hasher.update(b"none");
    }
    Ok(format!("sha256:{}", hex_lower(&hasher.finalize())))
}

fn json_request_hash<T: Serialize>(value: &T) -> ApiResult<String> {
    let bytes = serde_json::to_vec(value).map_err(|_| ApiError::internal_error())?;
    Ok(sha256_prefixed(&bytes))
}

fn idempotency_actor_key(actor: &Actor<'_>) -> String {
    format!("account:{}", actor.account_id)
}

async fn begin_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    route: &str,
    key: Option<&str>,
    request_hash: &str,
    now: OffsetDateTime,
) -> ApiResult<Option<IdempotencyBegin>> {
    let Some(key) = key else {
        return Ok(None);
    };
    let actor_key = idempotency_actor_key(actor);
    let begin =
        repo::begin_idempotency_in_tx(tx, &actor_key, route, key, request_hash, now).await?;
    match begin {
        IdempotencyBegin::Conflict => Err(ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different request payload.",
        )),
        other => Ok(Some(other)),
    }
}

async fn complete_idempotency<T: Serialize>(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    route: &str,
    key: Option<&str>,
    body: &T,
) -> ApiResult<()> {
    let Some(key) = key else {
        return Ok(());
    };
    let value = serde_json::to_value(body).map_err(|_| ApiError::internal_error())?;
    let actor_key = idempotency_actor_key(actor);
    repo::complete_idempotency_in_tx(tx, &actor_key, route, key, 200, &value).await
}

fn decode_replay<T: serde::de::DeserializeOwned>(
    begin: Option<IdempotencyBegin>,
) -> ApiResult<Option<T>> {
    match begin {
        Some(IdempotencyBegin::Replay { body, .. }) => serde_json::from_value(body)
            .map(Some)
            .map_err(|_| ApiError::internal_error()),
        Some(IdempotencyBegin::New) | None => Ok(None),
        Some(IdempotencyBegin::Conflict) => Err(ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different request payload.",
        )),
    }
}

fn capture_kind_str(kind: CaptureKind) -> &'static str {
    match kind {
        CaptureKind::Screenshot => "screenshot",
        CaptureKind::Video => "video",
        CaptureKind::Trace => "trace",
    }
}

fn capture_source_str(source: CaptureSource) -> &'static str {
    match source {
        CaptureSource::Extension => "extension",
        CaptureSource::Desktop => "desktop",
        CaptureSource::AgentProof => "agent_proof",
    }
}

fn round_kind_str(kind: RoundKind) -> &'static str {
    match kind {
        RoundKind::Intake => "intake",
        RoundKind::Proof => "proof",
        RoundKind::Revision => "revision",
    }
}

fn core_round_kind(kind: RoundKind) -> core_visual::VisualRoundKind {
    match kind {
        RoundKind::Intake => core_visual::VisualRoundKind::Intake,
        RoundKind::Proof => core_visual::VisualRoundKind::Proof,
        RoundKind::Revision => core_visual::VisualRoundKind::Revision,
    }
}

fn round_row_to_chain_item(row: &RoundRow) -> core_visual::RoundChainItem {
    core_visual::RoundChainItem {
        id: row.id.to_string(),
        task_id: row.task_id.map(|id| id.to_string()),
        kind: core_round_kind(row.kind),
        round_number: row.round_number,
        previous_round_id: row.previous_round_id.map(|id| id.to_string()),
        created_at_ms: datetime_millis(row.created_at),
    }
}

#[allow(clippy::type_complexity)]
fn annotation_parts(
    annotation: &Annotation,
) -> ApiResult<(String, Value, Value, Option<i64>, Option<i64>, Option<i64>)> {
    let (shape_type, geometry) = match &annotation.shape {
        AnnotationShape::Rectangle { .. } => (
            "rectangle",
            serde_json::to_value(&annotation.shape).map_err(|_| ApiError::internal_error())?,
        ),
        AnnotationShape::Ellipse { .. } => (
            "ellipse",
            serde_json::to_value(&annotation.shape).map_err(|_| ApiError::internal_error())?,
        ),
        AnnotationShape::Arrow { .. } => (
            "arrow",
            serde_json::to_value(&annotation.shape).map_err(|_| ApiError::internal_error())?,
        ),
        AnnotationShape::Freehand { .. } => (
            "freehand",
            serde_json::to_value(&annotation.shape).map_err(|_| ApiError::internal_error())?,
        ),
        AnnotationShape::Pin { .. } => (
            "pin",
            serde_json::to_value(&annotation.shape).map_err(|_| ApiError::internal_error())?,
        ),
    };
    let style = serde_json::to_value(&annotation.style).map_err(|_| ApiError::internal_error())?;
    let (at, start, end) = match &annotation.time {
        None => (None, None, None),
        Some(AnnotationTime::Point(point)) => (
            Some(i64::try_from(point.at_ms).map_err(|_| ApiError::internal_error())?),
            None,
            None,
        ),
        Some(AnnotationTime::Range(range)) => (
            None,
            Some(i64::try_from(range.start_ms).map_err(|_| ApiError::internal_error())?),
            Some(i64::try_from(range.end_ms).map_err(|_| ApiError::internal_error())?),
        ),
    };
    Ok((shape_type.to_owned(), geometry, style, at, start, end))
}

/// Creates a capture + immutable round + annotations (+ trace metadata) from a multipart upload.
///
/// # Errors
///
/// Returns validation/not-found/conflict/payload errors or database/storage errors.
#[allow(clippy::too_many_lines)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_capture_upload(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    task_override: Option<Uuid>,
    upload: ParsedCaptureUpload,
    idempotency_key: Option<String>,
    route: &str,
    now: OffsetDateTime,
) -> ApiResult<ServiceOutcome<CaptureUploadResponse>> {
    let config = visual_config();
    let caps = &config.caps;
    validate_metadata_for_config(&upload.metadata, caps)?;
    let metadata = upload.metadata.clone();
    if metadata.source == CaptureSource::AgentProof {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/source",
            "invalid_value",
            "Agent proof captures use the worker proof route.",
        )]));
    }
    let round_kind = atrium_contracts::visual::human_submit_round_kind(metadata.round_kind)
        .map_err(|issue| body_validation_failed(vec![issue]))?;
    if let (Some(route_task), Some(meta_task)) = (task_override, metadata.task_id)
        && route_task != meta_task.as_uuid()
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/task_id",
            "conflict",
            "Metadata task_id must match the route task.",
        )]));
    }
    let task_id = task_override.or(metadata.task_id.map(TaskId::as_uuid));
    let run_id = metadata.run_id.map(RunId::as_uuid);
    if run_id.is_some() && task_id.is_none() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/task_id",
            "required",
            "run_id requires task_id.",
        )]));
    }

    let request_hash = upload_request_hash(&metadata, &upload)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let begin = begin_idempotency(
        &mut tx,
        actor,
        route,
        idempotency_key.as_deref(),
        &request_hash,
        now,
    )
    .await?;
    if let Some(cached) = decode_replay::<CaptureUploadResponse>(begin)? {
        tx.rollback()
            .await
            .map_err(|error| database_error(&error))?;
        return Ok(ServiceOutcome {
            value: cached,
            replayed: true,
        });
    }

    // Validate task/run links in the same project (hidden cross-project links are 404).
    if let Some(task_id) = task_id {
        let task_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(task_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
        if task_project != Some(project_id) {
            return Err(ApiError::not_found());
        }
    }
    if let Some(run_id) = run_id {
        let row = sqlx::query("SELECT r.task_id, t.project_id FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = $1")
            .bind(run_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let Some(row) = row else {
            return Err(ApiError::not_found());
        };
        let run_task: Uuid = row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?;
        let run_project: Uuid = row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?;
        if run_project != project_id || Some(run_task) != task_id {
            return Err(ApiError::not_found());
        }
    }

    let redaction = RedactionConfig::default();
    // Validate and scrub trace first (before storing any blob).
    let scrubbed_trace: Option<ScrubbedTraceDocument> = match &upload.trace {
        Some(bytes) => Some(parse_and_scrub_trace(bytes, caps, &redaction)?),
        None => None,
    };
    let trace_fallback = metadata.kind == CaptureKind::Trace && upload.media.is_none();
    let media_bytes: Vec<u8>;
    let media_mime: String;
    let media_width: u32;
    let media_height: u32;
    if let Some(bytes) = &upload.media {
        let detected = detect_and_validate_media(
            metadata.kind,
            metadata.media.width,
            metadata.media.height,
            bytes,
            config,
        )?;
        media_mime = detected.mime;
        media_width = detected.width;
        media_height = detected.height;
        media_bytes = bytes.clone();
    } else if trace_fallback {
        let trace = scrubbed_trace.as_ref().ok_or_else(|| {
            body_validation_failed(vec![ValidationIssue::body(
                "/trace",
                "required",
                "Trace part is required.",
            )])
        })?;
        media_mime = "application/json".to_owned();
        media_width = metadata.media.width.max(1);
        media_height = metadata.media.height.max(1);
        media_bytes = trace.canonical_bytes.clone();
    } else {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/media",
            "required",
            "A media file part is required.",
        )]));
    }
    if metadata.kind == CaptureKind::Trace && scrubbed_trace.is_none() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/trace",
            "required",
            "A trace JSON part is required for trace captures.",
        )]));
    }

    let sanitized_summary = metadata
        .summary
        .as_deref()
        .map(|text| sanitize_text(text, caps.max_text_chars));
    let sanitized_url = metadata
        .url
        .as_deref()
        .map(|text| sanitize_text(text, 4096));
    let sanitized_page_title = metadata
        .page_title
        .as_deref()
        .map(|text| sanitize_text(text, 1000));
    let sanitized_source_client = metadata
        .source_client
        .as_deref()
        .map(|text| sanitize_text(text, 64));
    let (created_by, created_by_kind, created_by_id, created_by_account_id) = actor_string(actor);
    let now_ts = timestamp_from_datetime(now)?;
    let mut sanitized_annotations = Vec::with_capacity(metadata.annotations.len());
    for annotation in &metadata.annotations {
        let mut annotation = annotation.clone();
        annotation.note = annotation
            .note
            .as_deref()
            .map(|note| sanitize_text(note, caps.max_text_chars));
        annotation.author = Some(created_by.clone());
        annotation.created_at = Some(now_ts);
        sanitized_annotations.push(annotation);
    }

    let capture_id = Uuid::now_v7();
    let round_id = Uuid::now_v7();
    let media_artifact_id = Uuid::now_v7();
    let media_sha_hex = sha256_hex(&media_bytes);
    let media_storage_key = state
        .artifact_store()
        .store_blob(&media_sha_hex, &media_bytes)
        .map_err(|error| storage_error(&error))?;
    let media_sha_prefixed = format!("sha256:{media_sha_hex}");
    let media_size = u64::try_from(media_bytes.len()).map_err(|_| ApiError::internal_error())?;

    let trace_artifact_id = if let Some(trace) = &scrubbed_trace {
        if trace_fallback {
            Some(media_artifact_id)
        } else {
            let trace_id = Uuid::now_v7();
            let trace_hex = sha256_hex(&trace.canonical_bytes);
            let trace_key = state
                .artifact_store()
                .store_blob(&trace_hex, &trace.canonical_bytes)
                .map_err(|error| storage_error(&error))?;
            let trace_size = u64::try_from(trace.canonical_bytes.len())
                .map_err(|_| ApiError::internal_error())?;
            repo::insert_artifact_in_tx(
                &mut tx,
                trace_id,
                project_id,
                task_id,
                run_id,
                Some(actor.account_id),
                generated_filename("application/json", true),
                "application/json",
                trace_size,
                &format!("sha256:{trace_hex}"),
                &trace_key,
                "capture_trace",
                now,
            )
            .await?;
            Some(trace_id)
        }
    } else {
        None
    };

    let media_artifact_kind = if trace_fallback {
        "capture_trace"
    } else {
        "capture_media"
    };
    repo::insert_artifact_in_tx(
        &mut tx,
        media_artifact_id,
        project_id,
        task_id,
        run_id,
        Some(actor.account_id),
        generated_filename(&media_mime, trace_fallback),
        &media_mime,
        media_size,
        &media_sha_prefixed,
        &media_storage_key,
        media_artifact_kind,
        now,
    )
    .await?;

    // Allocate round number under the task row lock.
    let (round_number, previous_round_id) = if let Some(task_id) = task_id {
        let locked = repo::lock_task_row(tx.as_mut(), task_id).await?;
        if locked != Some(project_id) {
            return Err(ApiError::not_found());
        }
        match repo::latest_round_number_for_task(tx.as_mut(), task_id).await? {
            Some((number, id)) => (number.saturating_add(1), Some(id)),
            None => (1, None),
        }
    } else {
        (1, None)
    };

    repo::insert_capture_in_tx(
        &mut tx,
        &NewCaptureRow {
            id: capture_id,
            project_id,
            task_id,
            run_id,
            round_id,
            kind: metadata.kind,
            source: metadata.source,
            url: sanitized_url,
            page_title: sanitized_page_title,
            viewport: metadata.viewport.clone(),
            media_artifact_id,
            media_width,
            media_height,
            duration_ms: metadata.media.duration_ms,
            fps: metadata.media.fps,
            frame_count: metadata.media.frame_count,
            trace_artifact_id,
            summary: sanitized_summary.clone(),
            source_client: sanitized_source_client.clone(),
            created_by_kind: created_by_kind.clone(),
            created_by_id: created_by_id.clone(),
            created_by_account_id,
            created_at: now,
        },
    )
    .await?;

    repo::insert_round_in_tx(
        &mut tx,
        &NewRoundRow {
            id: round_id,
            project_id,
            task_id,
            run_id,
            capture_id,
            kind: round_kind,
            round_number,
            previous_round_id,
            summary: sanitized_summary.clone(),
            source_client: sanitized_source_client.clone(),
            created_by_kind: created_by_kind.clone(),
            created_by_id: created_by_id.clone(),
            created_by_account_id,
            created_at: now,
        },
    )
    .await?;

    for (ordinal, annotation) in sanitized_annotations.iter().enumerate() {
        let (shape_type, geometry, style, at, start, end) = annotation_parts(annotation)?;
        repo::insert_annotation_in_tx(
            &mut tx,
            &NewAnnotationRow {
                id: annotation.id.as_uuid(),
                capture_id,
                round_id,
                ordinal: i32::try_from(ordinal).map_err(|_| ApiError::internal_error())?,
                shape_type,
                geometry,
                style,
                time_at_ms: at,
                time_start_ms: start,
                time_end_ms: end,
                note: annotation.note.clone(),
                author_kind: created_by_kind.clone(),
                author_id: created_by_id.clone(),
                created_at: now,
            },
        )
        .await?;
    }

    let mut links: Vec<(RoundArtifactKind, Uuid)> = Vec::new();
    match metadata.kind {
        CaptureKind::Screenshot => links.push((RoundArtifactKind::Screenshot, media_artifact_id)),
        CaptureKind::Video => links.push((RoundArtifactKind::Video, media_artifact_id)),
        CaptureKind::Trace => {
            if !trace_fallback && upload.media.is_some() {
                links.push((RoundArtifactKind::Screenshot, media_artifact_id));
            }
        }
    }
    if let Some(trace_id) = trace_artifact_id
        && !links
            .iter()
            .any(|(kind, id)| *kind == RoundArtifactKind::Trace && *id == trace_id)
    {
        links.push((RoundArtifactKind::Trace, trace_id));
    }
    for (ordinal, (kind, artifact_id)) in links.into_iter().enumerate() {
        repo::insert_round_artifact_in_tx(
            &mut tx,
            round_id,
            i32::try_from(ordinal).map_err(|_| ApiError::internal_error())?,
            kind,
            artifact_id,
            now,
        )
        .await?;
    }

    if let Some(trace) = &scrubbed_trace {
        let trace_id = trace_artifact_id.unwrap_or(media_artifact_id);
        repo::insert_trace_metadata_in_tx(
            &mut tx,
            capture_id,
            trace_id,
            trace.summary.console_count,
            trace.summary.network_count,
            trace.summary.action_count,
            trace.canonical_bytes.len(),
            &json!({
                "scrubbed": true,
                "headers_removed": true,
                "cookies_removed": true,
                "query_tokens_removed": true,
                "keystrokes_removed": true,
                "version": 1,
            }),
            now,
        )
        .await?;
    }

    let mut uploaded_parts = Vec::new();
    if upload.media.is_some() {
        uploaded_parts.push(UploadPartMetadata {
            part_name: "media".to_owned(),
            artifact_id: ArtifactId::from_uuid(media_artifact_id),
            mime: media_mime.clone(),
            size_bytes: media_size,
            sha256: Sha256Hash::parse(&media_sha_prefixed)
                .map_err(|_| ApiError::internal_error())?,
        });
    }
    if let Some(trace) = &scrubbed_trace {
        let trace_id = trace_artifact_id.unwrap_or(media_artifact_id);
        let trace_sha = if trace_fallback {
            media_sha_prefixed.clone()
        } else {
            sha256_prefixed(&trace.canonical_bytes)
        };
        if !uploaded_parts
            .iter()
            .any(|part| part.artifact_id.as_uuid() == trace_id)
        {
            uploaded_parts.push(UploadPartMetadata {
                part_name: "trace".to_owned(),
                artifact_id: ArtifactId::from_uuid(trace_id),
                mime: "application/json".to_owned(),
                size_bytes: u64::try_from(trace.canonical_bytes.len())
                    .map_err(|_| ApiError::internal_error())?,
                sha256: Sha256Hash::parse(&trace_sha).map_err(|_| ApiError::internal_error())?,
            });
        }
    }

    // Events and audit (ids/metadata only; never raw notes/trace/secrets).
    let capture_event = NewEvent::new(
        "capture.created",
        Some(project_id),
        actor.queue_actor(),
        json!({
            "capture_id": capture_id.to_string(),
            "kind": capture_kind_str(metadata.kind),
            "source": capture_source_str(metadata.source),
            "round_id": round_id.to_string(),
            "task_id": task_id.map(|id| id.to_string()),
            "run_id": run_id.map(|id| id.to_string()),
        }),
        now,
    )
    .with_links(task_id, run_id, None)
    .with_resource("capture", capture_id.to_string(), Some(1));
    append_event_in_tx(&mut tx, &capture_event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let round_event = NewEvent::new(
        "round.created",
        Some(project_id),
        actor.queue_actor(),
        json!({
            "round_id": round_id.to_string(),
            "capture_id": capture_id.to_string(),
            "kind": round_kind_str(round_kind),
            "round_number": round_number,
            "task_id": task_id.map(|id| id.to_string()),
            "run_id": run_id.map(|id| id.to_string()),
        }),
        now,
    )
    .with_links(task_id, run_id, None)
    .with_resource("round", round_id.to_string(), Some(1));
    append_event_in_tx(&mut tx, &round_event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit = AuditRecord::custom(format_audit_actor(actor), "capture.created")
        .with_project_id(project_id)
        .with_target_ref("capture", capture_id)
        .with_metadata(json!({
            "capture_id": capture_id.to_string(),
            "round_id": round_id.to_string(),
            "kind": capture_kind_str(metadata.kind),
            "source": capture_source_str(metadata.source),
            "media_mime": media_mime,
            "media_size_bytes": media_size,
            "media_sha256": media_sha_prefixed,
            "annotation_count": sanitized_annotations.len(),
            "trace_attached": scrubbed_trace.is_some(),
            "task_id": task_id.map(|id| id.to_string()),
            "run_id": run_id.map(|id| id.to_string()),
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    let round_audit = AuditRecord::custom(format_audit_actor(actor), "round.created")
        .with_project_id(project_id)
        .with_target_ref("round", round_id)
        .with_metadata(json!({
            "round_id": round_id.to_string(),
            "capture_id": capture_id.to_string(),
            "kind": round_kind_str(round_kind),
            "round_number": round_number,
            "task_id": task_id.map(|id| id.to_string()),
        }));
    record_audit_in_tx(&mut tx, context, round_audit).await?;

    let capture_view = repo::load_capture_view(tx.as_mut(), capture_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let round_view = repo::load_round_view(tx.as_mut(), round_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let response = CaptureUploadResponse {
        capture: capture_view,
        round: round_view,
        uploaded_parts,
    };
    complete_idempotency(&mut tx, actor, route, idempotency_key.as_deref(), &response).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(ServiceOutcome {
        value: response,
        replayed: false,
    })
}

async fn copy_round_artifacts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    source_round_id: Uuid,
    target_round_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let rows = sqlx::query(
        "SELECT kind, artifact_id FROM visual_round_artifacts WHERE round_id = $1 ORDER BY ordinal ASC",
    )
    .bind(source_round_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    for (ordinal, row) in rows.iter().enumerate() {
        let kind_raw: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        let artifact_id: Uuid = row
            .try_get("artifact_id")
            .map_err(|_| ApiError::internal_error())?;
        let kind = match kind_raw.as_str() {
            "annotated_png" => RoundArtifactKind::AnnotatedPng,
            "screenshot" => RoundArtifactKind::Screenshot,
            "video" => RoundArtifactKind::Video,
            "contact_sheet" => RoundArtifactKind::ContactSheet,
            "trace" => RoundArtifactKind::Trace,
            "manifest" => RoundArtifactKind::Manifest,
            _ => return Err(ApiError::internal_error()),
        };
        repo::insert_round_artifact_in_tx(
            tx,
            target_round_id,
            i32::try_from(ordinal).map_err(|_| ApiError::internal_error())?,
            kind,
            artifact_id,
            now,
        )
        .await?;
    }
    Ok(())
}

/// Attaches an existing capture to a task by creating a new immutable round.
///
/// # Errors
///
/// Returns validation/not-found/conflict errors or database errors.
#[allow(clippy::too_many_lines)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn attach_capture_to_task(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    task_id: Uuid,
    request: &CreateRoundRequest,
    idempotency_key: Option<String>,
    route: &str,
    now: OffsetDateTime,
) -> ApiResult<ServiceOutcome<RoundView>> {
    request.validate().map_err(body_validation_failed)?;
    let round_kind = atrium_contracts::visual::human_submit_round_kind(request.kind)
        .map_err(|issue| body_validation_failed(vec![issue]))?;
    let request_hash = json_request_hash(&(task_id, request))?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let begin = begin_idempotency(
        &mut tx,
        actor,
        route,
        idempotency_key.as_deref(),
        &request_hash,
        now,
    )
    .await?;
    if let Some(cached) = decode_replay::<RoundView>(begin)? {
        tx.rollback()
            .await
            .map_err(|error| database_error(&error))?;
        return Ok(ServiceOutcome {
            value: cached,
            replayed: true,
        });
    }
    let task = lock_task_in_tx(&mut tx, task_id)
        .await
        .map_err(crate::api::access::map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    let capture_id = request.capture_id.as_uuid();
    let capture = repo::load_capture_row(tx.as_mut(), capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if capture.project_id != task.project_id {
        return Err(ApiError::not_found());
    }
    if let Some(existing_task) = capture.task_id
        && existing_task != task_id
    {
        return Err(conflict_error("Capture is already linked to another task."));
    }
    let sanitized_summary = request
        .summary
        .as_deref()
        .map(|text| sanitize_text(text, 4000))
        .or_else(|| capture.summary.clone());
    let (_, created_by_kind, created_by_id, created_by_account_id) = actor_string(actor);
    let (round_number, previous_round_id) =
        match repo::latest_round_number_for_task(tx.as_mut(), task_id).await? {
            Some((number, id)) => (number.saturating_add(1), Some(id)),
            None => (1, None),
        };
    let round_id = Uuid::now_v7();
    repo::insert_round_in_tx(
        &mut tx,
        &NewRoundRow {
            id: round_id,
            project_id: task.project_id,
            task_id: Some(task_id),
            run_id: None,
            capture_id,
            kind: round_kind,
            round_number,
            previous_round_id,
            summary: sanitized_summary,
            source_client: Some("intake".to_owned()),
            created_by_kind,
            created_by_id,
            created_by_account_id,
            created_at: now,
        },
    )
    .await?;
    copy_round_artifacts_in_tx(&mut tx, capture.round_id, round_id, now).await?;
    let link_id = Uuid::now_v7();
    repo::insert_task_link_in_tx(
        &mut tx,
        link_id,
        task.project_id,
        task_id,
        capture_id,
        round_id,
        IntakeLinkKind::Attached,
        Some(actor.account_id),
        now,
    )
    .await?;
    let round_event = NewEvent::new(
        "round.created",
        Some(task.project_id),
        actor.queue_actor(),
        json!({
            "round_id": round_id.to_string(),
            "capture_id": capture_id.to_string(),
            "kind": round_kind_str(round_kind),
            "round_number": round_number,
            "task_id": task_id.to_string(),
            "run_id": Value::Null,
        }),
        now,
    )
    .with_links(Some(task_id), None, None)
    .with_resource("round", round_id.to_string(), Some(1));
    append_event_in_tx(&mut tx, &round_event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let link_event = NewEvent::new(
        "visual.task_linked",
        Some(task.project_id),
        actor.queue_actor(),
        json!({
            "task_id": task_id.to_string(),
            "capture_id": capture_id.to_string(),
            "round_id": round_id.to_string(),
            "kind": "attached",
        }),
        now,
    )
    .with_links(Some(task_id), None, None)
    .with_resource("task", task_id.to_string(), Some(task.revision));
    append_event_in_tx(&mut tx, &link_event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit = AuditRecord::custom(format_audit_actor(actor), "visual.capture_attached")
        .with_project_id(task.project_id)
        .with_target_ref("task", task_id)
        .with_metadata(json!({
            "task_id": task_id.to_string(),
            "capture_id": capture_id.to_string(),
            "round_id": round_id.to_string(),
            "round_number": round_number,
            "kind": round_kind_str(round_kind),
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    let round_view = repo::load_round_view(tx.as_mut(), round_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    complete_idempotency(
        &mut tx,
        actor,
        route,
        idempotency_key.as_deref(),
        &round_view,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(ServiceOutcome {
        value: round_view,
        replayed: false,
    })
}

/// Converts a persisted task record into the contract view.
///
/// # Errors
///
/// Returns an internal error when a persisted timestamp is malformed.
pub fn task_view_from_record(task: &TaskRecord) -> ApiResult<TaskView> {
    Ok(TaskView {
        id: TaskId::from_uuid(task.id),
        project_id: ProjectId::from_uuid(task.project_id),
        parent_id: task.parent_id.map(TaskId::from_uuid),
        team_id: task.team_id.map(atrium_contracts::ids::TeamId::from_uuid),
        required_capabilities: task.required_capabilities.clone(),
        depends_on_task_ids: task
            .depends_on_task_ids
            .iter()
            .copied()
            .map(TaskId::from_uuid)
            .collect(),
        title: task.title.clone(),
        description: (!task.description.is_empty()).then(|| task.description.clone()),
        kind: WireTaskKind::from(task.kind),
        status: WireTaskStatus::from(task.status),
        priority: task.priority,
        role_key: task.role_key.clone(),
        acceptance_criteria: task.acceptance_criteria.clone(),
        retry_guidance: task.retry_guidance.clone(),
        attempts_used: task.attempts_used,
        max_attempts: task.max_attempts,
        infrastructure_attempts: task.infra_attempts,
        last_feedback_signature: task.last_feedback_signature.clone(),
        same_signature_streak: task.same_signature_streak,
        needs_attention_reason: task.needs_attention_reason.clone(),
        branch_name: task.branch_name.clone(),
        autonomy_session_id: task
            .autonomy_session_id
            .map(atrium_contracts::ids::AutonomySessionId::from_uuid),
        autonomy_proposal_id: task
            .autonomy_proposal_id
            .map(atrium_contracts::ids::AutonomyProposalId::from_uuid),
        autonomy_scope: task.autonomy_scope.clone(),
        created_by: task.created_by.map(AccountId::from_uuid),
        created_by_name: None,
        pending_approver_id: task.pending_approver_id.map(AccountId::from_uuid),
        updated_by: task.updated_by.map(AccountId::from_uuid),
        revision: task.revision,
        created_at: timestamp_from_datetime(task.created_at)?,
        updated_at: timestamp_from_datetime(task.updated_at)?,
    })
}

fn build_capture_context_description(capture: &CaptureView, round_id: Uuid) -> String {
    let mut text = String::new();
    let _ = writeln!(
        &mut text,
        "Visual intake capture {} (round {}).",
        capture.capture.id, round_id
    );
    if let Some(summary) = capture.capture.summary.as_deref() {
        let _ = writeln!(&mut text, "Summary: {summary}");
    }
    if let Some(url) = capture.capture.url.as_deref() {
        let _ = writeln!(&mut text, "Source URL: {url}");
    }
    for (index, annotation) in capture.capture.annotations.iter().enumerate() {
        let shape = match &annotation.shape {
            AnnotationShape::Rectangle { .. } => "rectangle",
            AnnotationShape::Ellipse { .. } => "ellipse",
            AnnotationShape::Arrow { .. } => "arrow",
            AnnotationShape::Freehand { .. } => "freehand",
            AnnotationShape::Pin { .. } => "pin",
        };
        let note = annotation.note.as_deref().unwrap_or("");
        let _ = writeln!(&mut text, "Annotation {} ({}): {}", index + 1, shape, note);
        if text.len() > 12_000 {
            break;
        }
    }
    let _ = writeln!(
        &mut text,
        "Evidence artifacts: media {} (sha256 {}), round {}.",
        capture.capture.media.artifact_id, capture.capture.media.sha256, round_id
    );
    bound_text(&text, atrium_contracts::tasks::MAX_TASK_TEXT_CHARS)
}

/// Creates a Backlog task (default kind `visual_task`) from a capture and atomically links an
/// immutable intake round.
///
/// # Errors
///
/// Returns validation/not-found/conflict errors or database errors.
#[allow(clippy::too_many_lines)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_task_from_capture(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    capture_id: Uuid,
    request: &CreateTaskFromCaptureRequest,
    idempotency_key: Option<String>,
    route: &str,
    now: OffsetDateTime,
) -> ApiResult<ServiceOutcome<CreateTaskFromCaptureResponse>> {
    request.validate().map_err(body_validation_failed)?;
    let request_hash = json_request_hash(&(capture_id, request))?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Some(draft) = &request.approved_draft {
        super::conversation::authorize_draft(tx.as_mut(), capture_id, actor, draft).await?;
    }
    let begin = begin_idempotency(
        &mut tx,
        actor,
        route,
        idempotency_key.as_deref(),
        &request_hash,
        now,
    )
    .await?;
    if let Some(mut cached) = decode_replay::<CreateTaskFromCaptureResponse>(begin)? {
        cached.link = repo::load_created_task_link(
            tx.as_mut(),
            capture_id,
            actor.account_id,
            cached.task.id.as_uuid(),
            cached.round.round.id.as_uuid(),
        )
        .await?
        .ok_or_else(ApiError::not_found)?;
        if cached.link.project_id != cached.task.project_id
            || cached.round.round.project_id != cached.link.project_id
            || cached.round.round.capture_id != cached.link.capture_id
            || cached.round.round.task_id != Some(cached.link.task_id)
        {
            return Err(ApiError::not_found());
        }
        tx.rollback()
            .await
            .map_err(|error| database_error(&error))?;
        return Ok(ServiceOutcome {
            value: cached,
            replayed: true,
        });
    }
    // The desktop key opts into a single task per account and capture. The
    // unique cache key serializes concurrent attempts. Beyond its 24 h TTL,
    // a persisted link still proves an earlier creation but cannot prove that
    // the request bodies matched. Require a project check instead of enqueueing.
    if idempotency_key
        .as_deref()
        .is_some_and(|key| key == format!("desktop-task:{capture_id}"))
        && repo::has_created_task(tx.as_mut(), capture_id, actor.account_id).await?
    {
        return Err(ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Check the project for an existing task from this capture.",
        ));
    }
    let capture_row = repo::load_capture_row(tx.as_mut(), capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let capture_view = repo::capture_view_from_row(tx.as_mut(), &capture_row).await?;
    let source_round_id = if let Some(round_id) = request.round_id {
        let round = repo::load_round_row(tx.as_mut(), round_id.as_uuid())
            .await?
            .ok_or_else(ApiError::not_found)?;
        if round.project_id != capture_row.project_id || round.capture_id != capture_id {
            return Err(ApiError::not_found());
        }
        round.id
    } else {
        capture_row.round_id
    };
    let kind = request.kind.map_or(TaskKind::VisualTask, TaskKind::from);
    let title = sanitize_text(
        request.title.trim(),
        atrium_contracts::tasks::MAX_TASK_TITLE_CHARS,
    );
    if title.trim().is_empty() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/title",
            "required",
            "Title must not be empty.",
        )]));
    }
    let mut description = match request.description.as_deref() {
        Some(text) if request.approved_draft.is_none() => {
            sanitize_text(text, atrium_contracts::tasks::MAX_TASK_TEXT_CHARS)
        }
        _ => build_capture_context_description(&capture_view, source_round_id),
    };
    let acceptance = if let Some(draft) = &request.approved_draft {
        if request.acceptance_criteria.is_some() {
            return Err(conflict_error(
                "Provide acceptance criteria in the approved draft only.",
            ));
        }
        if let Some(text) = &request.description {
            description.push('\n');
            description.push_str(&sanitize_text(
                text,
                atrium_contracts::tasks::MAX_TASK_TEXT_CHARS,
            ));
        }
        super::conversation::append_review(draft, &mut description)?;
        Some(draft.acceptance_criteria.clone())
    } else {
        request
            .acceptance_criteria
            .as_deref()
            .map(|text| sanitize_text(text, atrium_contracts::tasks::MAX_TASK_TEXT_CHARS))
    };
    let retry_guidance = request
        .retry_guidance
        .as_deref()
        .map(|text| sanitize_text(text, atrium_contracts::tasks::MAX_TASK_TEXT_CHARS));
    let role_key = request.role_key.clone();
    let task_input = CreateTaskInput {
        project_id: capture_row.project_id,
        parent_id: None,
        team_id: None,
        required_capabilities: Vec::new(),
        title,
        description: Some(description),
        kind,
        priority: request.priority.unwrap_or(0),
        role_key,
        acceptance_criteria: acceptance,
        retry_guidance,
        actor: actor.queue_actor(),
        now,
    };
    let mut task = create_task_in_tx(&mut tx, &task_input)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let queue_now = request.queue
        && crate::queue::tx::pending_approver(&mut tx, task.id)
            .await
            .map_err(crate::api::access::map_queue_error)?
            .is_none();
    if queue_now {
        let ready = transition_task_in_tx(
            &mut tx,
            &TaskTransitionInput {
                task_id: task.id,
                expected_status: Some(task.status),
                expected_revision: Some(task.revision),
                to: TaskStatus::Ready,
                reason: Some("capture_intake_queued".to_owned()),
                attempt_budget: None,
                actor: actor.queue_actor(),
                now,
            },
        )
        .await
        .map_err(crate::api::access::map_queue_error)?;
        let _ = ready;
        enqueue_run_task_in_tx(
            &mut tx,
            &EnqueueRunTaskRequest {
                task_id: task.id,
                idempotency_key: None,
                payload: json!({}),
                priority: None,
                actor: actor.queue_actor(),
                now,
            },
        )
        .await
        .map_err(crate::api::access::map_queue_error)?;
        task = lock_task_in_tx(&mut tx, task.id)
            .await
            .map_err(crate::api::access::map_queue_error)?
            .ok_or_else(ApiError::internal_error)?;
    }
    let mut study_id: Option<Uuid> = None;
    if task.kind == TaskKind::DesignStudy {
        let brief: String = task.description.chars().take(16_000).collect();
        let created_study = crate::design::service::insert_study_for_task_in_tx(
            &mut tx,
            task.project_id,
            task.id,
            &task.title,
            (!brief.trim().is_empty()).then_some(brief.as_str()),
            actor.account_id,
            now,
        )
        .await?;
        study_id = Some(created_study);
        let design_event = NewEvent::new(
            "design.study_created",
            Some(task.project_id),
            actor.queue_actor(),
            json!({
                "study_id": created_study.to_string(),
                "task_id": task.id.to_string(),
                "status": "draft",
                "state": "draft",
            }),
            now,
        )
        .with_links(Some(task.id), None, None)
        .with_resource("design_study", created_study.to_string(), Some(1));
        append_event_in_tx(&mut tx, &design_event)
            .await
            .map_err(crate::api::access::map_queue_error)?;
        let study_audit = AuditRecord::custom(format_audit_actor(actor), "design.study.created")
            .with_project_id(task.project_id)
            .with_target_ref("design_study", created_study)
            .with_metadata(json!({
                "study_id": created_study.to_string(),
                "task_id": task.id.to_string(),
                "status": "draft",
                "state": "draft",
            }));
        record_audit_in_tx(&mut tx, context, study_audit).await?;
    }
    let (_, created_by_kind, created_by_id, created_by_account_id) = actor_string(actor);
    let round_id = Uuid::now_v7();
    repo::insert_round_in_tx(
        &mut tx,
        &NewRoundRow {
            id: round_id,
            project_id: capture_row.project_id,
            task_id: Some(task.id),
            run_id: None,
            capture_id,
            kind: RoundKind::Intake,
            round_number: 1,
            previous_round_id: None,
            summary: capture_row.summary.clone(),
            source_client: Some("intake".to_owned()),
            created_by_kind,
            created_by_id,
            created_by_account_id,
            created_at: now,
        },
    )
    .await?;
    copy_round_artifacts_in_tx(&mut tx, source_round_id, round_id, now).await?;
    if let Some(draft) = &request.approved_draft {
        sqlx::query(
            "INSERT INTO capture_intake_approvals(round_id,turn_id,documentation,acceptance_criteria)
             VALUES($1,$2::text::uuid,$3,$4)",
        )
        .bind(round_id)
        .bind(&draft.turn_id)
        .bind(&draft.documentation)
        .bind(&draft.acceptance_criteria)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }
    let link_id = Uuid::now_v7();
    repo::insert_task_link_in_tx(
        &mut tx,
        link_id,
        capture_row.project_id,
        task.id,
        capture_id,
        round_id,
        IntakeLinkKind::CreatedTask,
        Some(actor.account_id),
        now,
    )
    .await?;
    let round_event = NewEvent::new(
        "round.created",
        Some(capture_row.project_id),
        actor.queue_actor(),
        json!({
            "round_id": round_id.to_string(),
            "capture_id": capture_id.to_string(),
            "kind": "intake",
            "round_number": 1,
            "task_id": task.id.to_string(),
            "run_id": Value::Null,
        }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("round", round_id.to_string(), Some(1));
    append_event_in_tx(&mut tx, &round_event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let link_event = NewEvent::new(
        "visual.task_linked",
        Some(capture_row.project_id),
        actor.queue_actor(),
        json!({
            "task_id": task.id.to_string(),
            "capture_id": capture_id.to_string(),
            "round_id": round_id.to_string(),
            "kind": "created_task",
        }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(task.revision));
    append_event_in_tx(&mut tx, &link_event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit = AuditRecord::custom(
        format_audit_actor(actor),
        "visual.task_created_from_capture",
    )
    .with_project_id(capture_row.project_id)
    .with_target_ref("task", task.id)
    .with_metadata(json!({
        "task_id": task.id.to_string(),
        "capture_id": capture_id.to_string(),
        "round_id": round_id.to_string(),
        "kind": task.kind.as_str(),
        "queued": queue_now,
        "study_id": study_id.map(|id| id.to_string()),
    }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    let task_view = task_view_from_record(&task)?;
    let round_view = repo::load_round_view(tx.as_mut(), round_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let link_view =
        repo::load_created_task_link(tx.as_mut(), capture_id, actor.account_id, task.id, round_id)
            .await?
            .ok_or_else(ApiError::internal_error)?;
    let response = CreateTaskFromCaptureResponse {
        task: task_view,
        round: round_view,
        link: link_view,
    };
    complete_idempotency(&mut tx, actor, route, idempotency_key.as_deref(), &response).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(ServiceOutcome {
        value: response,
        replayed: false,
    })
}

/// Resolves a comment target to its project and optional task/run/capture/round refs.
#[derive(Debug, Clone)]
pub struct ResolvedCommentTarget {
    /// Owning project.
    pub project_id: Uuid,
    /// Task ref when applicable.
    pub task_id: Option<Uuid>,
    /// Run ref when applicable.
    pub run_id: Option<Uuid>,
    /// Capture ref when applicable.
    pub capture_id: Option<Uuid>,
    /// Round ref when applicable.
    pub round_id: Option<Uuid>,
}

/// Resolves a comment target row (unknown targets return `None` -> 404).
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn resolve_comment_target(
    connection: &mut sqlx::PgConnection,
    kind: CommentTargetKind,
    target_id: Uuid,
) -> ApiResult<Option<ResolvedCommentTarget>> {
    match kind {
        CommentTargetKind::Task => {
            let row = sqlx::query("SELECT project_id FROM tasks WHERE id = $1")
                .bind(target_id)
                .fetch_optional(&mut *connection)
                .await
                .map_err(|error| database_error(&error))?;
            Ok(row.map(|row| ResolvedCommentTarget {
                project_id: row.try_get("project_id").unwrap_or(Uuid::nil()),
                task_id: Some(target_id),
                run_id: None,
                capture_id: None,
                round_id: None,
            }))
        }
        CommentTargetKind::Run => {
            let row = sqlx::query(
                "SELECT t.project_id, r.task_id FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = $1",
            )
            .bind(target_id)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|error| database_error(&error))?;
            let Some(row) = row else {
                return Ok(None);
            };
            Ok(Some(ResolvedCommentTarget {
                project_id: row
                    .try_get("project_id")
                    .map_err(|_| ApiError::internal_error())?,
                task_id: Some(
                    row.try_get("task_id")
                        .map_err(|_| ApiError::internal_error())?,
                ),
                run_id: Some(target_id),
                capture_id: None,
                round_id: None,
            }))
        }
        CommentTargetKind::Capture => {
            let row = sqlx::query(
                "SELECT project_id, task_id, run_id, id FROM visual_captures WHERE id = $1",
            )
            .bind(target_id)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|error| database_error(&error))?;
            let Some(row) = row else {
                return Ok(None);
            };
            Ok(Some(ResolvedCommentTarget {
                project_id: row
                    .try_get("project_id")
                    .map_err(|_| ApiError::internal_error())?,
                task_id: row
                    .try_get("task_id")
                    .map_err(|_| ApiError::internal_error())?,
                run_id: row
                    .try_get("run_id")
                    .map_err(|_| ApiError::internal_error())?,
                capture_id: Some(target_id),
                round_id: None,
            }))
        }
        CommentTargetKind::Round => {
            let row = sqlx::query(
                "SELECT project_id, task_id, run_id, capture_id FROM visual_rounds WHERE id = $1",
            )
            .bind(target_id)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|error| database_error(&error))?;
            let Some(row) = row else {
                return Ok(None);
            };
            Ok(Some(ResolvedCommentTarget {
                project_id: row
                    .try_get("project_id")
                    .map_err(|_| ApiError::internal_error())?,
                task_id: row
                    .try_get("task_id")
                    .map_err(|_| ApiError::internal_error())?,
                run_id: row
                    .try_get("run_id")
                    .map_err(|_| ApiError::internal_error())?,
                capture_id: Some(
                    row.try_get("capture_id")
                        .map_err(|_| ApiError::internal_error())?,
                ),
                round_id: Some(target_id),
            }))
        }
    }
}

/// Appends an account-stream event (`stream_id = account:<id>`, `project_id` NULL) inside a
/// transaction; payload is redacted/bounded and the event row is append-only.
///
/// # Errors
///
/// Returns database errors.
pub async fn append_account_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
    event_type: &str,
    payload: &Value,
    dedupe_key: Option<&str>,
    occurred_at: OffsetDateTime,
) -> Result<(), QueueError> {
    let redacted = RedactionConfig::default().redact_json_value(payload);
    let encoded = serde_json::to_vec(&redacted)
        .map_err(|_| QueueError::Internal("account event encoding"))?;
    if encoded.len() > 65_536 || !redacted.is_object() {
        return Err(QueueError::Internal("invalid account event payload"));
    }
    let event_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO events (event_id, type, schema_version, project_id, task_id, run_id, \
         worker_id, command_id, worker_seq, stream_id, actor_type, actor_id, resource_kind, \
         resource_id, resource_revision, payload, dedupe_key, occurred_at) \
         VALUES ($1, $2, 1, NULL, NULL, NULL, NULL, NULL, NULL, $3, 'system', 'system', \
         'notification', $4, NULL, $5, $6, $7) ON CONFLICT DO NOTHING",
    )
    .bind(event_id)
    .bind(event_type)
    .bind(format!("account:{account_id}"))
    .bind(event_id.to_string())
    .bind(sqlx::types::Json(redacted))
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

/// Creates a bounded/redacted notification for one account idempotently, plus its account stream
/// event. Never sends raw comments/notes/secrets; title/summary are redacted and capped here.
///
/// # Errors
///
/// Returns database errors.
pub async fn create_notification_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &NewNotification,
) -> Result<Option<NotificationView>, QueueError> {
    let redaction = RedactionConfig::default();
    let title_raw = core_visual::sanitize_plain_text(
        input.title.trim(),
        atrium_contracts::visual::MAX_NOTIFICATION_TITLE_CHARS,
        &redaction,
    );
    let title = if title_raw.trim().is_empty() {
        "Notification".to_owned()
    } else {
        title_raw
    };
    let summary = sanitize_text(
        &input.summary,
        atrium_contracts::visual::MAX_NOTIFICATION_SUMMARY_CHARS,
    );
    let id = Uuid::now_v7();
    let payload = json!({
        "kind": input.kind.as_str(),
        "project_id": input.project_id.map(|id| id.to_string()),
    });
    let Some(view) = repo::insert_notification_in_tx(
        tx,
        id,
        input.account_id,
        input.project_id,
        input.task_id,
        input.run_id,
        input.round_id,
        input.capture_id,
        input.kind,
        &title,
        &summary,
        &payload,
        input.dedupe_key.as_deref(),
        input.now,
    )
    .await?
    else {
        return Ok(None);
    };
    let event_payload = serde_json::to_value(NotificationCreatedPayload {
        notification_id: view.id,
        account_id: view.account_id,
        kind: view.kind,
        project_id: view.project_id,
    })
    .map_err(|_| QueueError::Internal("notification event encoding"))?;
    append_account_event_in_tx(
        tx,
        input.account_id,
        "notification.created",
        &event_payload,
        Some(&format!("notification.created:{id}")),
        input.now,
    )
    .await?;
    Ok(Some(view))
}

/// Creates a comment (plain text, redacted, bounded) and optional reply notification.
///
/// # Errors
///
/// Returns validation/conflict/database errors.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn create_comment(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    target_kind: CommentTargetKind,
    target_id: Uuid,
    target: &ResolvedCommentTarget,
    request: &CreateCommentRequest,
    now: OffsetDateTime,
) -> ApiResult<CommentView> {
    request.validate().map_err(body_validation_failed)?;
    let body = sanitize_text(
        request.body.trim(),
        atrium_contracts::visual::MAX_COMMENT_CHARS,
    );
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let parent_id = request.parent_id.map(CommentId::as_uuid);
    let mut parent_author = None;
    if let Some(parent_id) = parent_id {
        let parent = repo::load_comment_row(tx.as_mut(), parent_id)
            .await?
            .ok_or_else(|| {
                validation_from_core(vec![core_visual::VisualIssue::new(
                    "/parent_id",
                    "invalid_reference",
                    "Parent comment does not exist.",
                )])
            })?;
        if parent.project_id != target.project_id
            || parent.target_kind != target_kind
            || parent.target_id != target_id
            || parent.deleted
        {
            return Err(validation_from_core(vec![core_visual::VisualIssue::new(
                "/parent_id",
                "invalid_reference",
                "Parent comment must belong to the same live thread.",
            )]));
        }
        parent_author = parent.author_account_id;
    }
    let comment_id = Uuid::now_v7();
    repo::insert_comment_in_tx(
        &mut tx,
        comment_id,
        target.project_id,
        target_kind,
        target_id,
        parent_id,
        actor.account_id,
        &body,
        now,
    )
    .await?;
    let event = NewEvent::new(
        "comment.created",
        Some(target.project_id),
        actor.queue_actor(),
        json!({
            "comment_id": comment_id.to_string(),
            "target_kind": target_kind.as_str(),
            "target_id": target_id.to_string(),
            "parent_id": parent_id.map(|id| id.to_string()),
        }),
        now,
    )
    .with_links(target.task_id, target.run_id, None)
    .with_resource("comment", comment_id.to_string(), Some(1));
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit = AuditRecord::custom(format_audit_actor(actor), "comment.created")
        .with_project_id(target.project_id)
        .with_target_ref("comment", comment_id)
        .with_metadata(json!({
            "comment_id": comment_id.to_string(),
            "target_kind": target_kind.as_str(),
            "target_id": target_id.to_string(),
            "parent_id": parent_id.map(|id| id.to_string()),
            "body_chars": body.chars().count(),
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    if let Some(parent_author) = parent_author
        && parent_author != actor.account_id
    {
        let _ = create_notification_in_tx(
            &mut tx,
            &NewNotification {
                account_id: parent_author,
                project_id: Some(target.project_id),
                task_id: target.task_id,
                run_id: target.run_id,
                round_id: target.round_id,
                capture_id: target.capture_id,
                kind: NotificationKind::CommentReply,
                title: "New reply to your comment".to_owned(),
                summary: "Someone replied to your comment.".to_owned(),
                dedupe_key: Some(format!("comment_reply:{comment_id}")),
                now,
            },
        )
        .await?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    repo::load_comment_view(&mut connection, comment_id)
        .await?
        .ok_or_else(ApiError::internal_error)
}

/// Edits a comment body (authors only; authorization done by handler).
///
/// # Errors
///
/// Returns validation/conflict/not-found/database errors.
pub(crate) async fn edit_comment(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    comment_id: Uuid,
    request: &UpdateCommentRequest,
    now: OffsetDateTime,
) -> ApiResult<CommentView> {
    request.validate().map_err(body_validation_failed)?;
    let body = sanitize_text(
        request.body.trim(),
        atrium_contracts::visual::MAX_COMMENT_CHARS,
    );
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let row = repo::load_comment_row(tx.as_mut(), comment_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if row.deleted {
        return Err(conflict_error("Comment is deleted."));
    }
    if row.author_account_id != Some(actor.account_id) {
        return Err(forbidden_error());
    }
    repo::edit_comment_in_tx(&mut tx, comment_id, &body, now).await?;
    let (task_id, run_id) = comment_links(tx.as_mut(), row.target_kind, row.target_id).await?;
    let event = NewEvent::new(
        "comment.updated",
        Some(row.project_id),
        actor.queue_actor(),
        json!({
            "comment_id": comment_id.to_string(),
            "target_kind": row.target_kind.as_str(),
            "target_id": row.target_id.to_string(),
        }),
        now,
    )
    .with_links(task_id, run_id, None)
    .with_resource(
        "comment",
        comment_id.to_string(),
        Some(row.revision.saturating_add(1)),
    );
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit = AuditRecord::custom(format_audit_actor(actor), "comment.updated")
        .with_project_id(row.project_id)
        .with_target_ref("comment", comment_id)
        .with_metadata(json!({
            "comment_id": comment_id.to_string(),
            "target_kind": row.target_kind.as_str(),
            "target_id": row.target_id.to_string(),
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    repo::load_comment_view(&mut connection, comment_id)
        .await?
        .ok_or_else(ApiError::internal_error)
}

async fn comment_links(
    connection: &mut sqlx::PgConnection,
    kind: CommentTargetKind,
    target_id: Uuid,
) -> ApiResult<(Option<Uuid>, Option<Uuid>)> {
    match kind {
        CommentTargetKind::Task => Ok((Some(target_id), None)),
        CommentTargetKind::Run => {
            let task_id: Option<Uuid> =
                sqlx::query_scalar("SELECT task_id FROM runs WHERE id = $1")
                    .bind(target_id)
                    .fetch_optional(&mut *connection)
                    .await
                    .map_err(|error| database_error(&error))?;
            Ok((task_id, Some(target_id)))
        }
        CommentTargetKind::Capture => {
            let row = sqlx::query("SELECT task_id, run_id FROM visual_captures WHERE id = $1")
                .bind(target_id)
                .fetch_optional(&mut *connection)
                .await
                .map_err(|error| database_error(&error))?;
            let Some(row) = row else {
                return Ok((None, None));
            };
            Ok((
                row.try_get("task_id")
                    .map_err(|_| ApiError::internal_error())?,
                row.try_get("run_id")
                    .map_err(|_| ApiError::internal_error())?,
            ))
        }
        CommentTargetKind::Round => {
            let row = sqlx::query("SELECT task_id, run_id FROM visual_rounds WHERE id = $1")
                .bind(target_id)
                .fetch_optional(&mut *connection)
                .await
                .map_err(|error| database_error(&error))?;
            let Some(row) = row else {
                return Ok((None, None));
            };
            Ok((
                row.try_get("task_id")
                    .map_err(|_| ApiError::internal_error())?,
                row.try_get("run_id")
                    .map_err(|_| ApiError::internal_error())?,
            ))
        }
    }
}

/// Soft-deletes a comment (author or manager moderation; authorization done by handler).
///
/// # Errors
///
/// Returns not-found/conflict/database errors.
pub(crate) async fn delete_comment(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    comment_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<CommentView> {
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let row = repo::load_comment_row(tx.as_mut(), comment_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if row.deleted {
        tx.rollback()
            .await
            .map_err(|error| database_error(&error))?;
        let mut connection = state
            .pool()
            .acquire()
            .await
            .map_err(|e| database_error(&e))?;
        return repo::load_comment_view(&mut connection, comment_id)
            .await?
            .ok_or_else(ApiError::not_found);
    }
    repo::soft_delete_comment_in_tx(&mut tx, comment_id, actor.account_id, now).await?;
    let (task_id, run_id) = comment_links(tx.as_mut(), row.target_kind, row.target_id).await?;
    let event = NewEvent::new(
        "comment.deleted",
        Some(row.project_id),
        actor.queue_actor(),
        json!({
            "comment_id": comment_id.to_string(),
            "target_kind": row.target_kind.as_str(),
            "target_id": row.target_id.to_string(),
        }),
        now,
    )
    .with_links(task_id, run_id, None)
    .with_resource(
        "comment",
        comment_id.to_string(),
        Some(row.revision.saturating_add(1)),
    );
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit = AuditRecord::custom(format_audit_actor(actor), "comment.deleted")
        .with_project_id(row.project_id)
        .with_target_ref("comment", comment_id)
        .with_metadata(json!({
            "comment_id": comment_id.to_string(),
            "target_kind": row.target_kind.as_str(),
            "target_id": row.target_id.to_string(),
            "moderated": row.author_account_id != Some(actor.account_id),
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    repo::load_comment_view(&mut connection, comment_id)
        .await?
        .ok_or_else(ApiError::internal_error)
}

/// Confirms the latest proof round as visually acceptable (acknowledgement only).
///
/// Never changes task/run/review state and never enqueues a merge.
///
/// # Errors
///
/// Returns validation/not-found/conflict/database errors.
#[allow(clippy::too_many_lines)]
pub(crate) async fn confirm_proof(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    task_id: Uuid,
    request: &ConfirmProofRequest,
    now: OffsetDateTime,
) -> ApiResult<ConfirmProofResponse> {
    request.validate().map_err(body_validation_failed)?;
    let note = request
        .note
        .as_deref()
        .map(|text| sanitize_text(text, atrium_contracts::visual::MAX_CONFIRM_NOTE_CHARS));
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let task = lock_task_in_tx(&mut tx, task_id)
        .await
        .map_err(crate::api::access::map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    let round_id = request.round_id.as_uuid();
    let round = repo::load_round_row(tx.as_mut(), round_id).await?;
    let Some(round) = round else {
        return Err(ApiError::not_found());
    };
    if round.project_id != task.project_id || round.task_id != Some(task_id) {
        return Err(ApiError::not_found());
    }
    if round.kind != RoundKind::Proof {
        return Err(conflict_error(
            "Only a proof round can be visually confirmed.",
        ));
    }
    let rounds = repo::load_rounds_for_task(tx.as_mut(), task_id).await?;
    let chain: Vec<core_visual::RoundChainItem> =
        rounds.iter().map(round_row_to_chain_item).collect();
    core_visual::validate_confirm_round(&chain, &round_id.to_string()).map_err(|issue| {
        if issue.code == "not_found" {
            ApiError::not_found()
        } else {
            conflict_error("Only the latest proof round can be confirmed.")
        }
    })?;
    let existing = sqlx::query(
        "SELECT project_id, task_id, round_id, actor_account_id, note, created_at \
         FROM visual_confirmations WHERE round_id = $1 AND actor_account_id = $2",
    )
    .bind(round_id)
    .bind(actor.account_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(row) = existing {
        tx.commit().await.map_err(|error| database_error(&error))?;
        let confirmation = VisualConfirmationView {
            round_id: RoundId::from_uuid(
                row.try_get("round_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            task_id: TaskId::from_uuid(
                row.try_get("task_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            project_id: ProjectId::from_uuid(
                row.try_get("project_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            actor_account_id: AccountId::from_uuid(
                row.try_get("actor_account_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            note: row
                .try_get("note")
                .map_err(|_| ApiError::internal_error())?,
            acknowledgement_only: true,
            created_at: timestamp_from_datetime(
                row.try_get("created_at")
                    .map_err(|_| ApiError::internal_error())?,
            )?,
        };
        return Ok(ConfirmProofResponse {
            confirmation,
            acknowledgement_only: true,
        });
    }
    let confirmation = repo::insert_confirmation_in_tx(
        &mut tx,
        Uuid::now_v7(),
        task.project_id,
        task_id,
        round_id,
        actor.account_id,
        note.as_deref(),
        now,
    )
    .await?;
    let event = NewEvent::new(
        "proof.confirmed",
        Some(task.project_id),
        actor.queue_actor(),
        json!({
            "task_id": task_id.to_string(),
            "round_id": round_id.to_string(),
            "actor_account_id": actor.account_id.to_string(),
            "acknowledgement_only": true,
        }),
        now,
    )
    .with_links(Some(task_id), None, None)
    .with_resource("round", round_id.to_string(), None);
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit = AuditRecord::custom(format_audit_actor(actor), "proof.confirmed")
        .with_project_id(task.project_id)
        .with_target_ref("round", round_id)
        .with_metadata(json!({
            "task_id": task_id.to_string(),
            "round_id": round_id.to_string(),
            "actor_account_id": actor.account_id.to_string(),
            "acknowledgement_only": true,
            "note_present": note.is_some(),
            "merge_performed": false,
            "review_changed": false,
        }));
    record_audit_in_tx(&mut tx, context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(ConfirmProofResponse {
        confirmation,
        acknowledgement_only: true,
    })
}

/// Stops a task's active run/queued handoff via existing core/queue cancel transitions.
///
/// # Errors
///
/// Returns validation/not-found/conflict/revision/database errors.
#[allow(clippy::too_many_lines)]
pub(crate) async fn stop_task(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    task_id: Uuid,
    request: &StopTaskRequest,
    expected_revision: Option<u64>,
    credential: &MutationCredential<'_>,
) -> ApiResult<StopTaskResponse> {
    request.validate().map_err(body_validation_failed)?;
    let reason = core_visual::validate_stop_reason(
        &request.reason,
        atrium_contracts::visual::MAX_STOP_REASON_CHARS,
    )
    .map_err(|issue| {
        body_validation_failed(vec![ValidationIssue::body(
            issue.path,
            issue.code,
            issue.message,
        )])
    })?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let locks = crate::queue::tx::lock_cancellation_in_tx(&mut tx, task_id)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let task = &locks.task;
    crate::api::access::authorize_project_conn(
        tx.as_mut(),
        actor,
        task.project_id,
        crate::authz::Capability::RunAction,
        &["task:queue", "task:write", "run:cancel", "run:write"],
    )
    .await?;
    crate::api::http::check_expected_revision(
        request.expected_revision,
        expected_revision,
        task.revision,
    )?;
    let active_runs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runs WHERE task_id = $1 AND status IN ('starting', 'running', 'waiting_for_approval')",
    )
    .bind(task_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let plan = core_visual::plan_stop(task.status, active_runs > 0, !locks.commands.is_empty());
    match plan {
        core_visual::StopPlan::ConflictClosed => {
            return Err(conflict_error("Completed tasks cannot be stopped."));
        }
        core_visual::StopPlan::ReplayCancelled | core_visual::StopPlan::Cancel { .. } => {}
    }
    let now = state.auth().now();
    let outcome = crate::queue::tx::cancel_locked_task_in_tx(
        &mut tx,
        &CancelTaskRequest {
            task_id,
            expected_revision: request.expected_revision.or(expected_revision),
            reason: Some(reason.clone()),
            actor: actor.queue_actor(),
            now,
        },
        locks,
    )
    .await
    .map_err(crate::api::access::map_queue_error)?;
    let cancelled_command_count =
        u32::try_from(outcome.cancelled_command_count).unwrap_or(u32::MAX);
    let cancelled_run_count = if outcome.replayed {
        0
    } else {
        u32::try_from(active_runs).unwrap_or(0)
    };
    if !outcome.replayed {
        let event = NewEvent::new(
            "task.stop_requested",
            Some(outcome.task.project_id),
            actor.queue_actor(),
            json!({
                "task_id": task_id.to_string(),
                "reason": reason,
                "cancelled_command_count": cancelled_command_count,
                "cancelled_run_count": cancelled_run_count,
            }),
            now,
        )
        .with_links(Some(task_id), None, None)
        .with_resource("task", task_id.to_string(), Some(outcome.task.revision));
        append_event_in_tx(&mut tx, &event)
            .await
            .map_err(crate::api::access::map_queue_error)?;
        let audit = AuditRecord::custom(format_audit_actor(actor), "task.stop_requested")
            .with_project_id(outcome.task.project_id)
            .with_target_ref("task", task_id)
            .with_metadata(json!({
                "task_id": task_id.to_string(),
                "reason": reason,
                "cancelled_command_count": cancelled_command_count,
                "cancelled_run_count": cancelled_run_count,
                "task_status": outcome.task.status.as_str(),
            }));
        record_audit_in_tx(&mut tx, context, audit).await?;
    }
    credential
        .check(
            state,
            tx.as_mut(),
            outcome.task.project_id,
            crate::authz::Capability::RunAction,
        )
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(StopTaskResponse {
        task: task_view_from_record(&outcome.task)?,
        cancelled_command_count,
        cancelled_run_count,
        replayed: outcome.replayed,
    })
}

/// Returns whether the actor is a project manager or global admin (comment moderation).
///
/// # Errors
///
/// Returns database errors.
pub(crate) async fn is_project_manager(
    state: &AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
) -> ApiResult<bool> {
    if crate::authz::AccessPolicy::is_global_admin(actor.global_role) {
        return Ok(true);
    }
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let access =
        crate::api::access::load_project_access(&mut connection, project_id, actor.account_id)
            .await?;
    Ok(matches!(
        access,
        Some((_, Some(atrium_contracts::projects::ProjectRole::Manager)))
    ))
}

/// Loads the proof comparison summary for a task (original intake + latest proof + chain).
///
/// # Errors
///
/// Returns not-found/validation/database errors.
#[allow(clippy::too_many_lines)]
pub async fn load_proof_compare_summary(
    state: &AppState,
    task_id: Uuid,
) -> ApiResult<ProofCompareSummaryView> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let task_row = sqlx::query("SELECT project_id FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let Some(task_row) = task_row else {
        return Err(ApiError::not_found());
    };
    let project_id: Uuid = task_row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    let round_rows = repo::load_rounds_for_task(&mut connection, task_id).await?;
    let chain: Vec<core_visual::RoundChainItem> =
        round_rows.iter().map(round_row_to_chain_item).collect();
    let chain_valid = core_visual::validate_round_chain(&chain).is_empty();
    let selection = core_visual::select_proof_compare(&chain);
    let mut rounds = Vec::with_capacity(round_rows.len());
    for row in &round_rows {
        rounds.push(repo::round_view_from_row(&mut connection, row).await?);
    }
    let original_round = selection.original_round_id.as_deref().and_then(|id| {
        rounds
            .iter()
            .find(|round| round.round.id.to_string() == id)
            .cloned()
    });
    let latest_proof_round = selection.latest_proof_round_id.as_deref().and_then(|id| {
        rounds
            .iter()
            .find(|round| round.round.id.to_string() == id)
            .cloned()
    });
    let confirmations = if let Some(proof) = &latest_proof_round {
        repo::load_confirmations_for_round(&mut connection, proof.round.id.as_uuid()).await?
    } else {
        Vec::new()
    };
    let latest_confirmation = confirmations.last().cloned();
    let original_capture = if let Some(round) = &original_round {
        repo::load_capture_view(&mut connection, round.round.capture_id.as_uuid()).await?
    } else {
        None
    };
    if rounds.len() > 200 {
        rounds = rounds.split_off(rounds.len() - 200);
    }
    let automerge_permitted = crate::review::policy::auto_merge_permitted(
        TaskKind::VisualTask,
        atrium_core::MergePolicy::FullAutonomy,
        true,
        true,
        false,
    );
    Ok(ProofCompareSummaryView {
        project_id: ProjectId::from_uuid(project_id),
        task_id: TaskId::from_uuid(task_id),
        original_round,
        latest_proof_round,
        rounds,
        original_capture,
        confirmations,
        latest_confirmation,
        chain_valid,
        proof_is_evidence_only: true,
        requires_explicit_review_decision: true,
        automerge_permitted,
    })
}

/// Input for the worker/P5-06 proof-round seam.
#[derive(Debug, Clone)]
pub struct ProofRoundArtifactInput {
    /// Artifact kind.
    pub kind: RoundArtifactKind,
    /// Existing artifact metadata id in the same project (stored via P4-01 store).
    pub artifact_id: Uuid,
}

/// Input for creating a proof round through the service seam (worker route owns lease/auth).
#[derive(Debug, Clone)]
pub struct ProofRoundInput {
    /// Project id.
    pub project_id: Uuid,
    /// Task id.
    pub task_id: Uuid,
    /// Run id.
    pub run_id: Uuid,
    /// Capture id to link the proof round to (same project).
    pub capture_id: Uuid,
    /// Actor kind (`worker`/`agent`/`user`).
    pub actor_kind: String,
    /// Actor id string.
    pub actor_id: String,
    /// Optional creating account id.
    pub created_by_account_id: Option<Uuid>,
    /// Optional plain-text summary.
    pub summary: Option<String>,
    /// Optional source client label.
    pub source_client: Option<String>,
    /// Proof artifacts (already stored via P4-01 artifact store).
    pub artifacts: Vec<ProofRoundArtifactInput>,
}

/// Creates an immutable proof round linked to task/run/capture with artifact links.
///
/// This is the server seam for P5-06's worker proof upload route: the caller authenticates the
/// worker lease/agent token, stores artifacts through the P4-01 store, then invokes this inside
/// its transaction. It validates links, allocates the monotonic round number, appends round
/// created event/audit and never touches verify/review/merge policy.
///
/// # Errors
///
/// Returns validation/not-found/conflict/database errors.
#[allow(clippy::too_many_lines)]
pub async fn create_proof_round_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &ProofRoundInput,
    now: OffsetDateTime,
) -> ApiResult<RoundView> {
    let task_row = sqlx::query("SELECT project_id FROM tasks WHERE id = $1")
        .bind(input.task_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(task_row) = task_row else {
        return Err(ApiError::not_found());
    };
    let task_project: Uuid = task_row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    if task_project != input.project_id {
        return Err(ApiError::not_found());
    }
    let run_row = sqlx::query("SELECT task_id FROM runs WHERE id = $1")
        .bind(input.run_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(run_row) = run_row else {
        return Err(ApiError::not_found());
    };
    let run_task: Uuid = run_row
        .try_get("task_id")
        .map_err(|_| ApiError::internal_error())?;
    if run_task != input.task_id {
        return Err(ApiError::not_found());
    }
    let capture = repo::load_capture_row(tx.as_mut(), input.capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if capture.project_id != input.project_id {
        return Err(ApiError::not_found());
    }
    if input.artifacts.is_empty() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/artifacts",
            "required",
            "A proof round requires at least one artifact.",
        )]));
    }
    for artifact in &input.artifacts {
        let artifact_project: Option<Uuid> = sqlx::query_scalar(
            "SELECT project_id FROM artifacts WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(artifact.artifact_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if artifact_project != Some(input.project_id) {
            return Err(ApiError::not_found());
        }
    }
    let locked = repo::lock_task_row(tx.as_mut(), input.task_id).await?;
    if locked != Some(input.project_id) {
        return Err(ApiError::not_found());
    }
    let (round_number, previous_round_id) =
        match repo::latest_round_number_for_task(tx.as_mut(), input.task_id).await? {
            Some((number, id)) => (number.saturating_add(1), Some(id)),
            None => (1, None),
        };
    let round_id = Uuid::now_v7();
    let summary = input
        .summary
        .as_deref()
        .map(|text| sanitize_text(text, 4000));
    let source_client = input
        .source_client
        .as_deref()
        .map(|text| sanitize_text(text, 64));
    let actor = ActorRef::new(
        repo::actor_ref(&input.actor_kind, &input.actor_id)?.kind,
        input.actor_id.clone(),
    );
    let queue_actor = match actor.kind {
        atrium_contracts::common::ActorKind::User => input
            .created_by_account_id
            .map_or(QueueActor::System, QueueActor::User),
        atrium_contracts::common::ActorKind::Agent => {
            Uuid::parse_str(&input.actor_id).map_or(QueueActor::System, QueueActor::Agent)
        }
        atrium_contracts::common::ActorKind::Worker => {
            Uuid::parse_str(&input.actor_id).map_or(QueueActor::System, QueueActor::Worker)
        }
        atrium_contracts::common::ActorKind::System => QueueActor::System,
    };
    repo::insert_round_in_tx(
        tx,
        &NewRoundRow {
            id: round_id,
            project_id: input.project_id,
            task_id: Some(input.task_id),
            run_id: Some(input.run_id),
            capture_id: input.capture_id,
            kind: RoundKind::Proof,
            round_number,
            previous_round_id,
            summary: summary.clone(),
            source_client: source_client.clone(),
            created_by_kind: input.actor_kind.clone(),
            created_by_id: input.actor_id.clone(),
            created_by_account_id: input.created_by_account_id,
            created_at: now,
        },
    )
    .await?;
    for (ordinal, artifact) in input.artifacts.iter().enumerate() {
        repo::insert_round_artifact_in_tx(
            tx,
            round_id,
            i32::try_from(ordinal).map_err(|_| ApiError::internal_error())?,
            artifact.kind,
            artifact.artifact_id,
            now,
        )
        .await?;
    }
    let event = NewEvent::new(
        "round.created",
        Some(input.project_id),
        queue_actor,
        json!({
            "round_id": round_id.to_string(),
            "capture_id": input.capture_id.to_string(),
            "kind": "proof",
            "round_number": round_number,
            "task_id": input.task_id.to_string(),
            "run_id": input.run_id.to_string(),
        }),
        now,
    )
    .with_links(Some(input.task_id), Some(input.run_id), None)
    .with_resource("round", round_id.to_string(), Some(1));
    append_event_in_tx(tx, &event)
        .await
        .map_err(crate::api::access::map_queue_error)?;
    let audit_actor = match actor.kind {
        atrium_contracts::common::ActorKind::User => {
            AuditActor::user(input.created_by_account_id.unwrap_or(Uuid::nil()))
        }
        atrium_contracts::common::ActorKind::Agent => {
            AuditActor::agent_token(input.created_by_account_id.unwrap_or(Uuid::nil()))
        }
        atrium_contracts::common::ActorKind::Worker => Uuid::parse_str(&input.actor_id)
            .map_or_else(|_| AuditActor::system(), AuditActor::worker),
        atrium_contracts::common::ActorKind::System => AuditActor::system(),
    };
    let audit = AuditRecord::custom(audit_actor, "round.created")
        .with_project_id(input.project_id)
        .with_target_ref("round", round_id)
        .with_metadata(json!({
            "round_id": round_id.to_string(),
            "capture_id": input.capture_id.to_string(),
            "kind": "proof",
            "round_number": round_number,
            "task_id": input.task_id.to_string(),
            "run_id": input.run_id.to_string(),
            "artifact_count": input.artifacts.len(),
        }));
    let context = request_context_default();
    record_audit_in_tx(tx, &context, audit).await?;
    repo::load_round_view(tx.as_mut(), round_id)
        .await?
        .ok_or_else(ApiError::internal_error)
}

/// Commits a proof round through the service seam (convenience for tests/P5-06 adapters).
///
/// # Errors
///
/// Same as [`create_proof_round_in_tx`].
pub async fn create_proof_round(
    pool: &PgPool,
    input: &ProofRoundInput,
    now: OffsetDateTime,
) -> ApiResult<RoundView> {
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    let view = create_proof_round_in_tx(&mut tx, input, now).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(view)
}

/// Loads bounded, delimited, untrusted visual evidence for a task's intake captures.
///
/// This is the prompt provider seam consumed by P5-06/P2-05 renderers; it returns `None` when
/// the task has no intake capture with annotations/notes or evidence.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_visual_prompt_context(
    pool: &PgPool,
    task_id: Uuid,
    limits: &core_visual::VisualContextLimits,
) -> ApiResult<Option<String>> {
    let mut connection = pool
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let rounds = sqlx::query(
        "SELECT id, capture_id FROM visual_rounds WHERE task_id = $1 \
         ORDER BY round_number ASC LIMIT 20",
    )
    .bind(task_id)
    .fetch_all(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let mut captures = Vec::new();
    let mut seen_captures = BTreeSet::new();
    for row in &rounds {
        let round_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let capture_id: Uuid = row
            .try_get("capture_id")
            .map_err(|_| ApiError::internal_error())?;
        if !seen_captures.insert(capture_id) {
            continue;
        }
        let Some(capture_row) = repo::load_capture_row(&mut connection, capture_id).await? else {
            continue;
        };
        let capture_view = repo::capture_view_from_row(&mut connection, &capture_row).await?;
        let mut annotations = Vec::with_capacity(capture_view.capture.annotations.len());
        for annotation in &capture_view.capture.annotations {
            let annotation_type = match &annotation.shape {
                AnnotationShape::Rectangle { .. } => "rectangle",
                AnnotationShape::Ellipse { .. } => "ellipse",
                AnnotationShape::Arrow { .. } => "arrow",
                AnnotationShape::Freehand { .. } => "freehand",
                AnnotationShape::Pin { .. } => "pin",
            };
            let geometry =
                serde_json::to_value(&annotation.shape).map_err(|_| ApiError::internal_error())?;
            let style =
                serde_json::to_value(&annotation.style).map_err(|_| ApiError::internal_error())?;
            let time = annotation
                .time
                .as_ref()
                .map(serde_json::to_value)
                .transpose()
                .map_err(|_| ApiError::internal_error())?;
            annotations.push(core_visual::VisualPromptAnnotation {
                id: annotation.id.to_string(),
                annotation_type: annotation_type.to_owned(),
                geometry,
                style,
                time,
                note: annotation.note.clone(),
            });
        }
        captures.push(core_visual::VisualPromptCapture {
            capture_id: capture_id.to_string(),
            round_id: Some(round_id.to_string()),
            kind: capture_kind_str(capture_row.kind).to_owned(),
            url: capture_view.capture.url.clone(),
            page_title: capture_view.capture.page_title.clone(),
            summary: capture_view.capture.summary.clone(),
            annotations,
        });
    }
    if captures.is_empty() {
        return Ok(None);
    }
    let caps = &visual_config().caps;
    let redaction = RedactionConfig::default();
    Ok(Some(core_visual::build_visual_prompt_context(
        &captures, limits, caps, &redaction,
    )))
}

/// Needs-attention projection derived from the same task/run/round snapshot as the board.
///
/// # Errors
///
/// Returns database/internal errors.
#[allow(clippy::too_many_lines)]
pub async fn load_needs_attention(
    state: &AppState,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<NeedsAttentionView> {
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let task_sql = format!(
        "SELECT {TASK_COLUMNS} FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND kind <> 'design_study' \
         ORDER BY priority DESC, created_at ASC, id ASC"
    );
    let task_rows = sqlx::query(sqlx::AssertSqlSafe(task_sql))
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let mut tasks = Vec::with_capacity(task_rows.len());
    for row in &task_rows {
        tasks.push(map_task_row(row).map_err(crate::api::access::map_queue_error)?);
    }
    let run_rows = sqlx::query(
        "SELECT r.id, r.task_id, r.status, r.failure_reason FROM runs r \
         JOIN tasks t ON t.id = r.task_id WHERE t.project_id = $1 \
         ORDER BY r.task_id ASC, r.attempt_number ASC, r.created_at ASC",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut latest_run: HashMap<Uuid, (String, Option<String>)> = HashMap::new();
    for row in &run_rows {
        let task_id: Uuid = row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?;
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let failure_reason: Option<String> = row
            .try_get("failure_reason")
            .map_err(|_| ApiError::internal_error())?;
        latest_run.insert(task_id, (status, failure_reason));
    }
    let round_rows = sqlx::query(
        "SELECT DISTINCT ON (task_id) task_id, id, kind, round_number FROM visual_rounds \
         WHERE project_id = $1 AND task_id IS NOT NULL \
         ORDER BY task_id ASC, round_number DESC",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut latest_round: HashMap<Uuid, (Uuid, String)> = HashMap::new();
    for row in &round_rows {
        let task_id: Uuid = row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?;
        let round_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let kind: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        latest_round.insert(task_id, (round_id, kind));
    }
    let mut items = Vec::new();
    let mut counts: BTreeMap<NeedsAttentionReason, u32> = BTreeMap::new();
    let redaction = RedactionConfig::default();
    for task in &tasks {
        // Finished work is immutable history and must never surface as an active
        // needs-attention item, even when its attempt or feedback counters are at their limits.
        if matches!(task.status, TaskStatus::Done | TaskStatus::Cancelled) {
            continue;
        }
        let mut reasons = Vec::new();
        let mut detail_parts = Vec::new();
        if task.status == TaskStatus::Blocked {
            reasons.push(NeedsAttentionReason::Blocked);
            if let Some(reason) = task.needs_attention_reason.as_deref() {
                detail_parts.push(core_visual::sanitize_plain_text(reason, 500, &redaction));
            }
        }
        if task.status == TaskStatus::Review {
            if task.kind == TaskKind::DesignStudy {
                reasons.push(NeedsAttentionReason::DesignDecisionPending);
            } else {
                reasons.push(NeedsAttentionReason::AwaitingHumanReview);
            }
        }
        if task.last_feedback_signature.is_some() && task.same_signature_streak >= 2 {
            reasons.push(NeedsAttentionReason::RepeatedFailureSignature);
        }
        if matches!(
            task.status,
            TaskStatus::Backlog | TaskStatus::Ready | TaskStatus::Blocked
        ) && task.attempts_used >= task.max_attempts
        {
            reasons.push(NeedsAttentionReason::AttemptsExhausted);
        }
        if let Some((_, failure_reason)) = latest_run.get(&task.id) {
            match failure_reason.as_deref() {
                Some(
                    "configuration_failed" | "reviewer_config_failed" | "audit_report_invalid",
                ) => {
                    reasons.push(NeedsAttentionReason::ConfigurationFailure);
                }
                Some("sandbox_unavailable" | "renderer_environment_failed") => {
                    reasons.push(NeedsAttentionReason::IntegrationRenderAttention);
                }
                _ => {}
            }
        }
        if task
            .needs_attention_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("merge_conflict"))
        {
            reasons.push(NeedsAttentionReason::MergeConflict);
        }
        if let Some((round_id, kind)) = latest_round.get(&task.id)
            && kind == "proof"
        {
            let confirmed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM visual_confirmations WHERE round_id = $1)",
            )
            .bind(round_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            if !confirmed {
                reasons.push(NeedsAttentionReason::ProofReady);
            }
        }
        reasons.sort_unstable();
        reasons.dedup();
        if reasons.is_empty() {
            continue;
        }
        for reason in &reasons {
            *counts.entry(*reason).or_insert(0) += 1;
        }
        let detail = if detail_parts.is_empty() {
            None
        } else {
            Some(bound_text(&detail_parts.join("; "), 500))
        };
        items.push(NeedsAttentionItemView {
            task_id: TaskId::from_uuid(task.id),
            title: task.title.clone(),
            kind: WireTaskKind::from(task.kind),
            status: WireTaskStatus::from(task.status),
            priority: task.priority,
            reasons,
            detail,
        });
    }
    items.sort_by(|left, right| {
        right
            .priority
            .cmp(&left.priority)
            .then_with(|| left.task_id.as_uuid().cmp(&right.task_id.as_uuid()))
    });
    let total = u32::try_from(items.len()).unwrap_or(u32::MAX);
    let truncated = items.len() > MAX_NEEDS_ATTENTION_ITEMS;
    items.truncate(MAX_NEEDS_ATTENTION_ITEMS);
    let counts: Vec<NeedsAttentionCountView> = counts
        .into_iter()
        .map(|(reason, count)| NeedsAttentionCountView { reason, count })
        .collect();
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(NeedsAttentionView {
        project_id: ProjectId::from_uuid(project_id),
        generated_at: timestamp_from_datetime(now)?,
        total,
        counts,
        items,
        truncated,
    })
}

fn capture_list_scope(project_id: Uuid, query: &CaptureListQuery) -> String {
    format!(
        "captures:v1:project={project_id}:task={}:run={}:round={}:kind={}:source={}:after={}:before={}",
        query.task_id.map_or_else(String::new, |id| id.to_string()),
        query.run_id.map_or_else(String::new, |id| id.to_string()),
        query.round_id.map_or_else(String::new, |id| id.to_string()),
        query.kind.map_or("", capture_kind_str),
        query.source.map_or("", capture_source_str),
        query
            .created_after
            .map_or_else(String::new, |ts| ts.to_string()),
        query
            .created_before
            .map_or_else(String::new, |ts| ts.to_string()),
    )
}

/// Lists captures for a project with cursor pagination and filters.
///
/// # Errors
///
/// Returns cursor/validation/database errors.
pub async fn list_captures(
    state: &AppState,
    project_id: Uuid,
    query: &CaptureListQuery,
) -> ApiResult<CapturePage> {
    query.validate().map_err(body_validation_failed)?;
    let scope = capture_list_scope(project_id, query);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let before = cursor
        .map(|position| Ok::<_, ApiError>((datetime_from_micros(position.key)?, position.id)))
        .transpose()?;
    let limit = query
        .limit
        .unwrap_or(atrium_contracts::common::DEFAULT_PAGE_LIMIT);
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let created_after = query
        .created_after
        .map(datetime_from_timestamp)
        .transpose()?;
    let created_before = query
        .created_before
        .map(datetime_from_timestamp)
        .transpose()?;
    let (items, has_more) = repo::list_capture_views(
        &mut connection,
        project_id,
        query.task_id.map(TaskId::as_uuid),
        query.run_id.map(RunId::as_uuid),
        query.round_id.map(RoundId::as_uuid),
        query.kind,
        query.source,
        created_after,
        created_before,
        before,
        limit,
    )
    .await?;
    let next_cursor = if has_more {
        items
            .last()
            .map(|item| {
                let created_at = datetime_from_timestamp(item.capture.created_at)?;
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(created_at)?,
                        id: item.capture.id.as_uuid(),
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    Ok(CursorPage::new(items, next_cursor))
}

/// Lists rounds for a task with cursor pagination and optional kind filter.
///
/// # Errors
///
/// Returns cursor/validation/database errors.
pub async fn list_rounds_for_task(
    state: &AppState,
    task_id: Uuid,
    query: &RoundListQuery,
) -> ApiResult<RoundPage> {
    query.validate().map_err(body_validation_failed)?;
    let scope = format!(
        "task_rounds:v1:task={task_id}:kind={}",
        query.round_kind_str()
    );
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let before = cursor
        .map(|position| Ok::<_, ApiError>((datetime_from_micros(position.key)?, position.id)))
        .transpose()?;
    let limit = query
        .limit
        .unwrap_or(atrium_contracts::common::DEFAULT_PAGE_LIMIT);
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let (items, has_more) =
        repo::list_round_views_for_task(&mut connection, task_id, query.kind, before, limit)
            .await?;
    let next_cursor = if has_more {
        items
            .last()
            .map(|item| {
                let created_at = datetime_from_timestamp(item.round.created_at)?;
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(created_at)?,
                        id: item.round.id.as_uuid(),
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    Ok(CursorPage::new(items, next_cursor))
}

trait RoundListQueryExt {
    fn round_kind_str(&self) -> &'static str;
}

impl RoundListQueryExt for RoundListQuery {
    fn round_kind_str(&self) -> &'static str {
        self.kind.map_or("", round_kind_str)
    }
}

/// Lists comments for a target with cursor pagination.
///
/// # Errors
///
/// Returns cursor/validation/database errors.
pub async fn list_comments_page(
    state: &AppState,
    project_id: Uuid,
    target_kind: CommentTargetKind,
    target_id: Uuid,
    query: &CommentListQuery,
) -> ApiResult<CommentPage> {
    query.validate().map_err(body_validation_failed)?;
    let scope = format!(
        "comments:v1:project={project_id}:kind={}:target={target_id}",
        target_kind.as_str()
    );
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let before = cursor
        .map(|position| Ok::<_, ApiError>((datetime_from_micros(position.key)?, position.id)))
        .transpose()?;
    let limit = query
        .limit
        .unwrap_or(atrium_contracts::common::DEFAULT_PAGE_LIMIT);
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let (items, has_more) = repo::list_comments(
        &mut connection,
        project_id,
        target_kind,
        target_id,
        before,
        limit,
    )
    .await?;
    let next_cursor = if has_more {
        items
            .last()
            .map(|item| {
                let created_at = datetime_from_timestamp(item.created_at)?;
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(created_at)?,
                        id: item.id.as_uuid(),
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    Ok(CursorPage::new(items, next_cursor))
}

/// Lists notifications for an account with cursor pagination and unread filter.
///
/// # Errors
///
/// Returns cursor/validation/database errors.
pub async fn list_notifications_page(
    state: &AppState,
    account_id: Uuid,
    query: &NotificationListQuery,
) -> ApiResult<NotificationPage> {
    query.validate().map_err(body_validation_failed)?;
    let unread_only = query.unread_only.unwrap_or(false);
    let scope = format!("notifications:v1:account={account_id}:unread={unread_only}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let before = cursor
        .map(|position| Ok::<_, ApiError>((datetime_from_micros(position.key)?, position.id)))
        .transpose()?;
    let limit = query
        .limit
        .unwrap_or(atrium_contracts::common::DEFAULT_PAGE_LIMIT);
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let (items, has_more) =
        repo::list_notifications(&mut connection, account_id, unread_only, before, limit).await?;
    let next_cursor = if has_more {
        items
            .last()
            .map(|item| {
                let created_at = datetime_from_timestamp(item.created_at)?;
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(created_at)?,
                        id: item.id.as_uuid(),
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    Ok(CursorPage::new(items, next_cursor))
}

/// Returns the unread notification count for an account.
///
/// # Errors
///
/// Returns database errors.
pub async fn notification_unread_count(state: &AppState, account_id: Uuid) -> ApiResult<u64> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    repo::unread_notification_count(&mut connection, account_id).await
}

/// Marks one own notification read (other accounts' ids return None -> 404).
///
/// # Errors
///
/// Returns database errors.
pub async fn mark_notification_read(
    state: &AppState,
    account_id: Uuid,
    notification_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<Option<NotificationView>> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    repo::mark_notification_read(&mut connection, notification_id, account_id, now).await
}

/// Marks all own notifications read.
///
/// # Errors
///
/// Returns database errors.
pub async fn mark_all_notifications_read(
    state: &AppState,
    account_id: Uuid,
    up_to: Option<Timestamp>,
    now: OffsetDateTime,
) -> ApiResult<u64> {
    let up_to = up_to.map(datetime_from_timestamp).transpose()?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    repo::mark_all_notifications_read(&mut connection, account_id, up_to, now).await
}

/// Returns artifact ids/sha for a capture's media/trace (used by tests/integration).
///
/// # Errors
///
/// Returns not-found/database errors.
pub async fn capture_artifact_ids(
    state: &AppState,
    capture_id: Uuid,
) -> ApiResult<(Uuid, Option<Uuid>)> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let row = repo::load_capture_row(&mut connection, capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok((row.media_artifact_id, row.trace_artifact_id))
}

/// Sets a response replay header value.
///
/// # Errors
///
/// Returns internal error if header construction fails.
pub fn idempotent_replay_header() -> ApiResult<HeaderValue> {
    HeaderValue::from_str("true").map_err(|_| ApiError::internal_error())
}

/// Returns the default unavailable derivation summary.
#[must_use]
pub fn derivation_unavailable() -> DerivationSummaryView {
    DerivationSummaryView::unavailable("derivation_not_configured")
}

/// Returns a zeroed page for empty collections.
#[must_use]
pub fn empty_capture_page() -> CapturePage {
    CursorPage::empty()
}

/// Convenience wrapper creating a task link response for tests without HTTP.
#[must_use]
pub fn intake_link_view(
    project_id: Uuid,
    task_id: Uuid,
    capture_id: Uuid,
    round_id: Uuid,
    kind: IntakeLinkKind,
    created_at: Timestamp,
) -> IntakeTaskLinkView {
    IntakeTaskLinkView {
        project_id: ProjectId::from_uuid(project_id),
        task_id: TaskId::from_uuid(task_id),
        capture_id: CaptureId::from_uuid(capture_id),
        round_id: RoundId::from_uuid(round_id),
        kind,
        created_at,
    }
}
