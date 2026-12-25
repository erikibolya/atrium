//! Capture / annotation schema v1 (visual captures, shapes, timecodes, rounds and trace stub).
//!
//! All annotation coordinates are normalized finite floats in `[0, 1]` relative to the natural
//! media pixel dimensions, origin top-left, `x` right, `y` down. Out-of-range or non-finite values
//! fail validation with `invalid_coordinate`. Video annotations require `time`:
//! `{"at_ms": n}` or `{"start_ms": a, "end_ms": b}` with `0 <= a < b <= duration_ms` where
//! timecodes are integer milliseconds from media start. Notes are bounded plain text (max 4000
//! characters), never rendered as HTML. Submitted rounds are immutable; visual proof never
//! bypasses verify/review and Design Studio never automerges.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::ActorRef;
use crate::ids::{
    AnnotationId, ArtifactId, CaptureId, ProjectId, RoundId, RunId, Sha256Hash, TaskId,
};
use crate::renderer::LogLevel;
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, is_normalized_coordinate, is_valid_hex_color, push_optional_text,
    sort_issues,
};

/// Capture/annotation schema version.
pub const CAPTURE_SCHEMA_VERSION: u32 = 1;
/// Maximum freehand point count accepted in v1.
pub const MAX_FREEHAND_POINTS: usize = 4096;
/// Maximum note/summary length (characters).
pub const MAX_CAPTURE_NOTE_CHARS: usize = 4000;
/// Maximum trace console/network/action entry counts (bounds JSON artifact size).
pub const MAX_TRACE_ENTRIES: usize = 10_000;

/// Capture media kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CaptureKind {
    /// Still screenshot image.
    Screenshot,
    /// Video recording.
    Video,
    /// Trace JSON artifact (with optional screenshot/video media).
    Trace,
}

/// Capture source surface.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CaptureSource {
    /// Browser extension.
    Extension,
    /// Atrium Desktop capture window.
    Desktop,
    /// Agent/worker proof capture.
    AgentProof,
}

/// Visual round kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RoundKind {
    /// Original human visual intake.
    Intake,
    /// Agent/worker proof evidence attached to a run.
    Proof,
    /// Follow-up human revision input.
    Revision,
}

/// Visual round artifact kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RoundArtifactKind {
    /// Rendered annotated image (derived evidence).
    AnnotatedPng,
    /// Screenshot artifact.
    Screenshot,
    /// Video artifact.
    Video,
    /// Derived contact sheet.
    ContactSheet,
    /// Trace JSON artifact.
    Trace,
    /// Render/bundle manifest.
    Manifest,
}

/// Normalized 2D point with coordinates in `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Point {
    /// Horizontal position normalized to natural media width.
    pub x: f64,
    /// Vertical position normalized to natural media height.
    pub y: f64,
}

impl Validate for Point {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_normalized_coordinate(self.x) {
            issues.push(ValidationIssue::body(
                "/x",
                "invalid_coordinate",
                "Coordinate must be finite and between 0 and 1.",
            ));
        }
        if !is_normalized_coordinate(self.y) {
            issues.push(ValidationIssue::body(
                "/y",
                "invalid_coordinate",
                "Coordinate must be finite and between 0 and 1.",
            ));
        }
        issues
    }
}

/// Annotation style; `stroke_width` is a fraction of `min(media.width, media.height)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnnotationStyle {
    /// `#RRGGBB` hex color.
    pub color: String,
    /// Normalized stroke width fraction.
    pub stroke_width: f64,
    /// Opacity in `[0, 1]`.
    pub opacity: f64,
}

impl Validate for AnnotationStyle {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !is_valid_hex_color(&self.color) {
            issues.push(ValidationIssue::body(
                "/color",
                "invalid_format",
                "Color must be a #RRGGBB hex string.",
            ));
        }
        if !self.stroke_width.is_finite() || self.stroke_width <= 0.0 || self.stroke_width > 1.0 {
            issues.push(ValidationIssue::body(
                "/stroke_width",
                "out_of_range",
                "Stroke width must be finite and in (0, 1].",
            ));
        }
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            issues.push(ValidationIssue::body(
                "/opacity",
                "out_of_range",
                "Opacity must be finite and between 0 and 1.",
            ));
        }
        issues
    }
}

