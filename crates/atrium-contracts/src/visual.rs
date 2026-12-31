//! Additive wire contracts for visual captures, rounds, annotations, comments, notifications,
//! intake task links, confirm/STOP semantics and proof comparison (P5-02 / P5-07).
//!
//! Canonical capture/annotation/round shapes live in [`crate::capture`] and are reused here
//! rather than redefined. Request DTOs are strict (`deny_unknown_fields`) and validated through
//! [`Validate`]; response DTOs are additive views. Visual proof is evidence only: a confirmation
//! is a human visual acknowledgement and never a merge or review approval.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::capture::{
    Annotation, AnnotationShape, AnnotationTime, CAPTURE_SCHEMA_VERSION, CaptureKind,
    CaptureSource, CaptureViewport, MAX_CAPTURE_NOTE_CHARS, RoundKind, VisualCapture, VisualRound,
};
use crate::common::CursorPage;
use crate::domain::{TaskKind, TaskStatus};
use crate::ids::{
    AccountId, ArtifactId, CaptureId, ProjectId, RoundId, RunId, Sha256Hash, TaskId,
    is_canonical_uuid_v7,
};
use crate::tasks::{MAX_TASK_TEXT_CHARS, MAX_TASK_TITLE_CHARS, TaskView};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, push_bounds_i64, push_optional_text, push_required_text,
};
use atrium_core::visual as core_visual;

/// Maximum annotations accepted in one capture submission.
pub const MAX_CAPTURE_ANNOTATIONS: usize = 500;
/// Maximum plain-text comment length.
pub const MAX_COMMENT_CHARS: usize = 4000;
/// Maximum STOP reason length.
pub const MAX_STOP_REASON_CHARS: usize = 1000;
/// Maximum confirmation note length.
pub const MAX_CONFIRM_NOTE_CHARS: usize = 1000;
/// Maximum source client label length.
pub const MAX_SOURCE_CLIENT_CHARS: usize = 64;
/// Maximum notification title length.
pub const MAX_NOTIFICATION_TITLE_CHARS: usize = 200;
/// Maximum notification summary length.
pub const MAX_NOTIFICATION_SUMMARY_CHARS: usize = 2000;

macro_rules! visual_id {
    ($(#[$meta:meta])* $name:ident, $doc:literal) => {
        $(#[$meta])*
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(Uuid);

        impl $name {
            #[doc = concat!("Creates a ", $doc, " from a UUID value.")]
            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            /// Returns the underlying UUID.
            #[must_use]
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }

            /// Parses a canonical lowercase hyphenated `UUIDv7` string.
            ///
            /// # Errors
            ///
            /// Returns [`VisualIdError`] when the value is not canonical `UUIDv7` text.
            pub fn parse(value: &str) -> Result<Self, VisualIdError> {
                if !is_canonical_uuid_v7(value) {
                    return Err(VisualIdError);
                }
                Uuid::parse_str(value)
                    .map(Self)
                    .map_err(|_| VisualIdError)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}", self.0.hyphenated())
            }
        }

        impl FromStr for $name {
            type Err = VisualIdError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::parse(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = VisualIdError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.to_string()
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn schema_id() -> Cow<'static, str> {
                concat!(module_path!(), "::", stringify!($name)).into()
            }

            fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
                json_schema!({
                    "type": "string",
                    "format": "uuid",
                    "pattern": crate::ids::UUID_V7_PATTERN,
                    "description": format!("UUIDv7 string identifier ({})", $doc),
                })
            }
        }
    };
}

/// Error returned when parsing a visual wire identifier fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VisualIdError;

impl fmt::Display for VisualIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("identifier must be a canonical lowercase hyphenated UUIDv7")
    }
}

impl std::error::Error for VisualIdError {}

visual_id!(
    /// Comment identifier.
    CommentId,
    "comment id"
);
visual_id!(
    /// Account notification identifier.
    NotificationId,
    "notification id"
);

/// Media metadata supplied by the client at upload time (server fills artifact id/sha/mime/size).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureMediaInput {
    /// Natural media width in pixels after orientation/DPR handling.
    pub width: u32,
    /// Natural media height in pixels after orientation/DPR handling.
    pub height: u32,
    /// Video duration in milliseconds; required for video captures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Video frames per second when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    /// Video frame count when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_count: Option<u64>,
}

/// Strict metadata JSON part for capture/round upload (`schema_version: 1`).
///
/// Server-generated fields (capture/round ids, actor, timestamps, artifact ids, content hash,
/// size, sniffed MIME) are omitted from the request and filled by the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureUploadMetadata {
    /// Capture schema version (must be 1).
    pub schema_version: u32,
    /// Capture kind.
    pub kind: CaptureKind,
    /// Capture source surface.
    pub source: CaptureSource,
    /// Page URL when captured from a browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Page title when captured from a browser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_title: Option<String>,
    /// Viewport metadata.
    pub viewport: CaptureViewport,
    /// Natural media metadata input.
    pub media: CaptureMediaInput,
    /// Annotations in creation order.
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    /// Optional plain-text summary (max 4000 chars).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Optional task to link the capture round to (same project).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Optional run to link the capture round to (same task/project).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Round kind for the created round; defaults to `intake`. `proof` is worker-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_kind: Option<RoundKind>,
    /// Optional bounded client label (for example `extension` or `desktop`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_client: Option<String>,
}

