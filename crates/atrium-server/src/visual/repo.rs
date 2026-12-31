//! PostgreSQL persistence and read-model mapping for the visual module (P5-02/P5-07).
//!
//! All SQL is parameterized; submission rows/annotations are immutable and write helpers always
//! run inside the caller's transaction so events/audit/link rows commit or roll back atomically.

use atrium_contracts::capture::{
    Annotation, AnnotationShape, AnnotationStyle, AnnotationTime, AnnotationTimePoint,
    AnnotationTimeRange, CAPTURE_SCHEMA_VERSION, CaptureKind, CaptureMedia, CaptureSource,
    CaptureViewport, RoundArtifact, RoundArtifactKind, RoundKind, VisualCapture, VisualRound,
};
use atrium_contracts::common::{ActorKind, ActorRef, CursorPage};
use atrium_contracts::ids::{
    AccountId, AnnotationId, ArtifactId, CaptureId, ProjectId, RoundId, RunId, Sha256Hash, TaskId,
};
use atrium_contracts::visual::{
    CaptureStatus, CaptureView, CommentId, CommentTargetKind, CommentView, DerivationStatus,
    DerivationSummaryView, DerivedArtifactKind, DerivedArtifactView, IntakeLinkKind,
    IntakeTaskLinkView, NotificationId, NotificationKind, NotificationView, RoundStatus, RoundView,
    VisualConfirmationView,
};
use serde_json::Value;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::access::Actor;
use crate::api::http::{
    CursorPosition, database_error, datetime_micros, lock_error, timestamp_from_datetime,
};
use crate::authz::AccessPolicy;
use crate::error::{ApiError, ApiResult};
use crate::queue::QueueError;

const CAPTURE_COLUMNS: &str = concat!(
    "c.id, c.project_id, COALESCE(c.task_id, link.task_id) AS task_id, ",
    "COALESCE(c.run_id, link.run_id) AS run_id, c.round_id, c.kind, c.source, c.url, ",
    "c.page_title, c.viewport_width, c.viewport_height, c.device_scale_factor, c.scroll_x, ",
    "c.scroll_y, c.media_width, c.media_height, c.duration_ms, c.fps, c.frame_count, ",
    "c.summary, c.source_client, c.created_by_kind, c.created_by_id, c.created_at, ",
    "c.submitted_at, c.media_artifact_id, c.trace_artifact_id, ",
    "ma.sha256 AS media_sha256, ma.mime AS media_mime, ma.size_bytes AS media_size_bytes, ",
    "ta.sha256 AS trace_sha256, r.kind AS round_kind, r.round_number AS round_number, ",
    "r.source_client AS round_source_client"
);

const CAPTURE_FROM: &str = concat!(
    " FROM visual_captures c ",
    "LEFT JOIN artifacts ma ON ma.id = c.media_artifact_id ",
    "LEFT JOIN artifacts ta ON ta.id = c.trace_artifact_id ",
    "LEFT JOIN visual_rounds r ON r.id = c.round_id ",
    "LEFT JOIN LATERAL (",
    "  SELECT tl.task_id, rl.run_id FROM visual_task_links tl ",
    "  JOIN visual_rounds rl ON rl.id = tl.round_id ",
    "  WHERE tl.capture_id = c.id ORDER BY tl.created_at ASC, tl.id ASC LIMIT 1",
    ") link ON TRUE"
);

const ROUND_COLUMNS: &str = concat!(
    "id, project_id, task_id, run_id, capture_id, kind, round_number, previous_round_id, ",
    "summary, status, source_client, created_by_kind, created_by_id, created_at, submitted_at"
);

/// Minimal capture row loaded for views and authorization checks.
#[derive(Debug, Clone)]
pub struct CaptureRow {
    /// Capture id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Linked task (capture task or task link).
    pub task_id: Option<Uuid>,
    /// Linked run (capture run or task-link round run).
    pub run_id: Option<Uuid>,
    /// Original capture round.
    pub round_id: Uuid,
    /// Capture kind.
    pub kind: CaptureKind,
    /// Capture source.
    pub source: CaptureSource,
    /// URL.
    pub url: Option<String>,
    /// Page title.
    pub page_title: Option<String>,
    /// Viewport metadata.
    pub viewport: CaptureViewport,
    /// Media width.
    pub media_width: u32,
    /// Media height.
    pub media_height: u32,
    /// Video duration.
    pub duration_ms: Option<u64>,
    /// Video fps.
    pub fps: Option<f64>,
    /// Video frame count.
    pub frame_count: Option<u64>,
    /// Summary.
    pub summary: Option<String>,
    /// Source client label.
    pub source_client: Option<String>,
    /// Round kind of the original round.
    pub round_kind: Option<RoundKind>,
    /// Round number of the original round.
    pub round_number: Option<u32>,
    /// Round source client.
    pub round_source_client: Option<String>,
    /// Creating actor kind.
    pub created_by_kind: String,
    /// Creating actor id.
    pub created_by_id: String,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Submission timestamp.
    pub submitted_at: OffsetDateTime,
    /// Media artifact id.
    pub media_artifact_id: Uuid,
    /// Trace artifact id.
    pub trace_artifact_id: Option<Uuid>,
    /// Media artifact sha256.
    pub media_sha256: String,
    /// Media artifact mime.
    pub media_mime: String,
    /// Media artifact size.
    pub media_size_bytes: u64,
    /// Trace artifact sha256 (if any).
    pub trace_sha256: Option<String>,
}

/// Minimal round row loaded for views and authorization checks.
#[derive(Debug, Clone)]
pub struct RoundRow {
    /// Round id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Linked task.
    pub task_id: Option<Uuid>,
    /// Linked run.
    pub run_id: Option<Uuid>,
    /// Capture id.
    pub capture_id: Uuid,
    /// Round kind.
    pub kind: RoundKind,
    /// Monotonic round number.
    pub round_number: u32,
    /// Previous round id.
    pub previous_round_id: Option<Uuid>,
    /// Summary.
    pub summary: Option<String>,
    /// Status.
    pub status: String,
    /// Source client label.
    pub source_client: Option<String>,
    /// Creating actor kind.
    pub created_by_kind: String,
    /// Creating actor id.
    pub created_by_id: String,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Submission timestamp.
    pub submitted_at: OffsetDateTime,
}

fn actor_kind_from_str(kind: &str) -> ApiResult<ActorKind> {
    match kind {
        "user" => Ok(ActorKind::User),
        "agent" => Ok(ActorKind::Agent),
        "worker" => Ok(ActorKind::Worker),
        "system" => Ok(ActorKind::System),
        _ => Err(ApiError::internal_error()),
    }
}

/// Builds a contract actor reference from stored kind/id columns.
///
/// # Errors
///
/// Returns an internal error when the stored actor kind is malformed.
pub fn actor_ref(kind: &str, id: &str) -> ApiResult<ActorRef> {
    Ok(ActorRef::new(actor_kind_from_str(kind)?, id))
}

/// Converts a persisted actor reference to `(kind, id)` storage strings.
#[must_use]
pub fn actor_ref_columns(actor: &ActorRef) -> (String, String) {
    (actor.kind.as_str().to_owned(), actor.id.clone())
}

fn u64_from_i64(value: i64, context: &'static str) -> ApiResult<u64> {
    u64::try_from(value).map_err(|_| {
        tracing::error!(context, "stored visual integer column is malformed");
        ApiError::internal_error()
    })
}

fn u32_from_i32(value: i32) -> ApiResult<u32> {
    u32::try_from(value).map_err(|_| ApiError::internal_error())
}