/// Marker timecode for a video annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnnotationTimePoint {
    /// Milliseconds from media start.
    pub at_ms: u64,
}

/// Range timecode for a video annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnnotationTimeRange {
    /// Range start in milliseconds from media start.
    pub start_ms: u64,
    /// Range end in milliseconds from media start (exclusive bound; `start_ms < end_ms`).
    pub end_ms: u64,
}

/// Optional annotation timecode (`at_ms` marker or `start_ms`/`end_ms` range).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum AnnotationTime {
    /// Single marker timecode.
    Point(AnnotationTimePoint),
    /// Time range.
    Range(AnnotationTimeRange),
}

impl AnnotationTime {
    /// Validates the timecode shape and internal ordering.
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Self::Range(range) = self
            && range.start_ms >= range.end_ms
        {
            issues.push(ValidationIssue::body(
                "/end_ms",
                "out_of_range",
                "Range end_ms must be greater than start_ms.",
            ));
        }
        issues
    }

    /// Returns the maximum timecode referenced, if any.
    fn max_ms(&self) -> u64 {
        match self {
            Self::Point(point) => point.at_ms,
            Self::Range(range) => range.end_ms,
        }
    }
}

/// Annotation shape tagged by `type` with normalized `[0, 1]` geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AnnotationShape {
    /// Axis-aligned rectangle.
    Rectangle {
        /// Left coordinate.
        x: f64,
        /// Top coordinate.
        y: f64,
        /// Width (> 0).
        width: f64,
        /// Height (> 0).
        height: f64,
    },
    /// Ellipse bounding box.
    Ellipse {
        /// Left coordinate.
        x: f64,
        /// Top coordinate.
        y: f64,
        /// Bounding-box width (> 0).
        width: f64,
        /// Bounding-box height (> 0).
        height: f64,
    },
    /// Arrow between two normalized points.
    Arrow {
        /// Start point.
        from: Point,
        /// End point.
        to: Point,
    },
    /// Freehand polyline.
    Freehand {
        /// At least two normalized points.
        points: Vec<Point>,
        /// Whether the polyline closes back to the first point.
        #[serde(default)]
        closed: bool,
    },
    /// Numbered pin.
    Pin {
        /// Normalized x coordinate.
        x: f64,
        /// Normalized y coordinate.
        y: f64,
        /// Stable 1-based pin number.
        number: u32,
    },
}

/// One annotation on a visual capture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Annotation {
    /// Annotation `UUIDv7`.
    pub id: AnnotationId,
    /// Shape geometry (flattened with `type`).
    #[serde(flatten)]
    pub shape: AnnotationShape,
    /// Visual style.
    pub style: AnnotationStyle,
    /// Optional video timecode; required for video captures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<AnnotationTime>,
    /// Optional plain-text panel note (max 4000 chars, never rendered as HTML).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Server-persisted author descriptor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<ActorRef>,
    /// Server-persisted creation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<Timestamp>,
}

impl Validate for Annotation {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        validate_annotation_at(self, "", &mut issues);
        issues
    }
}

fn validate_annotation_at(
    annotation: &Annotation,
    prefix: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    for mut issue in annotation.style.validation_issues() {
        issue.path = format!("{prefix}/style{}", issue.path);
        issues.push(issue);
    }
    if let Some(note) = annotation.note.as_deref()
        && note.chars().count() > MAX_CAPTURE_NOTE_CHARS
    {
        issues.push(ValidationIssue::body(
            format!("{prefix}/note"),
            "too_long",
            format!("Must be at most {MAX_CAPTURE_NOTE_CHARS} characters."),
        ));
    }
    if let Some(time) = &annotation.time {
        for mut issue in time.validation_issues() {
            issue.path = format!("{prefix}/time{}", issue.path);
            issues.push(issue);
        }
    }
    validate_shape_at(&annotation.shape, prefix, issues);
}