impl Validate for CaptureUploadMetadata {
    #[allow(clippy::too_many_lines)]
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.schema_version != CAPTURE_SCHEMA_VERSION {
            issues.push(ValidationIssue::body(
                "/schema_version",
                "invalid_enum",
                "Unsupported capture schema version.",
            ));
        }
        if self.kind == CaptureKind::Trace {
            // Trace uploads carry the trace part separately; media metadata still uses width/height
            // and must not carry video timing fields.
        }
        if let Err(viewport_issues) = self.viewport.validate() {
            for mut issue in viewport_issues {
                issue.path = format!("/viewport{}", issue.path);
                issues.push(issue);
            }
        }
        let caps = core_visual::VisualCaps::default();
        for core_issue in core_visual::media_cap_issues(
            self.media.width,
            self.media.height,
            self.kind == CaptureKind::Video,
            self.media.duration_ms,
            self.media.fps,
            self.media.frame_count,
            &caps,
        ) {
            issues.push(ValidationIssue::body(
                core_issue.path,
                core_issue.code,
                core_issue.message,
            ));
        }
        if let Some(url) = self.url.as_deref()
            && (url.len() > 4096 || !(url.starts_with("http://") || url.starts_with("https://")))
        {
            issues.push(ValidationIssue::body(
                "/url",
                "invalid_format",
                "URL must be an http or https URL up to 4096 characters.",
            ));
        }
        if let Some(title) = self.page_title.as_deref()
            && title.chars().count() > 1000
        {
            issues.push(ValidationIssue::body(
                "/page_title",
                "too_long",
                "Page title must be at most 1000 characters.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/summary",
            self.summary.as_deref(),
            MAX_CAPTURE_NOTE_CHARS,
        );
        if let Some(source_client) = self.source_client.as_deref()
            && source_client.chars().count() > MAX_SOURCE_CLIENT_CHARS
        {
            issues.push(ValidationIssue::body(
                "/source_client",
                "too_long",
                format!("Must be at most {MAX_SOURCE_CLIENT_CHARS} characters."),
            ));
        }
        if self.round_kind == Some(RoundKind::Proof) {
            issues.push(ValidationIssue::body(
                "/round_kind",
                "invalid_value",
                "Proof rounds are submitted through the worker proof route.",
            ));
        }
        if self.annotations.len() > MAX_CAPTURE_ANNOTATIONS {
            issues.push(ValidationIssue::body(
                "/annotations",
                "too_long",
                format!("At most {MAX_CAPTURE_ANNOTATIONS} annotations are allowed."),
            ));
        }
        let video_duration = (self.kind == CaptureKind::Video)
            .then_some(self.media.duration_ms)
            .flatten();
        let mut seen_ids = std::collections::BTreeSet::new();
        let mut pin_numbers = Vec::new();
        let mut note_lengths = Vec::with_capacity(self.annotations.len());
        for (index, annotation) in self.annotations.iter().enumerate() {
            let prefix = format!("/annotations/{index}");
            if !seen_ids.insert(annotation.id) {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/id"),
                    "duplicate",
                    "Annotation ids must be unique.",
                ));
            }
            if let Err(annotation_issues) = annotation.validate() {
                for mut issue in annotation_issues {
                    issue.path = format!("{prefix}{}", issue.path);
                    issues.push(issue);
                }
            }
            note_lengths.push(
                annotation
                    .note
                    .as_deref()
                    .map_or(0, |note| note.chars().count()),
            );
            if self.kind == CaptureKind::Video {
                match &annotation.time {
                    None => issues.push(ValidationIssue::body(
                        format!("{prefix}/time"),
                        "required",
                        "Video annotations require a timecode.",
                    )),
                    Some(AnnotationTime::Point(point)) => {
                        for core_issue in core_visual::time_point_issues(
                            point.at_ms,
                            video_duration,
                            &format!("{prefix}/time"),
                        ) {
                            issues.push(ValidationIssue::body(
                                core_issue.path,
                                core_issue.code,
                                core_issue.message,
                            ));
                        }
                    }
                    Some(AnnotationTime::Range(range)) => {
                        for core_issue in core_visual::time_range_issues(
                            range.start_ms,
                            range.end_ms,
                            video_duration,
                            &format!("{prefix}/time"),
                        ) {
                            issues.push(ValidationIssue::body(
                                core_issue.path,
                                core_issue.code,
                                core_issue.message,
                            ));
                        }
                    }
                }
            } else if annotation.time.is_some() {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/time"),
                    "invalid_value",
                    "Timecodes are only valid for video captures.",
                ));
            }
            if let AnnotationShape::Pin { number, .. } = &annotation.shape {
                pin_numbers.push(*number);
            }
        }
        for core_issue in core_visual::pin_number_issues(&pin_numbers) {
            issues.push(ValidationIssue::body(
                core_issue.path,
                core_issue.code,
                core_issue.message,
            ));
        }
        for core_issue in core_visual::annotation_cap_issues(
            self.annotations.len(),
            &note_lengths,
            self.summary
                .as_deref()
                .map(|summary| summary.chars().count()),
            &caps,
        ) {
            issues.push(ValidationIssue::body(
                core_issue.path,
                core_issue.code,
                core_issue.message,
            ));
        }
        issues
    }
}