#[allow(clippy::too_many_lines)]
fn map_capture_row(row: &PgRow) -> ApiResult<CaptureRow> {
    let kind_raw: String = row
        .try_get("kind")
        .map_err(|_| ApiError::internal_error())?;
    let source_raw: String = row
        .try_get("source")
        .map_err(|_| ApiError::internal_error())?;
    let kind = match kind_raw.as_str() {
        "screenshot" => CaptureKind::Screenshot,
        "video" => CaptureKind::Video,
        "trace" => CaptureKind::Trace,
        _ => return Err(ApiError::internal_error()),
    };
    let source = match source_raw.as_str() {
        "extension" => CaptureSource::Extension,
        "desktop" => CaptureSource::Desktop,
        "agent_proof" => CaptureSource::AgentProof,
        _ => return Err(ApiError::internal_error()),
    };
    let round_kind_raw: Option<String> = row
        .try_get("round_kind")
        .map_err(|_| ApiError::internal_error())?;
    let round_kind = round_kind_raw
        .as_deref()
        .map(parse_round_kind)
        .transpose()?;
    let round_number_raw: Option<i32> = row
        .try_get("round_number")
        .map_err(|_| ApiError::internal_error())?;
    let duration_raw: Option<i64> = row
        .try_get("duration_ms")
        .map_err(|_| ApiError::internal_error())?;
    let frame_raw: Option<i64> = row
        .try_get("frame_count")
        .map_err(|_| ApiError::internal_error())?;
    let size_raw: i64 = row
        .try_get("media_size_bytes")
        .map_err(|_| ApiError::internal_error())?;
    let trace_sha: Option<String> = row
        .try_get("trace_sha256")
        .map_err(|_| ApiError::internal_error())?;
    Ok(CaptureRow {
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
        round_id: row
            .try_get("round_id")
            .map_err(|_| ApiError::internal_error())?,
        kind,
        source,
        url: row.try_get("url").map_err(|_| ApiError::internal_error())?,
        page_title: row
            .try_get("page_title")
            .map_err(|_| ApiError::internal_error())?,
        viewport: CaptureViewport {
            width: u32_from_i32(
                row.try_get("viewport_width")
                    .map_err(|_| ApiError::internal_error())?,
            )?,
            height: u32_from_i32(
                row.try_get("viewport_height")
                    .map_err(|_| ApiError::internal_error())?,
            )?,
            device_scale_factor: row
                .try_get("device_scale_factor")
                .map_err(|_| ApiError::internal_error())?,
            scroll_x: row
                .try_get("scroll_x")
                .map_err(|_| ApiError::internal_error())?,
            scroll_y: row
                .try_get("scroll_y")
                .map_err(|_| ApiError::internal_error())?,
        },
        media_width: u32_from_i32(
            row.try_get("media_width")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        media_height: u32_from_i32(
            row.try_get("media_height")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        duration_ms: duration_raw
            .map(|value| u64_from_i64(value, "capture duration"))
            .transpose()?,
        fps: row.try_get("fps").map_err(|_| ApiError::internal_error())?,
        frame_count: frame_raw
            .map(|value| u64_from_i64(value, "capture frame count"))
            .transpose()?,
        summary: row
            .try_get("summary")
            .map_err(|_| ApiError::internal_error())?,
        source_client: row
            .try_get("source_client")
            .map_err(|_| ApiError::internal_error())?,
        round_kind,
        round_number: round_number_raw.map(u32_from_i32).transpose()?,
        round_source_client: row
            .try_get("round_source_client")
            .map_err(|_| ApiError::internal_error())?,
        created_by_kind: row
            .try_get("created_by_kind")
            .map_err(|_| ApiError::internal_error())?,
        created_by_id: row
            .try_get("created_by_id")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        submitted_at: row
            .try_get("submitted_at")
            .map_err(|_| ApiError::internal_error())?,
        media_artifact_id: row
            .try_get("media_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        trace_artifact_id: row
            .try_get("trace_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        media_sha256: row
            .try_get("media_sha256")
            .map_err(|_| ApiError::internal_error())?,
        media_mime: row
            .try_get("media_mime")
            .map_err(|_| ApiError::internal_error())?,
        media_size_bytes: u64_from_i64(size_raw, "artifact size")?,
        trace_sha256: trace_sha,
    })
}

fn parse_round_kind(raw: &str) -> ApiResult<RoundKind> {
    match raw {
        "intake" => Ok(RoundKind::Intake),
        "proof" => Ok(RoundKind::Proof),
        "revision" => Ok(RoundKind::Revision),
        _ => Err(ApiError::internal_error()),
    }
}

pub(super) fn parse_round_artifact_kind(raw: &str) -> ApiResult<RoundArtifactKind> {
    match raw {
        "annotated_png" => Ok(RoundArtifactKind::AnnotatedPng),
        "screenshot" => Ok(RoundArtifactKind::Screenshot),
        "video" => Ok(RoundArtifactKind::Video),
        "contact_sheet" => Ok(RoundArtifactKind::ContactSheet),
        "trace" => Ok(RoundArtifactKind::Trace),
        "manifest" => Ok(RoundArtifactKind::Manifest),
        _ => Err(ApiError::internal_error()),
    }
}

pub(super) fn round_artifact_kind_str(kind: RoundArtifactKind) -> &'static str {
    match kind {
        RoundArtifactKind::AnnotatedPng => "annotated_png",
        RoundArtifactKind::Screenshot => "screenshot",
        RoundArtifactKind::Video => "video",
        RoundArtifactKind::ContactSheet => "contact_sheet",
        RoundArtifactKind::Trace => "trace",
        RoundArtifactKind::Manifest => "manifest",
    }
}

/// Loads a capture row with joined artifact/round metadata.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_capture_row(
    connection: &mut PgConnection,
    capture_id: Uuid,
) -> Result<Option<CaptureRow>, QueueError> {
    let sql = format!("SELECT {CAPTURE_COLUMNS}{CAPTURE_FROM} WHERE c.id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(capture_id)
        .fetch_optional(&mut *connection)
        .await?;
    row.as_ref()
        .map(map_capture_row)
        .transpose()
        .map_err(|_| QueueError::CorruptRow("capture"))
}

pub(super) fn map_round_row(row: &PgRow) -> ApiResult<RoundRow> {
    let kind_raw: String = row
        .try_get("kind")
        .map_err(|_| ApiError::internal_error())?;
    let round_number_raw: i32 = row
        .try_get("round_number")
        .map_err(|_| ApiError::internal_error())?;
    Ok(RoundRow {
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
        capture_id: row
            .try_get("capture_id")
            .map_err(|_| ApiError::internal_error())?,
        kind: parse_round_kind(&kind_raw)?,
        round_number: u32_from_i32(round_number_raw)?,
        previous_round_id: row
            .try_get("previous_round_id")
            .map_err(|_| ApiError::internal_error())?,
        summary: row
            .try_get("summary")
            .map_err(|_| ApiError::internal_error())?,
        status: row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?,
        source_client: row
            .try_get("source_client")
            .map_err(|_| ApiError::internal_error())?,
        created_by_kind: row
            .try_get("created_by_kind")
            .map_err(|_| ApiError::internal_error())?,
        created_by_id: row
            .try_get("created_by_id")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        submitted_at: row
            .try_get("submitted_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

/// Loads a round row.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_round_row(
    connection: &mut PgConnection,
    round_id: Uuid,
) -> ApiResult<Option<RoundRow>> {
    let sql = format!("SELECT {ROUND_COLUMNS} FROM visual_rounds WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(round_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_round_row).transpose()
}

pub(super) fn map_annotation_row(row: &PgRow) -> ApiResult<Annotation> {
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let shape_type: String = row
        .try_get("shape_type")
        .map_err(|_| ApiError::internal_error())?;
    let geometry: Value = row
        .try_get("geometry")
        .map_err(|_| ApiError::internal_error())?;
    let style_value: Value = row
        .try_get("style")
        .map_err(|_| ApiError::internal_error())?;
    let style: AnnotationStyle =
        serde_json::from_value(style_value).map_err(|_| ApiError::internal_error())?;
    let shape: AnnotationShape =
        serde_json::from_value(geometry).map_err(|_| ApiError::internal_error())?;
    let time_at: Option<i64> = row
        .try_get("time_at_ms")
        .map_err(|_| ApiError::internal_error())?;
    let time_start: Option<i64> = row
        .try_get("time_start_ms")
        .map_err(|_| ApiError::internal_error())?;
    let time_end: Option<i64> = row
        .try_get("time_end_ms")
        .map_err(|_| ApiError::internal_error())?;
    let time = if let Some(at) = time_at {
        Some(AnnotationTime::Point(AnnotationTimePoint {
            at_ms: u64_from_i64(at, "annotation time")?,
        }))
    } else if let (Some(start), Some(end)) = (time_start, time_end) {
        Some(AnnotationTime::Range(AnnotationTimeRange {
            start_ms: u64_from_i64(start, "annotation time start")?,
            end_ms: u64_from_i64(end, "annotation time end")?,
        }))
    } else {
        None
    };
    let _ = shape_type;
    let author_kind: String = row
        .try_get("author_kind")
        .map_err(|_| ApiError::internal_error())?;
    let author_id: String = row
        .try_get("author_id")
        .map_err(|_| ApiError::internal_error())?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|_| ApiError::internal_error())?;
    Ok(Annotation {
        id: AnnotationId::from_uuid(id),
        shape,
        style,
        time,
        note: row
            .try_get("note")
            .map_err(|_| ApiError::internal_error())?,
        author: Some(actor_ref(&author_kind, &author_id)?),
        created_at: Some(timestamp_from_datetime(created_at)?),
    })
}

/// Loads annotations for a capture in stored creation order.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_annotations_for_capture(
    connection: &mut PgConnection,
    capture_id: Uuid,
) -> Result<Vec<Annotation>, QueueError> {
    let rows = sqlx::query(
        "SELECT id, shape_type, geometry, style, time_at_ms, time_start_ms, time_end_ms, note, \
         author_kind, author_id, created_at FROM visual_annotations \
         WHERE capture_id = $1 ORDER BY ordinal ASC",
    )
    .bind(capture_id)
    .fetch_all(&mut *connection)
    .await?;
    rows.iter()
        .map(|row| {
            map_annotation_row(row).map_err(|_| QueueError::CorruptRow("capture annotation"))
        })
        .collect()
}

fn parse_derived_kind(raw: &str) -> ApiResult<DerivedArtifactKind> {
    match raw {
        "thumbnail" => Ok(DerivedArtifactKind::Thumbnail),
        "annotated_png" => Ok(DerivedArtifactKind::AnnotatedPng),
        "contact_sheet" => Ok(DerivedArtifactKind::ContactSheet),
        "frame" => Ok(DerivedArtifactKind::Frame),
        "manifest" => Ok(DerivedArtifactKind::Manifest),
        _ => Err(ApiError::internal_error()),
    }
}

pub(super) async fn load_derived_summary(
    connection: &mut PgConnection,
    capture_id: Option<Uuid>,
    round_id: Option<Uuid>,
) -> ApiResult<DerivationSummaryView> {
    // Apply the same source, scope, kind and retention rules as direct reads.
    let sql = format!(
        "SELECT d.artifact_id, d.kind, d.source_artifact_id, d.metadata, artifacts.sha256,
         artifacts.mime, artifacts.size_bytes, d.created_at FROM visual_derived_artifacts d
         JOIN artifacts ON artifacts.id=d.id AND artifacts.id=d.artifact_id
         {} WHERE (d.capture_id=$1 OR d.round_id=$2) AND origin.parent_key IS NOT NULL
         ORDER BY d.created_at ASC, d.id ASC",
        crate::artifacts::service::DERIVATION_ORIGIN
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(capture_id)
        .bind(round_id)
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    if rows.is_empty() {
        let config = super::media::visual_config();
        return Ok(
            if config.png_thumbnails || config.png_annotated || config.webm_contact_sheets {
                DerivationSummaryView::unavailable("preview_unavailable")
            } else {
                DerivationSummaryView::default()
            },
        );
    }
    let mut artifacts = Vec::with_capacity(rows.len());
    for row in &rows {
        let kind_raw: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        let sha_raw: String = row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?;
        let size_raw: i64 = row
            .try_get("size_bytes")
            .map_err(|_| ApiError::internal_error())?;
        let metadata: Value = row
            .try_get("metadata")
            .map_err(|_| ApiError::internal_error())?;
        let kind = parse_derived_kind(&kind_raw)?;
        let timestamps_ms = if kind == DerivedArtifactKind::ContactSheet {
            let Ok(times) = serde_json::from_value::<[u32; 4]>(metadata["timestamps_ms"].clone())
            else {
                continue;
            };
            if times[3] > 10_000 || !times.windows(2).all(|pair| pair[0] < pair[1]) {
                continue;
            }
            Some(times)
        } else {
            None
        };
        artifacts.push(DerivedArtifactView {
            artifact_id: ArtifactId::from_uuid(
                row.try_get("artifact_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            kind,
            timestamps_ms,
            source_artifact_id: ArtifactId::from_uuid(
                row.try_get("source_artifact_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            sha256: Sha256Hash::parse(&sha_raw).map_err(|_| ApiError::internal_error())?,
            mime: row
                .try_get("mime")
                .map_err(|_| ApiError::internal_error())?,
            size_bytes: u64_from_i64(size_raw, "derived size")?,
            width: metadata
                .get("width")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok()),
            height: metadata
                .get("height")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok()),
            status: DerivationStatus::Ready,
            created_at: timestamp_from_datetime(
                row.try_get("created_at")
                    .map_err(|_| ApiError::internal_error())?,
            )?,
        });
    }
    if artifacts.is_empty() {
        return Ok(DerivationSummaryView::unavailable("preview_unavailable"));
    }
    Ok(DerivationSummaryView {
        status: DerivationStatus::Ready,
        reason: None,
        artifacts,
    })
}

/// Builds a capture contract view from a loaded capture row.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn capture_view_from_row(
    connection: &mut PgConnection,
    row: &CaptureRow,
) -> ApiResult<CaptureView> {
    let annotations = load_annotations_for_capture(&mut *connection, row.id).await?;
    let capture = visual_capture(row, annotations)?;
    let derivation = load_derived_summary(&mut *connection, Some(row.id), None).await?;
    let source_client = row
        .source_client
        .clone()
        .or_else(|| row.round_source_client.clone());
    Ok(CaptureView {
        capture,
        status: CaptureStatus::Submitted,
        round_kind: row.round_kind,
        round_number: row.round_number,
        source_client,
        derivation,
    })
}

pub(super) fn visual_capture(
    row: &CaptureRow,
    annotations: Vec<Annotation>,
) -> ApiResult<VisualCapture> {
    let media = CaptureMedia {
        artifact_id: ArtifactId::from_uuid(row.media_artifact_id),
        sha256: Sha256Hash::parse(&row.media_sha256).map_err(|_| ApiError::internal_error())?,
        mime: row.media_mime.clone(),
        size_bytes: row.media_size_bytes,
        width: row.media_width,
        height: row.media_height,
        duration_ms: row.duration_ms,
        fps: row.fps,
        frame_count: row.frame_count,
    };
    Ok(VisualCapture {
        schema_version: CAPTURE_SCHEMA_VERSION,
        id: CaptureId::from_uuid(row.id),
        project_id: ProjectId::from_uuid(row.project_id),
        task_id: row.task_id.map(TaskId::from_uuid),
        run_id: row.run_id.map(RunId::from_uuid),
        round_id: Some(RoundId::from_uuid(row.round_id)),
        kind: row.kind,
        source: row.source,
        created_at: timestamp_from_datetime(row.created_at)?,
        created_by: actor_ref(&row.created_by_kind, &row.created_by_id)?,
        url: row.url.clone(),
        page_title: row.page_title.clone(),
        viewport: row.viewport.clone(),
        media,
        annotations,
        trace_artifact_id: row.trace_artifact_id.map(ArtifactId::from_uuid),
        summary: row.summary.clone(),
    })
}

/// Loads a complete capture view.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_capture_view(
    connection: &mut PgConnection,
    capture_id: Uuid,
) -> ApiResult<Option<CaptureView>> {
    let Some(row) = load_capture_row(&mut *connection, capture_id).await? else {
        return Ok(None);
    };
    Ok(Some(capture_view_from_row(connection, &row).await?))
}

/// Loads round artifacts in ordinal order.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_round_artifacts(
    connection: &mut PgConnection,
    round_id: Uuid,
) -> ApiResult<Vec<RoundArtifact>> {
    let rows = sqlx::query(
        "SELECT ra.kind, ra.artifact_id, a.sha256 FROM visual_round_artifacts ra \
         JOIN artifacts a ON a.id = ra.artifact_id \
         WHERE ra.round_id = $1 ORDER BY ra.ordinal ASC",
    )
    .bind(round_id)
    .fetch_all(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let mut artifacts = Vec::with_capacity(rows.len());
    for row in &rows {
        let kind_raw: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        let sha_raw: String = row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?;
        artifacts.push(RoundArtifact {
            kind: parse_round_artifact_kind(&kind_raw)?,
            artifact_id: ArtifactId::from_uuid(
                row.try_get("artifact_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            sha256: Sha256Hash::parse(&sha_raw).map_err(|_| ApiError::internal_error())?,
        });
    }
    Ok(artifacts)
}

/// Loads the latest confirmation for a round, if any.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_latest_confirmation(
    connection: &mut PgConnection,
    round_id: Uuid,
) -> ApiResult<Option<VisualConfirmationView>> {
    let row = sqlx::query(
        "SELECT project_id, task_id, round_id, actor_account_id, note, created_at \
         FROM visual_confirmations WHERE round_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(round_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(VisualConfirmationView {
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
    }))
}

/// Builds a round contract view from a loaded round row.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn round_view_from_row(
    connection: &mut PgConnection,
    row: &RoundRow,
) -> ApiResult<RoundView> {
    let artifacts = load_round_artifacts(&mut *connection, row.id).await?;
    let confirmation = load_latest_confirmation(&mut *connection, row.id).await?;
    let derivation = load_derived_summary(&mut *connection, None, Some(row.id)).await?;
    let round = visual_round(row, artifacts)?;
    Ok(RoundView {
        round,
        status: RoundStatus::Submitted,
        source_client: row.source_client.clone(),
        submitted_at: Some(timestamp_from_datetime(row.submitted_at)?),
        derivation,
        confirmation,
    })
}

pub(super) fn visual_round(
    row: &RoundRow,
    artifacts: Vec<RoundArtifact>,
) -> ApiResult<VisualRound> {
    Ok(VisualRound {
        schema_version: CAPTURE_SCHEMA_VERSION,
        id: RoundId::from_uuid(row.id),
        project_id: ProjectId::from_uuid(row.project_id),
        task_id: row.task_id.map(TaskId::from_uuid),
        run_id: row.run_id.map(RunId::from_uuid),
        capture_id: CaptureId::from_uuid(row.capture_id),
        kind: row.kind,
        round_number: row.round_number,
        previous_round_id: row.previous_round_id.map(RoundId::from_uuid),
        created_at: timestamp_from_datetime(row.created_at)?,
        created_by: actor_ref(&row.created_by_kind, &row.created_by_id)?,
        summary: row.summary.clone(),
        artifacts,
    })
}

/// Loads a complete round view.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_round_view(
    connection: &mut PgConnection,
    round_id: Uuid,
) -> ApiResult<Option<RoundView>> {
    let Some(row) = load_round_row(&mut *connection, round_id).await? else {
        return Ok(None);
    };
    Ok(Some(round_view_from_row(connection, &row).await?))
}

// The API displays milliseconds. Construct keyset cursors from the original
// PostgreSQL ordering pair or items in the same millisecond can disappear.
fn next_position(rows: &[PgRow], limit: usize) -> ApiResult<Option<CursorPosition>> {
    if rows.len() <= limit || limit == 0 {
        return Ok(None);
    }
    let row = &rows[limit - 1];
    let at = row
        .try_get("created_at")
        .map_err(|_| ApiError::internal_error())?;
    Ok(Some(CursorPosition {
        key: datetime_micros(at)?,
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
    }))
}

/// Lists rounds for a task ordered newest-first with keyset cursor.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn list_round_views_for_task(
    connection: &mut PgConnection,
    task_id: Uuid,
    kind: Option<RoundKind>,
    before: Option<(OffsetDateTime, Uuid)>,
    limit: u32,
) -> ApiResult<(Vec<RoundView>, Option<CursorPosition>)> {
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(ROUND_COLUMNS);
    builder.push(" FROM visual_rounds WHERE task_id = ");
    builder.push_bind(task_id);
    if let Some(kind) = kind {
        let kind_str = match kind {
            RoundKind::Intake => "intake",
            RoundKind::Proof => "proof",
            RoundKind::Revision => "revision",
        };
        builder.push(" AND kind = ").push_bind(kind_str);
    }
    if let Some((created_at, id)) = before {
        builder.push(" AND (created_at, id) < (");
        builder.push_bind(created_at);
        builder.push(", ");
        builder.push_bind(id);
        builder.push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let page_len = usize::try_from(limit).unwrap_or(usize::MAX);
    let next = next_position(&rows, page_len)?;
    let mut views = Vec::with_capacity(rows.len().min(page_len));
    for row in rows.iter().take(page_len) {
        let record = map_round_row(row)?;
        views.push(round_view_from_row(&mut *connection, &record).await?);
    }
    Ok((views, next))
}

/// Lists capture views for a project with optional filters and keyset cursor.
///
/// # Errors
///
/// Returns database/internal errors.
#[allow(clippy::too_many_arguments)]
pub async fn list_capture_views(
    connection: &mut PgConnection,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    round_id: Option<Uuid>,
    kind: Option<CaptureKind>,
    source: Option<CaptureSource>,
    created_after: Option<OffsetDateTime>,
    created_before: Option<OffsetDateTime>,
    before: Option<(OffsetDateTime, Uuid)>,
    limit: u32,
) -> ApiResult<(Vec<CaptureView>, Option<CursorPosition>)> {
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(CAPTURE_COLUMNS);
    builder.push(CAPTURE_FROM);
    builder.push(" WHERE c.project_id = ").push_bind(project_id);
    if let Some(task_id) = task_id {
        builder
            .push(" AND COALESCE(c.task_id, link.task_id) = ")
            .push_bind(task_id);
    }
    if let Some(run_id) = run_id {
        builder
            .push(" AND COALESCE(c.run_id, link.run_id) = ")
            .push_bind(run_id);
    }
    if let Some(round_id) = round_id {
        builder.push(" AND c.round_id = ").push_bind(round_id);
    }
    if let Some(kind) = kind {
        let kind_str = match kind {
            CaptureKind::Screenshot => "screenshot",
            CaptureKind::Video => "video",
            CaptureKind::Trace => "trace",
        };
        builder.push(" AND c.kind = ").push_bind(kind_str);
    }
    if let Some(source) = source {
        let source_str = match source {
            CaptureSource::Extension => "extension",
            CaptureSource::Desktop => "desktop",
            CaptureSource::AgentProof => "agent_proof",
        };
        builder.push(" AND c.source = ").push_bind(source_str);
    }
    if let Some(created_after) = created_after {
        builder
            .push(" AND c.created_at >= ")
            .push_bind(created_after);
    }
    if let Some(created_before) = created_before {
        builder
            .push(" AND c.created_at < ")
            .push_bind(created_before);
    }
    if let Some((created_at, id)) = before {
        builder.push(" AND (c.created_at, c.id) < (");
        builder.push_bind(created_at);
        builder.push(", ");
        builder.push_bind(id);
        builder.push(")");
    }
    builder
        .push(" ORDER BY c.created_at DESC, c.id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let page_len = usize::try_from(limit).unwrap_or(usize::MAX);
    let next = next_position(&rows, page_len)?;
    let mut views = Vec::with_capacity(rows.len().min(page_len));
    for row in rows.iter().take(page_len) {
        let record = map_capture_row(row)?;
        views.push(capture_view_from_row(&mut *connection, &record).await?);
    }
    Ok((views, next))
}

/// Inserts one artifact metadata row inside a transaction.
///
/// # Errors
///
/// Returns database errors.
#[allow(clippy::too_many_arguments)]
pub async fn insert_artifact_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    uploaded_by: Option<Uuid>,
    filename: &str,
    mime: &str,
    size_bytes: u64,
    sha256: &str,
    storage_key: &str,
    kind: &str,
    created_at: OffsetDateTime,
    retention_until: Option<OffsetDateTime>,
) -> ApiResult<()> {
    let size = i64::try_from(size_bytes).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, task_id, run_id, uploaded_by, filename, mime, \
         size_bytes, sha256, storage_key, kind, created_at, updated_at, retention_until) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12, $13)",
    )
    .bind(id)
    .bind(project_id)
    .bind(task_id)
    .bind(run_id)
    .bind(uploaded_by)
    .bind(filename)
    .bind(mime)
    .bind(size)
    .bind(sha256)
    .bind(storage_key)
    .bind(kind)
    .bind(created_at)
    .bind(retention_until)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Fields required to insert a capture row.
pub struct NewCaptureRow {
    /// Capture id.
    pub id: Uuid,
    /// Project id.
    pub project_id: Uuid,
    /// Task id.
    pub task_id: Option<Uuid>,
    /// Run id.
    pub run_id: Option<Uuid>,
    /// Round id (deferred FK resolved after round insert).
    pub round_id: Uuid,
    /// Kind.
    pub kind: CaptureKind,
    /// Source.
    pub source: CaptureSource,
    /// URL.
    pub url: Option<String>,
    /// Page title.
    pub page_title: Option<String>,
    /// Viewport.
    pub viewport: CaptureViewport,
    /// Media artifact id.
    pub media_artifact_id: Uuid,
    /// Media width.
    pub media_width: u32,
    /// Media height.
    pub media_height: u32,
    /// Duration.
    pub duration_ms: Option<u64>,
    /// FPS.
    pub fps: Option<f64>,
    /// Frame count.
    pub frame_count: Option<u64>,
    /// Trace artifact id.
    pub trace_artifact_id: Option<Uuid>,
    /// Summary.
    pub summary: Option<String>,
    /// Source client label.
    pub source_client: Option<String>,
    /// Creating actor kind.
    pub created_by_kind: String,
    /// Creating actor id.
    pub created_by_id: String,
    /// Creating account id.
    pub created_by_account_id: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

/// Inserts a submitted capture row (immutable afterwards).
///
/// # Errors
///
/// Returns database errors (including project/task/run/artifact consistency trigger failures).
pub async fn insert_capture_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    row: &NewCaptureRow,
) -> ApiResult<()> {
    let kind = capture_kind_str(row.kind);
    let source = capture_source_str(row.source);
    let vw = i32::try_from(row.viewport.width).map_err(|_| ApiError::internal_error())?;
    let vh = i32::try_from(row.viewport.height).map_err(|_| ApiError::internal_error())?;
    let mw = i32::try_from(row.media_width).map_err(|_| ApiError::internal_error())?;
    let mh = i32::try_from(row.media_height).map_err(|_| ApiError::internal_error())?;
    let duration = row
        .duration_ms
        .map(|value| i64::try_from(value).map_err(|_| ApiError::internal_error()))
        .transpose()?;
    let frame_count = row
        .frame_count
        .map(|value| i64::try_from(value).map_err(|_| ApiError::internal_error()))
        .transpose()?;
    sqlx::query(
        "INSERT INTO visual_captures (id, project_id, task_id, run_id, round_id, kind, source, \
         url, page_title, viewport_width, viewport_height, device_scale_factor, scroll_x, \
         scroll_y, media_artifact_id, media_width, media_height, duration_ms, fps, \
         frame_count, trace_artifact_id, summary, source_client, status, created_by_kind, \
         created_by_id, created_by_account_id, created_at, submitted_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, \
         $18, $19, $20, $21, $22, $23, 'submitted', $24, $25, $26, $27, $27)",
    )
    .bind(row.id)
    .bind(row.project_id)
    .bind(row.task_id)
    .bind(row.run_id)
    .bind(row.round_id)
    .bind(kind)
    .bind(source)
    .bind(row.url.as_deref())
    .bind(row.page_title.as_deref())
    .bind(vw)
    .bind(vh)
    .bind(row.viewport.device_scale_factor)
    .bind(row.viewport.scroll_x)
    .bind(row.viewport.scroll_y)
    .bind(row.media_artifact_id)
    .bind(mw)
    .bind(mh)
    .bind(duration)
    .bind(row.fps)
    .bind(frame_count)
    .bind(row.trace_artifact_id)
    .bind(row.summary.as_deref())
    .bind(row.source_client.as_deref())
    .bind(&row.created_by_kind)
    .bind(&row.created_by_id)
    .bind(row.created_by_account_id)
    .bind(row.created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Fields required to insert a submitted round row.
pub struct NewRoundRow {
    /// Round id.
    pub id: Uuid,
    /// Project id.
    pub project_id: Uuid,
    /// Task id.
    pub task_id: Option<Uuid>,
    /// Run id.
    pub run_id: Option<Uuid>,
    /// Capture id.
    pub capture_id: Uuid,
    /// Kind.
    pub kind: RoundKind,
    /// Monotonic per-task number.
    pub round_number: u32,
    /// Previous round id.
    pub previous_round_id: Option<Uuid>,
    /// Summary.
    pub summary: Option<String>,
    /// Source client label.
    pub source_client: Option<String>,
    /// Creating actor kind.
    pub created_by_kind: String,
    /// Creating actor id.
    pub created_by_id: String,
    /// Creating account id.
    pub created_by_account_id: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

/// Inserts a submitted round row (immutable afterwards).
///
/// # Errors
///
/// Returns database errors (including chain/project/task consistency trigger failures).
pub async fn insert_round_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    row: &NewRoundRow,
) -> ApiResult<()> {
    let kind = match row.kind {
        RoundKind::Intake => "intake",
        RoundKind::Proof => "proof",
        RoundKind::Revision => "revision",
    };
    let number = i32::try_from(row.round_number).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO visual_rounds (id, project_id, task_id, run_id, capture_id, kind, \
         round_number, previous_round_id, summary, status, source_client, created_by_kind, \
         created_by_id, created_by_account_id, created_at, submitted_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'submitted', $10, $11, $12, $13, $14, $14)",
    )
    .bind(row.id)
    .bind(row.project_id)
    .bind(row.task_id)
    .bind(row.run_id)
    .bind(row.capture_id)
    .bind(kind)
    .bind(number)
    .bind(row.previous_round_id)
    .bind(row.summary.as_deref())
    .bind(row.source_client.as_deref())
    .bind(&row.created_by_kind)
    .bind(&row.created_by_id)
    .bind(row.created_by_account_id)
    .bind(row.created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Fields required to insert an annotation row.
pub struct NewAnnotationRow {
    /// Annotation id.
    pub id: Uuid,
    /// Capture id.
    pub capture_id: Uuid,
    /// Round id.
    pub round_id: Uuid,
    /// Creation order ordinal.
    pub ordinal: i32,
    /// Shape type string.
    pub shape_type: String,
    /// Geometry JSON (flattened shape with `type`).
    pub geometry: Value,
    /// Style JSON.
    pub style: Value,
    /// Timecode `at_ms`.
    pub time_at_ms: Option<i64>,
    /// Timecode range start.
    pub time_start_ms: Option<i64>,
    /// Timecode range end.
    pub time_end_ms: Option<i64>,
    /// Plain-text note (already redacted/bounded).
    pub note: Option<String>,
    /// Author actor kind.
    pub author_kind: String,
    /// Author actor id.
    pub author_id: String,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

/// Inserts one annotation row.
///
/// # Errors
///
/// Returns database errors (including geometry/time bounds trigger failures).
pub async fn insert_annotation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    row: &NewAnnotationRow,
) -> ApiResult<()> {
    let ordinal = row.ordinal;
    sqlx::query(
        "INSERT INTO visual_annotations (id, capture_id, round_id, ordinal, shape_type, \
         geometry, style, time_at_ms, time_start_ms, time_end_ms, note, author_kind, author_id, \
         created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(row.id)
    .bind(row.capture_id)
    .bind(row.round_id)
    .bind(ordinal)
    .bind(&row.shape_type)
    .bind(Json(row.geometry.clone()))
    .bind(Json(row.style.clone()))
    .bind(row.time_at_ms)
    .bind(row.time_start_ms)
    .bind(row.time_end_ms)
    .bind(row.note.as_deref())
    .bind(&row.author_kind)
    .bind(&row.author_id)
    .bind(row.created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Inserts a round artifact link row.
///
/// # Errors
///
/// Returns database errors (including project consistency trigger failures).
pub async fn insert_round_artifact_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    round_id: Uuid,
    ordinal: i32,
    kind: RoundArtifactKind,
    artifact_id: Uuid,
    created_at: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO visual_round_artifacts (round_id, ordinal, kind, artifact_id, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(round_id)
    .bind(ordinal)
    .bind(round_artifact_kind_str(kind))
    .bind(artifact_id)
    .bind(created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Inserts bounded redacted trace metadata.
///
/// # Errors
///
/// Returns database errors.
#[allow(clippy::too_many_arguments)]
pub async fn insert_trace_metadata_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    capture_id: Uuid,
    trace_artifact_id: Uuid,
    console_count: usize,
    network_count: usize,
    action_count: usize,
    byte_size: usize,
    metadata: &Value,
    created_at: OffsetDateTime,
) -> ApiResult<()> {
    let c = i32::try_from(console_count).map_err(|_| ApiError::internal_error())?;
    let n = i32::try_from(network_count).map_err(|_| ApiError::internal_error())?;
    let a = i32::try_from(action_count).map_err(|_| ApiError::internal_error())?;
    let bytes = i64::try_from(byte_size).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO visual_trace_metadata (capture_id, trace_artifact_id, version, \
         console_count, network_count, action_count, byte_size, redacted, metadata, created_at) \
         VALUES ($1, $2, 1, $3, $4, $5, $6, true, $7, $8)",
    )
    .bind(capture_id)
    .bind(trace_artifact_id)
    .bind(c)
    .bind(n)
    .bind(a)
    .bind(bytes)
    .bind(Json(metadata.clone()))
    .bind(created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Inserts a task/capture/round link row.
///
/// # Errors
///
/// Returns database errors (including consistency trigger failures).
#[allow(clippy::too_many_arguments)]
pub async fn insert_task_link_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    project_id: Uuid,
    task_id: Uuid,
    capture_id: Uuid,
    round_id: Uuid,
    source_round_id: Uuid,
    kind: IntakeLinkKind,
    created_by_account_id: Option<Uuid>,
    created_at: OffsetDateTime,
) -> ApiResult<()> {
    let kind_str = match kind {
        IntakeLinkKind::CreatedTask => "created_task",
        IntakeLinkKind::Attached => "attached",
    };
    sqlx::query(
        "INSERT INTO visual_task_links (id, project_id, task_id, capture_id, round_id, kind, \
         created_by_account_id, created_at, source_round_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(project_id)
    .bind(task_id)
    .bind(capture_id)
    .bind(round_id)
    .bind(kind_str)
    .bind(created_by_account_id)
    .bind(created_at)
    .bind(source_round_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// A capture can have several tasks. Use the unique task/round pair, even on
/// replay of an old response whose link was selected by request timestamp.
pub(super) async fn load_task_link(
    connection: &mut PgConnection,
    capture_id: Uuid,
    account_id: Uuid,
    task_id: Uuid,
    round_id: Uuid,
    source_round_id: Uuid,
    kind: IntakeLinkKind,
) -> ApiResult<Option<IntakeTaskLinkView>> {
    let row: Option<(Uuid, OffsetDateTime)> = sqlx::query_as(
        "SELECT l.project_id, l.created_at FROM visual_task_links l
         JOIN tasks t ON t.id=l.task_id AND t.project_id=l.project_id AND t.deleted_at IS NULL
         WHERE l.capture_id=$1 AND l.created_by_account_id=$2 AND l.task_id=$3
           AND l.round_id=$4 AND l.kind=$5
           AND (l.source_round_id=$6 OR (l.source_round_id IS NULL AND EXISTS(
               SELECT FROM visual_captures c WHERE c.id=l.capture_id AND c.project_id=l.project_id
                 AND c.round_id=$6))) FOR SHARE OF t,l",
    )
    .bind(capture_id)
    .bind(account_id)
    .bind(task_id)
    .bind(round_id)
    .bind(match kind {
        IntakeLinkKind::CreatedTask => "created_task",
        IntakeLinkKind::Attached => "attached",
    })
    .bind(source_round_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some((project_id, created_at)) = row else {
        return Ok(None);
    };
    Ok(Some(IntakeTaskLinkView {
        project_id: ProjectId::from_uuid(project_id),
        task_id: TaskId::from_uuid(task_id),
        capture_id: CaptureId::from_uuid(capture_id),
        round_id: RoundId::from_uuid(round_id),
        kind,
        created_at: timestamp_from_datetime(created_at)?,
    }))
}

/// `CaptureRow.task_id` also includes the first link by any author. Only the
/// original upload's `task_id` consumes the extension action for all authors.
pub(super) async fn has_extension_intake(
    connection: &mut PgConnection,
    capture_id: Uuid,
    account_id: Uuid,
) -> ApiResult<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM visual_captures WHERE id=$1 AND task_id IS NOT NULL)
             OR EXISTS(SELECT FROM visual_task_links
                       WHERE capture_id=$1 AND created_by_account_id=$2
                         AND kind IN ('created_task','attached'))",
    )
    .bind(capture_id)
    .bind(account_id)
    .fetch_one(connection)
    .await
    .map_err(|error| database_error(&error))
}

/// A soft-deleted task still counts as a previous intake. Attachments and
/// other authors' links do not consume this account's one-step action.
pub(super) async fn has_created_task(
    connection: &mut PgConnection,
    capture_id: Uuid,
    account_id: Uuid,
) -> ApiResult<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM visual_task_links
         WHERE capture_id=$1 AND created_by_account_id=$2 AND kind='created_task')",
    )
    .bind(capture_id)
    .bind(account_id)
    .fetch_one(connection)
    .await
    .map_err(|error| database_error(&error))
}

/// Idempotency start outcome.
pub enum IdempotencyBegin {
    /// Key is new; request should proceed and complete the record.
    New,
    /// Same key and request hash with a cached response.
    Replay {
        /// Cached response status.
        status: i32,
        /// Cached JSON body.
        body: Value,
        /// Original claim time. Verification of files can cross the replay deadline.
        created_at: OffsetDateTime,
    },
    /// Key was reused with a different request hash.
    Conflict,
}

pub(crate) const IDEMPOTENCY_TTL: time::Duration = time::Duration::hours(24);

/// Starts an idempotency record inside the mutation transaction.
///
/// # Errors
///
/// Returns database errors.
pub async fn begin_idempotency_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor_key: &str,
    route: &str,
    idempotency_key: &str,
    request_hash: &str,
    now: OffsetDateTime,
) -> ApiResult<IdempotencyBegin> {
    sqlx::query(
        "DELETE FROM visual_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 AND created_at <= $4",
    )
    .bind(actor_key)
    .bind(route)
    .bind(idempotency_key)
    .bind(now - IDEMPOTENCY_TTL)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let inserted: Option<String> = sqlx::query_scalar(
        "INSERT INTO visual_idempotency_keys (actor_key, route, idempotency_key, request_hash, \
         created_at) VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (actor_key, route, idempotency_key) DO NOTHING \
         RETURNING idempotency_key",
    )
    .bind(actor_key)
    .bind(route)
    .bind(idempotency_key)
    .bind(request_hash)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if inserted.is_some() {
        return Ok(IdempotencyBegin::New);
    }
    lookup_idempotency_in_tx(tx, actor_key, route, idempotency_key, request_hash, now)
        .await?
        .ok_or_else(ApiError::internal_error)
}

/// Read a live receipt without reserving the key, even temporarily. Callers
/// that only want to check a submission must never enter the creation path.
pub(crate) async fn lookup_idempotency_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor_key: &str,
    route: &str,
    idempotency_key: &str,
    request_hash: &str,
    now: OffsetDateTime,
) -> ApiResult<Option<IdempotencyBegin>> {
    let row = sqlx::query(
        "SELECT request_hash, response_status, response_body, created_at FROM visual_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 AND created_at > $4 FOR UPDATE",
    )
    .bind(actor_key)
    .bind(route)
    .bind(idempotency_key)
    .bind(now - IDEMPOTENCY_TTL)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let stored_hash: String = row
        .try_get("request_hash")
        .map_err(|_| ApiError::internal_error())?;
    if stored_hash != request_hash {
        return Ok(Some(IdempotencyBegin::Conflict));
    }
    let status: Option<i32> = row
        .try_get("response_status")
        .map_err(|_| ApiError::internal_error())?;
    let body: Option<Value> = row
        .try_get("response_body")
        .map_err(|_| ApiError::internal_error())?;
    match (status, body) {
        (Some(status), Some(body)) => Ok(Some(IdempotencyBegin::Replay {
            status,
            body,
            created_at: row
                .try_get("created_at")
                .map_err(|_| ApiError::internal_error())?,
        })),
        _ => Err(ApiError::new(
            crate::error::ErrorCode::Conflict,
            "A request with this idempotency key is already in progress.",
        )),
    }
}

/// Completes a cached idempotency record inside the mutation transaction.
///
/// # Errors
///
/// Returns database errors or internal errors when the response exceeds the cache bound.
pub async fn complete_idempotency_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor_key: &str,
    route: &str,
    idempotency_key: &str,
    status: i32,
    body: &Value,
) -> ApiResult<()> {
    let encoded = serde_json::to_vec(body).map_err(|_| ApiError::internal_error())?;
    if encoded.len() > 900_000 {
        return Err(ApiError::internal_error());
    }
    let updated = sqlx::query(
        "UPDATE visual_idempotency_keys SET response_status = $1, response_body = $2 \
         WHERE actor_key = $3 AND route = $4 AND idempotency_key = $5 AND response_status IS NULL",
    )
    .bind(status)
    .bind(Json(body))
    .bind(actor_key)
    .bind(route)
    .bind(idempotency_key)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if updated.rows_affected() != 1 {
        return Err(ApiError::internal_error());
    }
    Ok(())
}

/// Inserts a visual confirmation row and returns its view.
///
/// # Errors
///
/// Returns database errors (including proof-round/task consistency trigger failures).
#[allow(clippy::too_many_arguments)]
pub async fn insert_confirmation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    project_id: Uuid,
    task_id: Uuid,
    round_id: Uuid,
    actor_account_id: Uuid,
    note: Option<&str>,
    created_at: OffsetDateTime,
) -> ApiResult<VisualConfirmationView> {
    sqlx::query(
        "INSERT INTO visual_confirmations (id, project_id, task_id, round_id, actor_account_id, \
         note, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (round_id, actor_account_id) DO NOTHING",
    )
    .bind(id)
    .bind(project_id)
    .bind(task_id)
    .bind(round_id)
    .bind(actor_account_id)
    .bind(note)
    .bind(created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let row = sqlx::query(
        "SELECT project_id, task_id, round_id, actor_account_id, note, created_at \
         FROM visual_confirmations WHERE round_id = $1 AND actor_account_id = $2",
    )
    .bind(round_id)
    .bind(actor_account_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(VisualConfirmationView {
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
    })
}

/// Loads all confirmations for a round oldest-first.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_confirmations_for_round(
    connection: &mut PgConnection,
    round_id: Uuid,
) -> ApiResult<Vec<VisualConfirmationView>> {
    let rows = sqlx::query(
        "SELECT project_id, task_id, round_id, actor_account_id, note, created_at \
         FROM visual_confirmations WHERE round_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(round_id)
    .fetch_all(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let mut confirmations = Vec::with_capacity(rows.len());
    for row in &rows {
        confirmations.push(VisualConfirmationView {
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
        });
    }
    Ok(confirmations)
}

/// Comment row loaded for authz/mutation.
#[derive(Debug, Clone)]
pub struct CommentRow {
    /// Comment id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Target kind.
    pub target_kind: CommentTargetKind,
    /// Target id.
    pub target_id: Uuid,
    /// Parent id.
    pub parent_id: Option<Uuid>,
    /// Author account id.
    pub author_account_id: Option<Uuid>,
    /// Soft-deleted flag.
    pub deleted: bool,
    /// Revision.
    pub revision: u64,
}

fn parse_comment_target_kind(raw: &str) -> ApiResult<CommentTargetKind> {
    CommentTargetKind::parse(raw).ok_or_else(ApiError::internal_error)
}

fn map_comment_row(row: &PgRow) -> ApiResult<CommentRow> {
    let kind_raw: String = row
        .try_get("target_kind")
        .map_err(|_| ApiError::internal_error())?;
    let revision_raw: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(CommentRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        target_kind: parse_comment_target_kind(&kind_raw)?,
        target_id: row
            .try_get("target_id")
            .map_err(|_| ApiError::internal_error())?,
        parent_id: row
            .try_get("parent_id")
            .map_err(|_| ApiError::internal_error())?,
        author_account_id: row
            .try_get("author_account_id")
            .map_err(|_| ApiError::internal_error())?,
        deleted: row
            .try_get("deleted")
            .map_err(|_| ApiError::internal_error())?,
        revision: u64_from_i64(revision_raw, "comment revision")?,
    })
}

/// Loads a comment row.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_comment_row(
    connection: &mut PgConnection,
    comment_id: Uuid,
) -> ApiResult<Option<CommentRow>> {
    let row = sqlx::query(
        "SELECT id, project_id, target_kind, target_id, parent_id, author_account_id, deleted, \
         revision FROM visual_comments WHERE id = $1",
    )
    .bind(comment_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_comment_row).transpose()
}

pub(super) async fn lock_comment(
    connection: &mut PgConnection,
    project_id: Uuid,
    comment_id: Uuid,
) -> ApiResult<CommentRow> {
    let row = sqlx::query(
        "SELECT id, project_id, target_kind, target_id, parent_id, author_account_id, deleted,
                revision FROM visual_comments WHERE id=$1 AND project_id=$2 FOR NO KEY UPDATE",
    )
    .bind(comment_id)
    .bind(project_id)
    .fetch_optional(connection)
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    map_comment_row(&row)
}

fn map_comment_view(row: &PgRow) -> ApiResult<CommentView> {
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    let kind_raw: String = row
        .try_get("target_kind")
        .map_err(|_| ApiError::internal_error())?;
    let target_id: Uuid = row
        .try_get("target_id")
        .map_err(|_| ApiError::internal_error())?;
    let parent_id: Option<Uuid> = row
        .try_get("parent_id")
        .map_err(|_| ApiError::internal_error())?;
    let author_account_id: Option<Uuid> = row
        .try_get("author_account_id")
        .map_err(|_| ApiError::internal_error())?;
    let display_name: Option<String> = row
        .try_get("author_display_name")
        .map_err(|_| ApiError::internal_error())?;
    let body: String = row
        .try_get("body")
        .map_err(|_| ApiError::internal_error())?;
    let deleted: bool = row
        .try_get("deleted")
        .map_err(|_| ApiError::internal_error())?;
    let edited_at: Option<OffsetDateTime> = row
        .try_get("edited_at")
        .map_err(|_| ApiError::internal_error())?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|_| ApiError::internal_error())?;
    let updated_at: OffsetDateTime = row
        .try_get("updated_at")
        .map_err(|_| ApiError::internal_error())?;
    let revision_raw: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(CommentView {
        id: CommentId::from_uuid(id),
        project_id: ProjectId::from_uuid(project_id),
        target_kind: parse_comment_target_kind(&kind_raw)?,
        target_id: target_id.to_string(),
        parent_id: parent_id.map(CommentId::from_uuid),
        author_account_id: author_account_id.map(AccountId::from_uuid),
        author_display_name: display_name.unwrap_or_else(|| "Deleted account".to_owned()),
        body: (!deleted).then_some(body),
        deleted,
        edited_at: edited_at.map(timestamp_from_datetime).transpose()?,
        created_at: timestamp_from_datetime(created_at)?,
        updated_at: timestamp_from_datetime(updated_at)?,
        revision: u64_from_i64(revision_raw, "comment revision")?,
    })
}

const COMMENT_SELECT: &str = concat!(
    "SELECT c.id, c.project_id, c.target_kind, c.target_id, c.parent_id, ",
    "c.author_account_id, a.display_name AS author_display_name, c.body, c.deleted, ",
    "c.edited_at, c.created_at, c.updated_at, c.revision ",
    "FROM visual_comments c LEFT JOIN accounts a ON a.id = c.author_account_id"
);

/// Loads a comment view.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_comment_view(
    connection: &mut PgConnection,
    comment_id: Uuid,
) -> ApiResult<Option<CommentView>> {
    let sql = format!("{COMMENT_SELECT} WHERE c.id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(comment_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_comment_view).transpose()
}

/// Lists comments for one target newest-first with keyset cursor.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn list_comments(
    connection: &mut PgConnection,
    project_id: Uuid,
    target_kind: CommentTargetKind,
    target_id: Uuid,
    before: Option<(OffsetDateTime, Uuid)>,
    limit: u32,
) -> ApiResult<(Vec<CommentView>, Option<CursorPosition>)> {
    let mut builder = QueryBuilder::<Postgres>::new(COMMENT_SELECT);
    builder
        .push(" WHERE c.project_id = ")
        .push_bind(project_id)
        .push(" AND c.target_kind = ")
        .push_bind(target_kind.as_str())
        .push(" AND c.target_id = ")
        .push_bind(target_id);
    if let Some((created_at, id)) = before {
        builder.push(" AND (c.created_at, c.id) < (");
        builder.push_bind(created_at);
        builder.push(", ");
        builder.push_bind(id);
        builder.push(")");
    }
    builder
        .push(" ORDER BY c.created_at DESC, c.id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let page_len = usize::try_from(limit).unwrap_or(usize::MAX);
    let next = next_position(&rows, page_len)?;
    let mut items = Vec::with_capacity(rows.len().min(page_len));
    for row in rows.iter().take(page_len) {
        items.push(map_comment_view(row)?);
    }
    Ok((items, next))
}

/// Inserts a comment row inside a transaction.
///
/// # Errors
///
/// Returns database errors (including target/parent consistency trigger failures).
#[allow(clippy::too_many_arguments)]
pub async fn insert_comment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    project_id: Uuid,
    target_kind: CommentTargetKind,
    target_id: Uuid,
    parent_id: Option<Uuid>,
    author_account_id: Uuid,
    body: &str,
    created_at: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO visual_comments (id, project_id, target_kind, target_id, parent_id, \
         author_account_id, body, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)",
    )
    .bind(id)
    .bind(project_id)
    .bind(target_kind.as_str())
    .bind(target_id)
    .bind(parent_id)
    .bind(author_account_id)
    .bind(body)
    .bind(created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Marks a comment deleted (soft delete clears body and stores tombstone metadata).
///
/// # Errors
///
/// Returns database errors.
pub async fn soft_delete_comment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    comment_id: Uuid,
    deleted_by: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE visual_comments SET deleted = true, deleted_at = $1, deleted_by = $2, \
         body = '', updated_at = $1, revision = revision + 1 \
         WHERE id = $3 AND deleted = false",
    )
    .bind(now)
    .bind(deleted_by)
    .bind(comment_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Updates a comment body and marks it edited.
///
/// # Errors
///
/// Returns database errors.
pub async fn edit_comment_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    comment_id: Uuid,
    body: &str,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE visual_comments SET body = $1, edited_at = $2, updated_at = $2, \
         revision = revision + 1 WHERE id = $3 AND deleted = false",
    )
    .bind(body)
    .bind(now)
    .bind(comment_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Inserts a notification idempotently (dedupe per account) and returns its view when new.
///
/// # Errors
///
/// Returns database/internal errors.
#[allow(clippy::too_many_arguments)]
pub async fn insert_notification_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    account_id: Uuid,
    project_id: Option<Uuid>,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    round_id: Option<Uuid>,
    capture_id: Option<Uuid>,
    kind: NotificationKind,
    title: &str,
    summary: &str,
    payload: &Value,
    dedupe_key: Option<&str>,
    created_at: OffsetDateTime,
) -> Result<Option<NotificationView>, QueueError> {
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO notifications (id, account_id, project_id, task_id, run_id, round_id, \
         capture_id, kind, title, summary, payload, dedupe_key, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) \
         ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(id)
    .bind(account_id)
    .bind(project_id)
    .bind(task_id)
    .bind(run_id)
    .bind(round_id)
    .bind(capture_id)
    .bind(kind.as_str())
    .bind(title)
    .bind(summary)
    .bind(Json(payload.clone()))
    .bind(dedupe_key)
    .bind(created_at)
    .fetch_optional(tx.as_mut())
    .await?;
    if inserted.is_none() {
        return Ok(None);
    }
    Ok(Some(NotificationView {
        id: NotificationId::from_uuid(id),
        account_id: AccountId::from_uuid(account_id),
        project_id: project_id.map(ProjectId::from_uuid),
        task_id: task_id.map(TaskId::from_uuid),
        run_id: run_id.map(RunId::from_uuid),
        round_id: round_id.map(RoundId::from_uuid),
        capture_id: capture_id.map(CaptureId::from_uuid),
        kind,
        title: title.to_owned(),
        summary: summary.to_owned(),
        read_at: None,
        created_at: timestamp_from_datetime(created_at)
            .map_err(|_| QueueError::Internal("notification timestamp"))?,
    }))
}

const NOTIFICATION_COLUMNS: &str = concat!(
    "id, account_id, project_id, task_id, run_id, round_id, capture_id, kind, title, summary, ",
    "read_at, created_at"
);

fn map_notification_row(row: &PgRow) -> ApiResult<NotificationView> {
    let kind_raw: String = row
        .try_get("kind")
        .map_err(|_| ApiError::internal_error())?;
    Ok(NotificationView {
        id: NotificationId::from_uuid(row.try_get("id").map_err(|_| ApiError::internal_error())?),
        account_id: AccountId::from_uuid(
            row.try_get("account_id")
                .map_err(|_| ApiError::internal_error())?,
        ),
        project_id: row
            .try_get::<Option<Uuid>, _>("project_id")
            .map_err(|_| ApiError::internal_error())?
            .map(ProjectId::from_uuid),
        task_id: row
            .try_get::<Option<Uuid>, _>("task_id")
            .map_err(|_| ApiError::internal_error())?
            .map(TaskId::from_uuid),
        run_id: row
            .try_get::<Option<Uuid>, _>("run_id")
            .map_err(|_| ApiError::internal_error())?
            .map(RunId::from_uuid),
        round_id: row
            .try_get::<Option<Uuid>, _>("round_id")
            .map_err(|_| ApiError::internal_error())?
            .map(RoundId::from_uuid),
        capture_id: row
            .try_get::<Option<Uuid>, _>("capture_id")
            .map_err(|_| ApiError::internal_error())?
            .map(CaptureId::from_uuid),
        kind: NotificationKind::parse(&kind_raw).ok_or_else(ApiError::internal_error)?,
        title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        summary: row
            .try_get("summary")
            .map_err(|_| ApiError::internal_error())?,
        read_at: row
            .try_get::<Option<OffsetDateTime>, _>("read_at")
            .map_err(|_| ApiError::internal_error())?
            .map(timestamp_from_datetime)
            .transpose()?,
        created_at: timestamp_from_datetime(
            row.try_get("created_at")
                .map_err(|_| ApiError::internal_error())?,
        )?,
    })
}

// Apply visibility before counting, paging or marking any row. For writes
// protect the project and membership until the credential check and commit.
// A detached project notification must not become an account-wide message.
fn notification_scope(sql: &mut QueryBuilder<Postgres>, actor: &Actor<'_>, writing: bool) {
    sql.push(" WHERE n.account_id=").push_bind(actor.account_id)
        .push(" AND ((n.project_id IS NULL AND n.payload->>'project_id' IS NULL
                 AND n.task_id IS NULL AND n.run_id IS NULL AND n.capture_id IS NULL AND n.round_id IS NULL)
              OR EXISTS(SELECT FROM projects p WHERE p.id=n.project_id AND p.deleted_at IS NULL");
    if let Some(grants) = actor.principal.allowed_project_ids() {
        sql.push(" AND p.id=ANY(").push_bind(grants).push(")");
    }
    if !AccessPolicy::is_global_admin(actor.global_role) {
        sql.push(
            " AND EXISTS(SELECT FROM project_memberships m
                  WHERE m.project_id=p.id AND m.account_id=n.account_id",
        );
        if writing {
            sql.push(" FOR SHARE NOWAIT");
        }
        sql.push(")");
    }
    if writing {
        sql.push(" FOR SHARE NOWAIT");
    }
    sql.push("))");
}

/// Lists notifications for one account newest-first.
///
/// # Errors
///
/// Returns database/internal errors.
pub(super) async fn list_notifications(
    connection: &mut PgConnection,
    actor: &Actor<'_>,
    unread_only: bool,
    before: Option<(OffsetDateTime, Uuid)>,
    limit: u32,
) -> ApiResult<(Vec<NotificationView>, Option<CursorPosition>)> {
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(NOTIFICATION_COLUMNS);
    builder.push(" FROM notifications n");
    notification_scope(&mut builder, actor, false);
    if unread_only {
        builder.push(" AND read_at IS NULL");
    }
    if let Some((created_at, id)) = before {
        builder.push(" AND (created_at, id) < (");
        builder.push_bind(created_at);
        builder.push(", ");
        builder.push_bind(id);
        builder.push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let page_len = usize::try_from(limit).unwrap_or(usize::MAX);
    let next = next_position(&rows, page_len)?;
    let mut items = Vec::with_capacity(rows.len().min(page_len));
    for row in rows.iter().take(page_len) {
        items.push(map_notification_row(row)?);
    }
    Ok((items, next))
}

/// Unread count for one account.
///
/// # Errors
///
/// Returns database/internal errors.
pub(super) async fn unread_notification_count(
    connection: &mut PgConnection,
    actor: &Actor<'_>,
) -> ApiResult<u64> {
    let mut sql = QueryBuilder::<Postgres>::new("SELECT count(*) FROM notifications n");
    notification_scope(&mut sql, actor, false);
    let count: i64 = sql
        .push(" AND read_at IS NULL")
        .build_query_scalar()
        .fetch_one(connection)
        .await
        .map_err(|error| database_error(&error))?;
    u64_from_i64(count, "notification count")
}

/// Marks one notification read for its owning account.
///
/// # Errors
///
/// Returns database/internal errors.
pub(super) async fn mark_notification_read(
    connection: &mut PgConnection,
    notification_id: Uuid,
    actor: &Actor<'_>,
    now: OffsetDateTime,
) -> ApiResult<Option<NotificationView>> {
    let mut sql =
        QueryBuilder::<Postgres>::new("UPDATE notifications n SET read_at=COALESCE(read_at,");
    sql.push_bind(now).push(")");
    notification_scope(&mut sql, actor, true);
    let row = sql
        .push(" AND n.id=")
        .push_bind(notification_id)
        .push(" RETURNING ")
        .push(NOTIFICATION_COLUMNS)
        .build()
        .fetch_optional(connection)
        .await
        .map_err(|e| lock_error(&e))?;
    row.as_ref().map(map_notification_row).transpose()
}

/// Marks all unread notifications read for one account.
///
/// # Errors
///
/// Returns database/internal errors.
pub(super) async fn mark_all_notifications_read(
    connection: &mut PgConnection,
    actor: &Actor<'_>,
    up_to: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> ApiResult<u64> {
    let mut sql = QueryBuilder::<Postgres>::new("UPDATE notifications n SET read_at=");
    sql.push_bind(now);
    notification_scope(&mut sql, actor, true);
    sql.push(" AND read_at IS NULL");
    if let Some(up_to) = up_to {
        sql.push(" AND created_at<=").push_bind(up_to);
    }
    let result = sql
        .build()
        .execute(connection)
        .await
        .map_err(|e| lock_error(&e))?;
    Ok(result.rows_affected())
}

/// Lists all round rows for a task ordered `round_number` ascending.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_rounds_for_task(
    connection: &mut PgConnection,
    task_id: Uuid,
) -> Result<Vec<RoundRow>, QueueError> {
    let sql = format!(
        "SELECT {ROUND_COLUMNS} FROM visual_rounds WHERE task_id = $1 \
         ORDER BY round_number ASC, created_at ASC, id ASC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .fetch_all(&mut *connection)
        .await?;
    rows.iter()
        .map(|row| map_round_row(row).map_err(|_| QueueError::CorruptRow("visual round")))
        .collect()
}

/// Returns the latest round number and id for a task (if any), locking the task row first when
/// called in a transaction.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn latest_round_number_for_task(
    connection: &mut PgConnection,
    task_id: Uuid,
) -> ApiResult<Option<(u32, Uuid)>> {
    let row = sqlx::query(
        "SELECT round_number, id FROM visual_rounds WHERE task_id = $1 \
         ORDER BY round_number DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let number: i32 = row
        .try_get("round_number")
        .map_err(|_| ApiError::internal_error())?;
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    Ok(Some((u32_from_i32(number)?, id)))
}

/// Locks a task row for round-number allocation inside a transaction.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn lock_task_row(
    connection: &mut PgConnection,
    task_id: Uuid,
) -> ApiResult<Option<Uuid>> {
    let project_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(task_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(project_id)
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

/// Returns a `CursorPage` from items and next cursor.
#[must_use]
pub fn page<T>(items: Vec<T>, next_cursor: Option<String>) -> CursorPage<T> {
    CursorPage::new(items, next_cursor)
}