fn validate_shape_at(shape: &AnnotationShape, prefix: &str, issues: &mut Vec<ValidationIssue>) {
    match shape {
        AnnotationShape::Rectangle {
            x,
            y,
            width,
            height,
        }
        | AnnotationShape::Ellipse {
            x,
            y,
            width,
            height,
        } => {
            validate_rect_at(*x, *y, *width, *height, prefix, issues);
        }
        AnnotationShape::Arrow { from, to } => {
            validate_point_at(*from, &format!("{prefix}/from"), issues);
            validate_point_at(*to, &format!("{prefix}/to"), issues);
        }
        AnnotationShape::Freehand { points, .. } => {
            if points.len() < 2 {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/points"),
                    "too_short",
                    "Freehand shape requires at least 2 points.",
                ));
            }
            if points.len() > MAX_FREEHAND_POINTS {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/points"),
                    "too_long",
                    format!("Freehand shape accepts at most {MAX_FREEHAND_POINTS} points."),
                ));
            }
            for (index, point) in points.iter().enumerate() {
                validate_point_at(*point, &format!("{prefix}/points/{index}"), issues);
            }
        }
        AnnotationShape::Pin { x, y, number } => {
            if !is_normalized_coordinate(*x) {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/x"),
                    "invalid_coordinate",
                    "Coordinate must be finite and between 0 and 1.",
                ));
            }
            if !is_normalized_coordinate(*y) {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/y"),
                    "invalid_coordinate",
                    "Coordinate must be finite and between 0 and 1.",
                ));
            }
            if *number == 0 {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/number"),
                    "out_of_range",
                    "Pin number must be at least 1.",
                ));
            }
        }
    }
}

fn validate_rect_at(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    prefix: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if !is_normalized_coordinate(x) {
        issues.push(ValidationIssue::body(
            format!("{prefix}/x"),
            "invalid_coordinate",
            "Coordinate must be finite and between 0 and 1.",
        ));
    }
    if !is_normalized_coordinate(y) {
        issues.push(ValidationIssue::body(
            format!("{prefix}/y"),
            "invalid_coordinate",
            "Coordinate must be finite and between 0 and 1.",
        ));
    }
    if !width.is_finite() || width <= 0.0 || width > 1.0 {
        issues.push(ValidationIssue::body(
            format!("{prefix}/width"),
            "invalid_coordinate",
            "Width must be finite, greater than 0 and at most 1.",
        ));
    }
    if !height.is_finite() || height <= 0.0 || height > 1.0 {
        issues.push(ValidationIssue::body(
            format!("{prefix}/height"),
            "invalid_coordinate",
            "Height must be finite, greater than 0 and at most 1.",
        ));
    }
    if x.is_finite()
        && y.is_finite()
        && width.is_finite()
        && height.is_finite()
        && (x + width > 1.0 + 1e-9 || y + height > 1.0 + 1e-9)
    {
        issues.push(ValidationIssue::body(
            format!("{prefix}/width"),
            "invalid_coordinate",
            "Shape must stay within normalized bounds [0, 1].",
        ));
    }
}

fn validate_point_at(point: Point, prefix: &str, issues: &mut Vec<ValidationIssue>) {
    if !is_normalized_coordinate(point.x) {
        issues.push(ValidationIssue::body(
            format!("{prefix}/x"),
            "invalid_coordinate",
            "Coordinate must be finite and between 0 and 1.",
        ));
    }
    if !is_normalized_coordinate(point.y) {
        issues.push(ValidationIssue::body(
            format!("{prefix}/y"),
            "invalid_coordinate",
            "Coordinate must be finite and between 0 and 1.",
        ));
    }
}

/// Viewport and scroll position of a capture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureViewport {
    /// Viewport width in CSS pixels.
    pub width: u32,
    /// Viewport height in CSS pixels.
    pub height: u32,
    /// Device pixel ratio.
    pub device_scale_factor: f64,
    /// Horizontal scroll offset.
    pub scroll_x: f64,
    /// Vertical scroll offset.
    pub scroll_y: f64,
}