/// Metadata for uploading a capture round stream (init/limits response).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UploadInitRequest {
    /// Capture kind about to be uploaded.
    pub kind: CaptureKind,
    /// Capture source surface.
    pub source: CaptureSource,
    /// Optional declared total media byte size for early client-side feedback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_size_bytes: Option<u64>,
}

impl Validate for UploadInitRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.source == CaptureSource::AgentProof {
            issues.push(ValidationIssue::body(
                "/source",
                "invalid_value",
                "Agent proof captures use the worker proof route.",
            ));
        }
        if self.declared_size_bytes == Some(0) {
            issues.push(ValidationIssue::body(
                "/declared_size_bytes",
                "out_of_range",
                "Declared size must be greater than 0.",
            ));
        }
        issues
    }
}

/// Upload limits/part metadata returned before streaming multipart upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UploadInitResponse {
    /// Maximum metadata JSON part bytes.
    pub max_metadata_bytes: u64,
    /// Maximum image media bytes.
    pub max_image_bytes: u64,
    /// Maximum video media bytes.
    pub max_video_bytes: u64,
    /// Maximum trace JSON bytes.
    pub max_trace_bytes: u64,
    /// Maximum media bytes for the requested capture kind.
    pub max_media_bytes_for_kind: u64,
    /// Maximum image/video dimension in pixels.
    pub max_dimension: u32,
    /// Maximum decoded image pixel count.
    pub max_pixels: u64,
    /// Maximum video duration in milliseconds.
    pub max_duration_ms: u64,
    /// Maximum video frame rate.
    pub max_fps: f64,
    /// Maximum video frame count.
    pub max_frame_count: u64,
    /// Maximum annotations per capture.
    pub max_annotations: u32,
    /// Maximum note/summary/comment characters.
    pub max_text_chars: u32,
    /// Maximum trace entries per section.
    pub max_trace_entries: u32,
    /// Allowlisted media MIME types.
    pub allowed_media_mimes: Vec<String>,
    /// Allowlisted trace MIME types.
    pub allowed_trace_mimes: Vec<String>,
    /// Multipart metadata part name.
    pub metadata_part: String,
    /// Multipart media part name.
    pub media_part: String,
    /// Multipart trace part name.
    pub trace_part: String,
}

/// Metadata for one uploaded/stored media or trace part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UploadPartMetadata {
    /// Multipart part name (`media` or `trace`).
    pub part_name: String,
    /// Stored artifact metadata id.
    pub artifact_id: ArtifactId,
    /// Sniffed lowercase MIME type.
    pub mime: String,
    /// Stored byte size.
    pub size_bytes: u64,
    /// Content hash.
    pub sha256: Sha256Hash,
}

/// Derivation processing state for derived evidence (annotated image/thumbnail/contact sheet).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DerivationStatus {
    /// Derivation is queued/pending.
    Pending,
    /// Derivation artifact is available.
    Ready,
    /// Derivation is not configured/available on this server; never faked.
    Unavailable,
    /// Derivation failed without losing the capture.
    Failed,
}

/// Kind of derived visual evidence artifact.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DerivedArtifactKind {
    /// Image thumbnail.
    Thumbnail,
    /// Annotated image rendered from normalized annotations (derived evidence only).
    AnnotatedPng,
    /// Video contact sheet.
    ContactSheet,
    /// Single video frame capture.
    Frame,
    /// Derived manifest.
    Manifest,
}

/// Derived evidence artifact reference. Derived artifacts are evidence only and never replace
/// original capture media/annotations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DerivedArtifactView {
    /// Artifact metadata id of the derived artifact.
    pub artifact_id: ArtifactId,
    /// Derived artifact kind.
    pub kind: DerivedArtifactKind,
    /// Source artifact this artifact was derived from.
    pub source_artifact_id: ArtifactId,
    /// Content hash.
    pub sha256: Sha256Hash,
    /// MIME type.
    pub mime: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Derived width when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Derived height when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Actual frame times for a 2×2 video contact sheet, strictly increasing in row-major
    /// order, from zero through the capture's `duration_ms` inclusive (at most 10,000 ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamps_ms: Option<[u32; 4]>,
    /// Derivation status.
    pub status: DerivationStatus,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Derivation summary attached to capture/round views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DerivationSummaryView {
    /// Aggregate derivation status.
    pub status: DerivationStatus,
    /// Stable reason when unavailable/failed/pending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Derived artifacts, if any. Empty when derivation is unavailable; never faked.
    #[serde(default)]
    pub artifacts: Vec<DerivedArtifactView>,
}