impl Validate for CaptureViewport {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.width == 0 {
            issues.push(ValidationIssue::body(
                "/width",
                "out_of_range",
                "Viewport width must be greater than 0.",
            ));
        }
        if self.height == 0 {
            issues.push(ValidationIssue::body(
                "/height",
                "out_of_range",
                "Viewport height must be greater than 0.",
            ));
        }
        if !self.device_scale_factor.is_finite()
            || self.device_scale_factor <= 0.0
            || self.device_scale_factor > 8.0
        {
            issues.push(ValidationIssue::body(
                "/device_scale_factor",
                "out_of_range",
                "Device scale factor must be finite and in (0, 8].",
            ));
        }
        if !self.scroll_x.is_finite() || self.scroll_x < 0.0 {
            issues.push(ValidationIssue::body(
                "/scroll_x",
                "out_of_range",
                "Scroll offset must be finite and non-negative.",
            ));
        }
        if !self.scroll_y.is_finite() || self.scroll_y < 0.0 {
            issues.push(ValidationIssue::body(
                "/scroll_y",
                "out_of_range",
                "Scroll offset must be finite and non-negative.",
            ));
        }
        issues
    }
}

/// Media metadata attached to a capture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureMedia {
    /// Artifact metadata id.
    pub artifact_id: ArtifactId,
    /// Content hash.
    pub sha256: Sha256Hash,
    /// Lowercase IANA MIME type.
    pub mime: String,
    /// Artifact byte size.
    pub size_bytes: u64,
    /// Natural media width in pixels after orientation/DPR handling.
    pub width: u32,
    /// Natural media height in pixels after orientation/DPR handling.
    pub height: u32,
    /// Video duration in milliseconds; required for video captures.
    pub duration_ms: Option<u64>,
    /// Video frames per second when known.
    pub fps: Option<f64>,
    /// Video frame count when known.
    pub frame_count: Option<u64>,
}

/// Visual capture schema v1 document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VisualCapture {
    /// Schema version (must be 1).
    pub schema_version: u32,
    /// Capture id.
    pub id: CaptureId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Linked task or null.
    #[serde(default)]
    pub task_id: Option<TaskId>,
    /// Linked run or null.
    #[serde(default)]
    pub run_id: Option<RunId>,
    /// Current round id or null.
    #[serde(default)]
    pub round_id: Option<RoundId>,
    /// Capture kind.
    pub kind: CaptureKind,
    /// Capture source.
    pub source: CaptureSource,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Creating actor.
    pub created_by: ActorRef,
    /// Page URL when captured from a browser.
    #[serde(default)]
    pub url: Option<String>,
    /// Page title when captured from a browser.
    #[serde(default)]
    pub page_title: Option<String>,
    /// Viewport metadata.
    pub viewport: CaptureViewport,
    /// Media metadata using natural pixel dimensions.
    pub media: CaptureMedia,
    /// Annotations in creation order.
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    /// Optional trace artifact reference.
    #[serde(default)]
    pub trace_artifact_id: Option<ArtifactId>,
    /// Optional plain-text summary (max 4000 chars).
    #[serde(default)]
    pub summary: Option<String>,
}

impl Validate for VisualCapture {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.schema_version != CAPTURE_SCHEMA_VERSION {
            issues.push(ValidationIssue::body(
                "/schema_version",
                "invalid_enum",
                "Unsupported capture schema version.",
            ));
        }
        for mut issue in self.viewport.validation_issues() {
            issue.path = format!("/viewport{}", issue.path);
            issues.push(issue);
        }
        validate_capture_media(self, &mut issues);
        validate_capture_urls(self, &mut issues);
        push_optional_text(
            &mut issues,
            "/summary",
            self.summary.as_deref(),
            MAX_CAPTURE_NOTE_CHARS,
        );
        let video_duration = if self.kind == CaptureKind::Video {
            self.media.duration_ms
        } else {
            None
        };
        if self.kind == CaptureKind::Video && self.media.duration_ms.is_none() {
            issues.push(ValidationIssue::body(
                "/media/duration_ms",
                "required",
                "Video captures require duration_ms.",
            ));
        }
        let mut seen_ids = std::collections::BTreeSet::new();
        let mut pin_numbers = Vec::new();
        for (index, annotation) in self.annotations.iter().enumerate() {
            let prefix = format!("/annotations/{index}");
            if !seen_ids.insert(annotation.id) {
                issues.push(ValidationIssue::body(
                    format!("{prefix}/id"),
                    "duplicate",
                    "Annotation ids must be unique.",
                ));
            }
            validate_annotation_at(annotation, &prefix, &mut issues);
            validate_annotation_time(
                annotation,
                &prefix,
                self.kind == CaptureKind::Video,
                video_duration,
                &mut issues,
            );
            if let AnnotationShape::Pin { number, .. } = &annotation.shape {
                pin_numbers.push(*number);
            }
        }
        validate_pin_numbers(&pin_numbers, &mut issues);
        issues
    }
}

fn validate_capture_media(capture: &VisualCapture, issues: &mut Vec<ValidationIssue>) {
    let media = &capture.media;
    if media.width == 0 {
        issues.push(ValidationIssue::body(
            "/media/width",
            "out_of_range",
            "Media width must be greater than 0.",
        ));
    }
    if media.height == 0 {
        issues.push(ValidationIssue::body(
            "/media/height",
            "out_of_range",
            "Media height must be greater than 0.",
        ));
    }
    if media.size_bytes == 0 {
        issues.push(ValidationIssue::body(
            "/media/size_bytes",
            "out_of_range",
            "Media size must be greater than 0.",
        ));
    }
    if !valid_mime(&media.mime) {
        issues.push(ValidationIssue::body(
            "/media/mime",
            "invalid_format",
            "MIME type must be lowercase IANA type/subtype.",
        ));
    }
    match capture.kind {
        CaptureKind::Screenshot => {
            if !media.mime.starts_with("image/") {
                issues.push(ValidationIssue::body(
                    "/media/mime",
                    "invalid_value",
                    "Screenshot captures require an image/* MIME type.",
                ));
            }
            reject_video_fields(media, issues);
        }
        CaptureKind::Video => {
            if !media.mime.starts_with("video/") {
                issues.push(ValidationIssue::body(
                    "/media/mime",
                    "invalid_value",
                    "Video captures require a video/* MIME type.",
                ));
            }
            if media.duration_ms == Some(0) {
                issues.push(ValidationIssue::body(
                    "/media/duration_ms",
                    "out_of_range",
                    "Video duration_ms must be greater than 0.",
                ));
            }
            if let Some(fps) = media.fps
                && (!fps.is_finite() || fps <= 0.0 || fps > 240.0)
            {
                issues.push(ValidationIssue::body(
                    "/media/fps",
                    "out_of_range",
                    "fps must be finite and in (0, 240].",
                ));
            }
            if media.frame_count == Some(0) {
                issues.push(ValidationIssue::body(
                    "/media/frame_count",
                    "out_of_range",
                    "frame_count must be greater than 0.",
                ));
            }
        }
        CaptureKind::Trace => {
            if media.duration_ms.is_some() || media.fps.is_some() || media.frame_count.is_some() {
                issues.push(ValidationIssue::body(
                    "/media/duration_ms",
                    "invalid_value",
                    "Trace captures do not carry video timing fields.",
                ));
            }
            if capture.trace_artifact_id.is_none() && media.mime != "application/json" {
                issues.push(ValidationIssue::body(
                    "/trace_artifact_id",
                    "required",
                    "Trace captures require trace_artifact_id or a JSON media artifact.",
                ));
            }
        }
    }
}

fn reject_video_fields(media: &CaptureMedia, issues: &mut Vec<ValidationIssue>) {
    if media.duration_ms.is_some() || media.fps.is_some() || media.frame_count.is_some() {
        issues.push(ValidationIssue::body(
            "/media/duration_ms",
            "invalid_value",
            "Non-video captures do not carry duration/fps/frame_count.",
        ));
    }
}

fn validate_capture_urls(capture: &VisualCapture, issues: &mut Vec<ValidationIssue>) {
    if let Some(url) = capture.url.as_deref()
        && (url.len() > 4096 || !(url.starts_with("http://") || url.starts_with("https://")))
    {
        issues.push(ValidationIssue::body(
            "/url",
            "invalid_format",
            "URL must be an http or https URL up to 4096 characters.",
        ));
    }
    if let Some(title) = capture.page_title.as_deref()
        && title.chars().count() > 1000
    {
        issues.push(ValidationIssue::body(
            "/page_title",
            "too_long",
            "Page title must be at most 1000 characters.",
        ));
    }
}