impl Default for DerivationSummaryView {
    fn default() -> Self {
        Self::unavailable("derivation_not_configured")
    }
}

impl DerivationSummaryView {
    /// Returns the typed unavailable summary used when derivation is not configured.
    #[must_use]
    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            status: DerivationStatus::Unavailable,
            reason: Some(reason.into()),
            artifacts: Vec::new(),
        }
    }
}

/// Capture lifecycle status (submitted captures are immutable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptureStatus {
    /// Submitted and immutable.
    Submitted,
}

/// Capture read model: canonical capture document plus server metadata/derivation status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureView {
    /// Canonical capture document (id, kind, source, media, annotations, ...).
    #[serde(flatten)]
    pub capture: VisualCapture,
    /// Capture status.
    pub status: CaptureStatus,
    /// Original capture round kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_kind: Option<RoundKind>,
    /// Original capture round number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_number: Option<u32>,
    /// Optional client source label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_client: Option<String>,
    /// Derived evidence status/artifacts (never faked).
    pub derivation: DerivationSummaryView,
}

/// Cursor page of capture views.
pub type CapturePage = CursorPage<CaptureView>;

/// Capture list filter query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque keyset cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Filter by linked task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Filter by linked run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Filter by capture round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<RoundId>,
    /// Filter by capture kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<CaptureKind>,
    /// Filter by capture source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<CaptureSource>,
    /// Created at or after (`>=`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<Timestamp>,
    /// Created before (`<`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<Timestamp>,
}

impl Validate for CaptureListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit
            && !(1..=crate::common::MAX_PAGE_LIMIT).contains(&limit)
        {
            issues.push(ValidationIssue::query(
                "/limit",
                "out_of_range",
                format!("Must be between 1 and {}.", crate::common::MAX_PAGE_LIMIT),
            ));
        }
        if let (Some(after), Some(before)) = (self.created_after, self.created_before)
            && after.unix_millis() >= before.unix_millis()
        {
            issues.push(ValidationIssue::query(
                "/created_before",
                "out_of_range",
                "created_before must be after created_after.",
            ));
        }
        if let Some(cursor) = self.cursor.as_deref()
            && cursor.len() > 2048
        {
            issues.push(ValidationIssue::query(
                "/cursor",
                "too_long",
                "Cursor is too long.",
            ));
        }
        issues
    }
}

/// Round lifecycle status (submitted rounds are immutable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoundStatus {
    /// Submitted and immutable.
    Submitted,
}

/// Human visual confirmation/acknowledgement of a proof round.
///
/// This is an acknowledgement only; it never changes verify/review verdicts, never enqueues a
/// merge and never approves a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisualConfirmationView {
    /// Confirmed proof round.
    pub round_id: RoundId,
    /// Task owning the round.
    pub task_id: TaskId,
    /// Project owning the task.
    pub project_id: ProjectId,
    /// Human account that confirmed.
    pub actor_account_id: AccountId,
    /// Optional plain-text acknowledgement note (redacted, bounded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Always true: the acknowledgement is not a merge approval.
    pub acknowledgement_only: bool,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Visual round read model: canonical round document plus status/derivation/confirmation metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RoundView {
    /// Canonical round document.
    #[serde(flatten)]
    pub round: VisualRound,
    /// Round status.
    pub status: RoundStatus,
    /// Optional client source label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_client: Option<String>,
    /// Submission timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted_at: Option<Timestamp>,
    /// Derived evidence metadata for this round (never faked).
    #[serde(default)]
    pub derivation: DerivationSummaryView,
    /// Latest human acknowledgement for this round, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation: Option<VisualConfirmationView>,
}

/// Cursor page of round views.
pub type RoundPage = CursorPage<RoundView>;

/// Round list filter query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoundListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque keyset cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Filter by round kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<RoundKind>,
}

impl Validate for RoundListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit
            && !(1..=crate::common::MAX_PAGE_LIMIT).contains(&limit)
        {
            issues.push(ValidationIssue::query(
                "/limit",
                "out_of_range",
                format!("Must be between 1 and {}.", crate::common::MAX_PAGE_LIMIT),
            ));
        }
        issues
    }
}

/// Complete response for a streaming capture upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CaptureUploadResponse {
    /// Persisted capture view.
    pub capture: CaptureView,
    /// Created immutable round view.
    pub round: RoundView,
    /// Stored upload parts (media/trace artifact refs).
    #[serde(default)]
    pub uploaded_parts: Vec<UploadPartMetadata>,
}

/// Request to create a new round linked to an existing capture (`POST /tasks/{task_id}/rounds`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRoundRequest {
    /// Existing capture in the same project.
    pub capture_id: CaptureId,
    /// Round kind (`intake` or `revision`); defaults to `intake`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<RoundKind>,
    /// Optional plain-text summary (max 4000 chars).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl Validate for CreateRoundRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.kind == Some(RoundKind::Proof) {
            issues.push(ValidationIssue::body(
                "/kind",
                "invalid_value",
                "Proof rounds are submitted through the worker proof route.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/summary",
            self.summary.as_deref(),
            MAX_CAPTURE_NOTE_CHARS,
        );
        issues
    }
}

/// Request to attach an existing capture to a task (`POST /captures/{capture_id}/attach`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttachCaptureRequest {
    /// Existing task in the same project.
    pub task_id: TaskId,
    /// Round kind (`intake` or `revision`); defaults to `intake`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<RoundKind>,
    /// Optional plain-text summary (max 4000 chars).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl Validate for AttachCaptureRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.kind == Some(RoundKind::Proof) {
            issues.push(ValidationIssue::body(
                "/kind",
                "invalid_value",
                "Proof rounds are submitted through the worker proof route.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/summary",
            self.summary.as_deref(),
            MAX_CAPTURE_NOTE_CHARS,
        );
        issues
    }
}

/// Request to create a task from a capture (`POST /captures/{capture_id}/task`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTaskFromCaptureRequest {
    /// Explicitly approved documentation and its private source reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_draft: Option<crate::capture_chat::ApprovedDraft>,
    /// Task title.
    pub title: String,
    /// Optional task description; defaults may be derived from capture annotations when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Task kind; defaults to `visual_task` (never automerges).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TaskKind>,
    /// Priority; defaults to 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// Optional acceptance criteria text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Optional retry guidance text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_guidance: Option<String>,
    /// Optional role key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Optional round within the capture's project to reference explicitly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<RoundId>,
    /// When true, immediately move the created task to `Ready` and enqueue its `run_task`
    /// command atomically with task creation (requires `task:queue` for PATs).
    #[serde(default)]
    pub queue: bool,
}

impl Validate for CreateTaskFromCaptureRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.queue && self.kind == Some(TaskKind::DesignStudy) {
            issues.push(ValidationIssue::body(
                "/queue",
                "invalid_value",
                "A design study starts as a draft. Request generation in Design Studio.",
            ));
        }
        let title = self.title.trim();
        if title.is_empty() {
            issues.push(ValidationIssue::body(
                "/title",
                "required",
                "Must not be empty.",
            ));
        } else if title.chars().count() > MAX_TASK_TITLE_CHARS {
            issues.push(ValidationIssue::body(
                "/title",
                "too_long",
                format!("Must be at most {MAX_TASK_TITLE_CHARS} characters."),
            ));
        } else {
            push_required_text(&mut issues, "/title", title, MAX_TASK_TITLE_CHARS);
        }
        push_optional_text(
            &mut issues,
            "/description",
            self.description.as_deref(),
            MAX_TASK_TEXT_CHARS,
        );
        push_optional_text(
            &mut issues,
            "/acceptance_criteria",
            self.acceptance_criteria.as_deref(),
            MAX_TASK_TEXT_CHARS,
        );
        push_optional_text(
            &mut issues,
            "/retry_guidance",
            self.retry_guidance.as_deref(),
            MAX_TASK_TEXT_CHARS,
        );
        push_optional_text(&mut issues, "/role_key", self.role_key.as_deref(), 64);
        if let Some(priority) = self.priority {
            push_bounds_i64(
                &mut issues,
                "/priority",
                i64::from(priority),
                -1_000_000,
                1_000_000,
            );
        }
        issues
    }
}

/// Task-intake link kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IntakeLinkKind {
    /// Task was created from the capture.
    CreatedTask,
    /// Existing task was linked to the capture/round.
    Attached,
}

/// Persisted task/capture/round link metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IntakeTaskLinkView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Task linked to the capture.
    pub task_id: TaskId,
    /// Capture referenced by the link.
    pub capture_id: CaptureId,
    /// Round created/linked for the task.
    pub round_id: RoundId,
    /// Link kind.
    pub kind: IntakeLinkKind,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Response for creating a task from a capture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CreateTaskFromCaptureResponse {
    /// Newly created task (Backlog by default; default kind `visual_task`).
    pub task: TaskView,
    /// Intake round linked to the capture and task.
    pub round: RoundView,
    /// Persisted link metadata.
    pub link: IntakeTaskLinkView,
}

/// Request to attach or create a round for a task from multipart metadata (no capture id part).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskRoundUploadMetadata {
    /// Capture upload metadata; task is forced from the route.
    #[serde(flatten)]
    pub capture: CaptureUploadMetadata,
}