fn validate_annotation_time(
    annotation: &Annotation,
    prefix: &str,
    is_video: bool,
    video_duration: Option<u64>,
    issues: &mut Vec<ValidationIssue>,
) {
    if is_video {
        match &annotation.time {
            None => issues.push(ValidationIssue::body(
                format!("{prefix}/time"),
                "required",
                "Video annotations require a timecode.",
            )),
            Some(time) => {
                if let Some(duration) = video_duration
                    && time.max_ms() > duration
                {
                    issues.push(ValidationIssue::body(
                        format!("{prefix}/time"),
                        "out_of_range",
                        "Timecode must not exceed media duration_ms.",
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
}

fn validate_pin_numbers(pin_numbers: &[u32], issues: &mut Vec<ValidationIssue>) {
    let mut sorted = pin_numbers.to_vec();
    sorted.sort_unstable();
    for (index, number) in sorted.iter().enumerate() {
        let expected = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if *number != expected {
            issues.push(ValidationIssue::body(
                "/annotations",
                "invalid_value",
                "Pin numbers must be unique and assigned 1..n in creation order.",
            ));
            return;
        }
    }
}

fn valid_mime(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && value.contains('/')
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'/' | b'+' | b'.' | b'-')
        })
}

/// Reference to an artifact in a visual round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoundArtifact {
    /// Artifact kind.
    pub kind: RoundArtifactKind,
    /// Artifact metadata id.
    pub artifact_id: ArtifactId,
    /// Content hash.
    pub sha256: Sha256Hash,
}

/// Visual round submission/iteration schema v1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VisualRound {
    /// Schema version (must be 1).
    pub schema_version: u32,
    /// Round id.
    pub id: RoundId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Linked task or null.
    #[serde(default)]
    pub task_id: Option<TaskId>,
    /// Linked run; required for `proof` rounds.
    #[serde(default)]
    pub run_id: Option<RunId>,
    /// Capture this round belongs to.
    pub capture_id: CaptureId,
    /// Round kind.
    pub kind: RoundKind,
    /// Monotonic round number per task starting at 1.
    pub round_number: u32,
    /// Previous round in the chain.
    #[serde(default)]
    pub previous_round_id: Option<RoundId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Creating actor.
    pub created_by: ActorRef,
    /// Optional plain-text summary (max 4000 chars).
    #[serde(default)]
    pub summary: Option<String>,
    /// Submitted artifacts preserved alongside original annotations.
    #[serde(default)]
    pub artifacts: Vec<RoundArtifact>,
}

impl Validate for VisualRound {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.schema_version != CAPTURE_SCHEMA_VERSION {
            issues.push(ValidationIssue::body(
                "/schema_version",
                "invalid_enum",
                "Unsupported capture schema version.",
            ));
        }
        if self.round_number == 0 {
            issues.push(ValidationIssue::body(
                "/round_number",
                "out_of_range",
                "Round number starts at 1.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/summary",
            self.summary.as_deref(),
            MAX_CAPTURE_NOTE_CHARS,
        );
        if self.kind == RoundKind::Proof && self.run_id.is_none() {
            issues.push(ValidationIssue::body(
                "/run_id",
                "required",
                "Proof rounds must link the run that produced the evidence.",
            ));
        }
        if let Some(previous) = self.previous_round_id
            && previous == self.id
        {
            issues.push(ValidationIssue::body(
                "/previous_round_id",
                "invalid_value",
                "A round cannot reference itself as previous.",
            ));
        }
        issues
    }
}

impl VisualRound {
    /// Validates project/task/run/capture links between a round and its capture.
    ///
    /// Cross-project links return validation issues; the server maps those to `404`/`422` per the
    /// isolation policy and records no state change.
    ///
    /// # Errors
    ///
    /// Returns deterministically sorted link validation issues.
    pub fn validate_links(&self, capture: &VisualCapture) -> Result<(), Vec<ValidationIssue>> {
        let mut issues = Vec::new();
        if self.project_id != capture.project_id {
            issues.push(ValidationIssue::body(
                "/project_id",
                "conflict",
                "Round project must match the capture project.",
            ));
        }
        if self.capture_id != capture.id {
            issues.push(ValidationIssue::body(
                "/capture_id",
                "conflict",
                "Round capture_id must match the capture.",
            ));
        }
        if let (Some(round_task), Some(capture_task)) = (self.task_id, capture.task_id)
            && round_task != capture_task
        {
            issues.push(ValidationIssue::body(
                "/task_id",
                "conflict",
                "Round task must match the capture task.",
            ));
        }
        if let (Some(round_run), Some(capture_run)) = (self.run_id, capture.run_id)
            && round_run != capture_run
        {
            issues.push(ValidationIssue::body(
                "/run_id",
                "conflict",
                "Round run must match the capture run.",
            ));
        }
        if issues.is_empty() {
            Ok(())
        } else {
            sort_issues(&mut issues);
            Err(issues)
        }
    }
}

/// Trace action kind (no keystroke text is recorded by default).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TraceActionKind {
    /// Pointer click.
    Click,
    /// Key press without storing the key text by default.
    Key,
    /// Navigation event.
    Navigation,
}

/// Trace console entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceConsoleEntry {
    /// Severity.
    pub level: LogLevel,
    /// Milliseconds from capture start.
    pub timestamp_ms: u64,
    /// Bounded console message (redacted before upload).
    pub message: String,
}

/// Trace network entry; headers, cookies and query tokens are scrubbed before storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceNetworkEntry {
    /// HTTP method.
    pub method: String,
    /// Scrubbed URL.
    pub url: String,
    /// Response status when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Duration in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// Trace user-action entry (no keystroke text by default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceActionEntry {
    /// Action kind.
    pub kind: TraceActionKind,
    /// Milliseconds from capture start.
    pub timestamp_ms: u64,
    /// Optional selector/route target, never keystroke text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// Trace JSON document v1 (`version: 1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceDocument {
    /// Trace schema version (must be 1).
    pub version: u32,
    /// Console entries.
    #[serde(default)]
    pub console: Vec<TraceConsoleEntry>,
    /// Network entries.
    #[serde(default)]
    pub network: Vec<TraceNetworkEntry>,
    /// Action entries.
    #[serde(default)]
    pub actions: Vec<TraceActionEntry>,
}

impl Validate for TraceDocument {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.version != 1 {
            issues.push(ValidationIssue::body(
                "/version",
                "invalid_enum",
                "Unsupported trace version.",
            ));
        }
        if self.console.len() > MAX_TRACE_ENTRIES {
            issues.push(ValidationIssue::body(
                "/console",
                "too_long",
                format!("At most {MAX_TRACE_ENTRIES} console entries are allowed."),
            ));
        }
        if self.network.len() > MAX_TRACE_ENTRIES {
            issues.push(ValidationIssue::body(
                "/network",
                "too_long",
                format!("At most {MAX_TRACE_ENTRIES} network entries are allowed."),
            ));
        }
        if self.actions.len() > MAX_TRACE_ENTRIES {
            issues.push(ValidationIssue::body(
                "/actions",
                "too_long",
                format!("At most {MAX_TRACE_ENTRIES} action entries are allowed."),
            ));
        }
        for (index, entry) in self.network.iter().enumerate() {
            let invalid_method = entry.method.is_empty()
                || entry.method.len() > 16
                || !entry
                    .method
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte == b'-');
            let invalid_url = entry.url.len() > 4096
                || !(entry.url.starts_with("http://") || entry.url.starts_with("https://"));
            if invalid_method {
                issues.push(ValidationIssue::body(
                    format!("/network/{index}/method"),
                    "invalid_format",
                    "Network method must be an uppercase HTTP method.",
                ));
            }
            if invalid_url {
                issues.push(ValidationIssue::body(
                    format!("/network/{index}/url"),
                    "invalid_format",
                    "Network URL must be http/https up to 4096 characters.",
                ));
            }
        }
        issues
    }
}