/// Request to acknowledge the latest proof round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmProofRequest {
    /// Latest proof round being acknowledged.
    pub round_id: RoundId,
    /// Optional plain-text acknowledgement note (max 1000 chars, redacted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Validate for ConfirmProofRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(
            &mut issues,
            "/note",
            self.note.as_deref(),
            MAX_CONFIRM_NOTE_CHARS,
        );
        issues
    }
}

/// Response for human visual confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfirmProofResponse {
    /// Persisted acknowledgement.
    pub confirmation: VisualConfirmationView,
    /// Always true: confirmation is an acknowledgement only and never a merge/review approval.
    pub acknowledgement_only: bool,
}

/// Request to stop a task's active run/queued handoff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StopTaskRequest {
    /// Required human reason (plain text, max 1000 chars, redacted before persistence).
    pub reason: String,
    /// Optional expected task revision guard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for StopTaskRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let trimmed = self.reason.trim();
        if trimmed.is_empty() {
            issues.push(ValidationIssue::body(
                "/reason",
                "required",
                "Must not be empty.",
            ));
        } else if trimmed.chars().count() > MAX_STOP_REASON_CHARS {
            issues.push(ValidationIssue::body(
                "/reason",
                "too_long",
                format!("Must be at most {MAX_STOP_REASON_CHARS} characters."),
            ));
        } else {
            push_required_text(&mut issues, "/reason", trimmed, MAX_STOP_REASON_CHARS);
        }
        issues
    }
}

/// Response for STOP; task state comes from existing core/queue cancel transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopTaskResponse {
    /// Task after the STOP request.
    pub task: TaskView,
    /// Number of active/queued commands cancelled by this STOP.
    pub cancelled_command_count: u32,
    /// Number of active runs cancelled by this STOP.
    pub cancelled_run_count: u32,
    /// True when the task was already cancelled (idempotent replay).
    pub replayed: bool,
}

/// Comment target kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommentTargetKind {
    /// Task target.
    Task,
    /// Run target.
    Run,
    /// Capture target.
    Capture,
    /// Round target.
    Round,
}

impl CommentTargetKind {
    /// Returns the stable wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Run => "run",
            Self::Capture => "capture",
            Self::Round => "round",
        }
    }

    /// Parses a wire/database name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "task" => Some(Self::Task),
            "run" => Some(Self::Run),
            "capture" => Some(Self::Capture),
            "round" => Some(Self::Round),
            _ => None,
        }
    }
}

/// Create-comment request body (plain text, rendered as text, never HTML).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCommentRequest {
    /// Plain-text comment body (max 4000 chars).
    pub body: String,
    /// Optional parent comment in the same target thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<CommentId>,
}

impl Validate for CreateCommentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let trimmed = self.body.trim();
        if trimmed.is_empty() {
            issues.push(ValidationIssue::body(
                "/body",
                "required",
                "Comment body must not be empty.",
            ));
        } else if trimmed.chars().count() > MAX_COMMENT_CHARS {
            issues.push(ValidationIssue::body(
                "/body",
                "too_long",
                format!("Must be at most {MAX_COMMENT_CHARS} characters."),
            ));
        }
        issues
    }
}

/// Edit-comment request body (authors only; plain text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCommentRequest {
    /// Plain-text replacement body (max 4000 chars).
    pub body: String,
}

impl Validate for UpdateCommentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let trimmed = self.body.trim();
        if trimmed.is_empty() {
            issues.push(ValidationIssue::body(
                "/body",
                "required",
                "Comment body must not be empty.",
            ));
        } else if trimmed.chars().count() > MAX_COMMENT_CHARS {
            issues.push(ValidationIssue::body(
                "/body",
                "too_long",
                format!("Must be at most {MAX_COMMENT_CHARS} characters."),
            ));
        }
        issues
    }
}

/// Comment read model; deleted comments are tombstones with `body` omitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentView {
    /// Comment id.
    pub id: CommentId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Target kind.
    pub target_kind: CommentTargetKind,
    /// Target id (canonical UUID string).
    pub target_id: String,
    /// Parent comment for a thread reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<CommentId>,
    /// Author account id (null if account was deleted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_account_id: Option<AccountId>,
    /// Author display name at read time.
    pub author_display_name: String,
    /// Plain-text body; omitted for soft-deleted tombstones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// True when the comment was soft-deleted.
    pub deleted: bool,
    /// Last edit timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Optimistic concurrency revision.
    pub revision: u64,
}

/// Cursor page of comments.
pub type CommentPage = CursorPage<CommentView>;

/// Comment list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommentListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque keyset cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Validate for CommentListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit
            && !(1..=crate::common::MAX_PAGE_LIMIT).contains(&limit)
        {
            issues.push(ValidationIssue::query(
                "/limit",
                "out_of_range",
                format!("Must be between 1 and {}.", crate::common::MAX_PAGE_LIMIT),
            ));
        }
        issues
    }
}

/// Notification kind generated from bounded/redacted domain events.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    /// Awaiting human review.
    ReviewReady,
    /// Task/run needs human attention.
    NeedsAttention,
    /// Agent run finished.
    AgentFinished,
    /// Visual proof round is ready.
    ProofReady,
    /// Reply to a comment thread.
    CommentReply,
    /// Design decision pending (human-only).
    DesignDecisionPending,
    /// Capture/visual handoff ready.
    CaptureCreated,
    /// Generic system notification.
    System,
}

impl NotificationKind {
    /// Returns the stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReviewReady => "review_ready",
            Self::NeedsAttention => "needs_attention",
            Self::AgentFinished => "agent_finished",
            Self::ProofReady => "proof_ready",
            Self::CommentReply => "comment_reply",
            Self::DesignDecisionPending => "design_decision_pending",
            Self::CaptureCreated => "capture_created",
            Self::System => "system",
        }
    }

    /// Parses a persisted kind.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "review_ready" => Some(Self::ReviewReady),
            "needs_attention" => Some(Self::NeedsAttention),
            "agent_finished" => Some(Self::AgentFinished),
            "proof_ready" => Some(Self::ProofReady),
            "comment_reply" => Some(Self::CommentReply),
            "design_decision_pending" => Some(Self::DesignDecisionPending),
            "capture_created" => Some(Self::CaptureCreated),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// Account notification read model (own account only; admins cannot read others).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotificationView {
    /// Notification id.
    pub id: NotificationId,
    /// Owning account.
    pub account_id: AccountId,
    /// Project reference when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Task reference when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Run reference when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Round reference when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<RoundId>,
    /// Capture reference when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_id: Option<CaptureId>,
    /// Notification kind.
    pub kind: NotificationKind,
    /// Bounded, redacted plain-text title.
    pub title: String,
    /// Bounded, redacted plain-text summary.
    pub summary: String,
    /// Read timestamp when read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Cursor page of notifications.
pub type NotificationPage = CursorPage<NotificationView>;

/// Notification list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NotificationListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque keyset cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Return only unread notifications.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_only: Option<bool>,
}

impl Validate for NotificationListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit
            && !(1..=crate::common::MAX_PAGE_LIMIT).contains(&limit)
        {
            issues.push(ValidationIssue::query(
                "/limit",
                "out_of_range",
                format!("Must be between 1 and {}.", crate::common::MAX_PAGE_LIMIT),
            ));
        }
        issues
    }
}

/// Unread notification count for the authenticated account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotificationUnreadCountView {
    /// Unread notification count.
    pub unread_count: u64,
}

/// Mark-all-read request body (`POST /me/notifications/read-all`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NotificationMarkAllReadRequest {
    /// Optional timestamp boundary; only notifications created at or before it are marked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<Timestamp>,
}

/// Mark-all-read response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotificationMarkAllReadResponse {
    /// Number of notifications newly marked read.
    pub marked_count: u64,
}

/// Single mark-read response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotificationReadResponse {
    /// Updated notification.
    pub notification: NotificationView,
}

/// Proof comparison read model summary.
///
/// Carries original intake round/capture and latest proof round side-by-side with the round chain
/// history; artifact IDs only (download via access-checked artifact endpoints, no capability
/// URLs). Proof is evidence only and never a merge approval.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProofCompareSummaryView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Owning task.
    pub task_id: TaskId,
    /// Original intake round when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_round: Option<RoundView>,
    /// Latest proof round when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_proof_round: Option<RoundView>,
    /// Rounds in the task chain ordered oldest-first (bounded).
    #[serde(default)]
    pub rounds: Vec<RoundView>,
    /// Capture referenced by the original intake round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_capture: Option<CaptureView>,
    /// Confirmations recorded for the latest proof round.
    #[serde(default)]
    pub confirmations: Vec<VisualConfirmationView>,
    /// Latest confirmation of the latest proof round when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_confirmation: Option<VisualConfirmationView>,
    /// Whether the persisted round chain is structurally valid.
    pub chain_valid: bool,
    /// Always true: proof rounds are evidence only.
    pub proof_is_evidence_only: bool,
    /// Always true: an explicit review decision remains required.
    pub requires_explicit_review_decision: bool,
    /// False for `VisualTask`: proof never permits automatic merge.
    pub automerge_permitted: bool,
}

/// Reason a task appears in the needs-attention projection.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum NeedsAttentionReason {
    /// Task is blocked and needs a human decision.
    Blocked,
    /// Repeated review failure signature with no progress.
    RepeatedFailureSignature,
    /// Agent or infrastructure attempt budget exhausted.
    AttemptsExhausted,
    /// Configuration/reviewer configuration failure.
    ConfigurationFailure,
    /// Run awaits explicit human review.
    AwaitingHumanReview,
    /// Visual proof round is ready for human comparison.
    ProofReady,
    /// Design study awaits a human-only decision.
    DesignDecisionPending,
    /// Merge conflict needs human follow-up.
    MergeConflict,
    /// Integration/render/sandbox environment needs attention.
    IntegrationRenderAttention,
}

/// Count of tasks with one needs-attention reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NeedsAttentionCountView {
    /// Reason.
    pub reason: NeedsAttentionReason,
    /// Number of tasks with this reason (same snapshot as items).
    pub count: u32,
}

/// One task needing attention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NeedsAttentionItemView {
    /// Task id.
    pub task_id: TaskId,
    /// Task title.
    pub title: String,
    /// Task kind.
    pub kind: TaskKind,
    /// Task status.
    pub status: TaskStatus,
    /// Task priority.
    pub priority: i32,
    /// Distinct reasons this task needs attention.
    pub reasons: Vec<NeedsAttentionReason>,
    /// Bounded redacted detail/reason when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Needs-attention projection derived from the same task/run/round snapshot as the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NeedsAttentionView {
    /// Project id.
    pub project_id: ProjectId,
    /// Snapshot generation timestamp.
    pub generated_at: Timestamp,
    /// Total tasks needing attention.
    pub total: u32,
    /// Counts per reason across the snapshot.
    #[serde(default)]
    pub counts: Vec<NeedsAttentionCountView>,
    /// Attention items ordered by priority desc, `created_at` asc, id asc (bounded).
    #[serde(default)]
    pub items: Vec<NeedsAttentionItemView>,
    /// True when the item list was bounded and omitted additional tasks.
    pub truncated: bool,
}

/// Comment mutation event payload (ids only, no body text/secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentEventPayload {
    /// Comment id.
    pub comment_id: CommentId,
    /// Target kind.
    pub target_kind: CommentTargetKind,
    /// Target id string.
    pub target_id: String,
    /// Parent comment when a reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<CommentId>,
}

/// Account `notification.created` event payload (ids/kind only; no titles/summaries/secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotificationCreatedPayload {
    /// Notification id.
    pub notification_id: NotificationId,
    /// Owning account.
    pub account_id: AccountId,
    /// Notification kind.
    pub kind: NotificationKind,
    /// Project reference when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
}

/// Proof-confirmed event payload (acknowledgement only; never a merge approval).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProofConfirmedPayload {
    /// Task id.
    pub task_id: TaskId,
    /// Confirmed proof round id.
    pub round_id: RoundId,
    /// Human account that confirmed.
    pub actor_account_id: AccountId,
    /// Always true.
    pub acknowledgement_only: bool,
}

/// STOP-requested event payload (redacted reason, bounded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskStopRequestedPayload {
    /// Task id.
    pub task_id: TaskId,
    /// Redacted bounded reason.
    pub reason: String,
    /// Commands cancelled by the STOP.
    pub cancelled_command_count: u32,
}

/// Visual task-link event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisualTaskLinkedPayload {
    /// Task id.
    pub task_id: TaskId,
    /// Capture id.
    pub capture_id: CaptureId,
    /// Round id.
    pub round_id: RoundId,
    /// Link kind.
    pub kind: IntakeLinkKind,
}

/// Convenience conversion from a capture view to the canonical capture document.
impl From<CaptureView> for VisualCapture {
    fn from(view: CaptureView) -> Self {
        view.capture
    }
}

/// Returns the canonical wire kind values allowed for human-submitted capture metadata.
///
/// # Errors
///
/// Returns a validation issue when `kind` requests a worker-only proof round.
pub fn human_submit_round_kind(kind: Option<RoundKind>) -> Result<RoundKind, ValidationIssue> {
    match kind.unwrap_or(RoundKind::Intake) {
        RoundKind::Intake => Ok(RoundKind::Intake),
        RoundKind::Revision => Ok(RoundKind::Revision),
        RoundKind::Proof => Err(ValidationIssue::body(
            "/round_kind",
            "invalid_value",
            "Proof rounds are submitted through the worker proof route.",
        )),
    }
}

/// Re-exported helper for tests/fixtures: captures are always server-created with this status.
impl CaptureStatus {
    /// Returns all known capture statuses.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::Submitted]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additive_visual_dtos_generate_json_schema() {
        let metadata = serde_json::to_string(&schemars::schema_for!(CaptureUploadMetadata))
            .expect("metadata schema");
        assert!(metadata.contains("schema_version"));
        assert!(metadata.contains("annotations"));
        let compare = serde_json::to_string(&schemars::schema_for!(ProofCompareSummaryView))
            .expect("compare schema");
        assert!(compare.contains("proof_is_evidence_only"));
        assert!(compare.contains("latest_proof_round"));
        let comment =
            serde_json::to_string(&schemars::schema_for!(CommentView)).expect("comment schema");
        assert!(comment.contains("author_display_name"));
        let notification = serde_json::to_string(&schemars::schema_for!(NotificationView))
            .expect("notification schema");
        assert!(notification.contains("read_at"));
        let init = serde_json::to_string(&schemars::schema_for!(UploadInitResponse))
            .expect("upload init schema");
        assert!(init.contains("max_image_bytes"));
        assert!(init.contains("allowed_media_mimes"));
    }
}
