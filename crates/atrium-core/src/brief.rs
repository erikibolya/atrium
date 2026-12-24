//! Pure Atrium Brief validation, sketch sanitization and conversion-to-task rules (P8-01).
//!
//! No I/O, database, clock or network access lives here. The server service and the desktop
//! authoring UI share these deterministic caps and rules:
//!
//! - graph node/edge caps, unique ids, typed node/edge kinds;
//! - dependency edges and explicit node dependencies must be acyclic; flow/machine transitions
//!   may form cycles;
//! - sketch shapes use bounded normalized `[0,1]` coordinates and plain labels (no HTML/script);
//! - markdown/description text is bounded and rejects raw HTML/script markup;
//! - conversion preview drafts, acceptance-criteria extraction/normalization, parent/child goal
//!   validation and deterministic idempotency keys.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::model::TaskKind;

/// Current brief schema version.
pub const BRIEF_SCHEMA_VERSION: u32 = 1;
/// Maximum graph nodes per brief.
pub const MAX_NODES: usize = 200;
/// Maximum graph edges per brief.
pub const MAX_EDGES: usize = 600;
/// Maximum sketches per brief.
pub const MAX_SKETCHES: usize = 50;
/// Maximum shapes per sketch.
pub const MAX_SHAPES_PER_SKETCH: usize = 200;
/// Maximum brief title characters.
pub const MAX_TITLE_CHARS: usize = 200;
/// Maximum brief markdown/description characters.
pub const MAX_DESCRIPTION_CHARS: usize = 32_000;
/// Maximum serialized workspace JSON bytes (7 MiB; leaves headroom below the 8 MiB PostgreSQL
/// jsonb text CHECK so large multi-app workspaces validate before hitting the database).
pub const MAX_WORKSPACE_BYTES: usize = 7 * 1024 * 1024;
/// Maximum v2 function-map nodes in a brief workspace.
pub const MAX_WORKSPACE_SPEC_NODES: usize = 20_000;
/// Maximum v2 function-map edges in a brief workspace.
pub const MAX_WORKSPACE_SPEC_EDGES: usize = 50_000;
/// Maximum v2 screen specs in a brief workspace.
pub const MAX_WORKSPACE_SCREENS: usize = 10_000;
/// Maximum id length inside workspace v2 nodes/screens/edges.
pub const MAX_WORKSPACE_ID_CHARS: usize = 200;
/// Maximum title length inside workspace v2 nodes/screens.
pub const MAX_WORKSPACE_TITLE_CHARS: usize = 600;
/// Maximum free-text length inside workspace v2 nodes/sections.
pub const MAX_WORKSPACE_TEXT_CHARS: usize = 32_000;
/// Maximum node title characters.
pub const MAX_NODE_TITLE_CHARS: usize = 200;
/// Maximum node text characters.
pub const MAX_NODE_TEXT_CHARS: usize = 4_000;
/// Maximum node/sketch id characters.
pub const MAX_ID_CHARS: usize = 64;
/// Maximum sketch title characters.
pub const MAX_SKETCH_TITLE_CHARS: usize = 200;
/// Maximum sketch shape label characters.
pub const MAX_SHAPE_LABEL_CHARS: usize = 200;
/// Maximum acceptance criteria items per node/draft.
pub const MAX_ACCEPTANCE_ITEMS: usize = 32;
/// Maximum characters of one acceptance criterion.
pub const MAX_ACCEPTANCE_ITEM_CHARS: usize = 300;
/// Maximum declared node dependencies.
pub const MAX_DEPENDENCIES: usize = 32;
/// Maximum role key characters.
pub const MAX_ROLE_KEY_CHARS: usize = 64;
/// Maximum task description characters carried from a brief draft.
pub const MAX_CONVERSION_DESCRIPTION_CHARS: usize = 16_000;
/// Maximum idempotency key characters.
pub const MAX_IDEMPOTENCY_KEY_CHARS: usize = 200;
/// Maximum reference images attached to one brief.
pub const MAX_BRIEF_IMAGES: usize = 64;
/// Maximum active regions per reference image.
pub const MAX_IMAGE_REGIONS: usize = 100;
/// Maximum reference image title characters.
pub const MAX_IMAGE_TITLE_CHARS: usize = 200;
/// Maximum region label characters.
pub const MAX_REGION_LABEL_CHARS: usize = 200;
/// Maximum region note characters.
pub const MAX_REGION_NOTE_CHARS: usize = 4_000;
/// Maximum HTML selector characters for region comparison.
pub const MAX_HTML_SELECTOR_CHARS: usize = 300;

/// Node kinds accepted by Atrium Brief.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// Flowchart step.
    Flowchart,
    /// Dependency DAG item.
    Dependency,
    /// State machine state.
    MachineGraph,
    /// Task proposal node.
    Task,
    /// Goal/parent task proposal node.
    Goal,
    /// Plain note.
    Note,
    /// Decision record.
    Decision,
    /// Design proposal sketch.
    Sketch,
}

impl NodeKind {
    /// Every node kind in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Flowchart,
        Self::Dependency,
        Self::MachineGraph,
        Self::Task,
        Self::Goal,
        Self::Note,
        Self::Decision,
        Self::Sketch,
    ];

    /// Stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flowchart => "flowchart",
            Self::Dependency => "dependency",
            Self::MachineGraph => "machine_graph",
            Self::Task => "task",
            Self::Goal => "goal",
            Self::Note => "note",
            Self::Decision => "decision",
            Self::Sketch => "sketch",
        }
    }

    /// Parses a wire/database name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
    }
}

impl fmt::Display for NodeKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Edge kinds accepted by Atrium Brief.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// Flowchart flow transition (cycles allowed).
    Flow,
    /// Dependency edge (must stay acyclic).
    Dependency,
    /// State-machine transition (cycles allowed).
    Transition,
}

impl EdgeKind {
    /// Every edge kind in declaration order.
    pub const ALL: &'static [Self] = &[Self::Flow, Self::Dependency, Self::Transition];

    /// Stable `snake_case` name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flow => "flow",
            Self::Dependency => "dependency",
            Self::Transition => "transition",
        }
    }

    /// Parses a wire/database name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
    }
}

impl fmt::Display for EdgeKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Brief lifecycle status (review transitions are owned by the server review service).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BriefStatus {
    /// Editable draft.
    Draft,
    /// Submitted for human review (read-only until decided).
    InReview,
    /// Human-approved; snapshot immutable until a new revision opens.
    Approved,
    /// Human requested changes with typed feedback; editable again.
    ChangesRequested,
}

impl BriefStatus {
    /// Stable `snake_case` name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in_review",
            Self::Approved => "approved",
            Self::ChangesRequested => "changes_requested",
        }
    }

    /// Parses a wire/database name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "in_review" => Some(Self::InReview),
            "approved" => Some(Self::Approved),
            "changes_requested" => Some(Self::ChangesRequested),
            _ => None,
        }
    }
}

impl fmt::Display for BriefStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Sketch shape kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SketchShapeKind {
    /// Bounding-box rectangle.
    Rectangle,
    /// Bounding-box ellipse.
    Ellipse,
    /// Straight line from `(x, y)` to `(to_x, to_y)`.
    Line,
    /// Arrow from `(x, y)` to `(to_x, to_y)`.
    Arrow,
    /// Plain text label position.
    Text,
}

impl SketchShapeKind {
    /// Every shape kind in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Rectangle,
        Self::Ellipse,
        Self::Line,
        Self::Arrow,
        Self::Text,
    ];

    /// Stable `snake_case` name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Ellipse => "ellipse",
            Self::Line => "line",
            Self::Arrow => "arrow",
            Self::Text => "text",
        }
    }

    /// Parses a wire/database name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
    }
}

impl fmt::Display for SketchShapeKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Validation failure produced by pure brief rules.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BriefError {
    /// JSON pointer path within the brief request/content.
    path: String,
    /// Stable short validator code.
    code: &'static str,
    /// Fixed English message (never echoes raw content/secrets).
    message: String,
}

impl BriefError {
    /// Creates a validation error.
    #[must_use]
    pub fn new(path: impl Into<String>, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            code,
            message: message.into(),
        }
    }

    /// JSON pointer path.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Stable validator code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// Fixed message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for BriefError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({}): {}", self.path, self.code, self.message)
    }
}

impl std::error::Error for BriefError {}

/// One graph node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BriefNode {
    /// Stable local node id (unique per brief).
    pub id: String,
    /// Node kind.
    pub kind: NodeKind,
    /// Short title.
    pub title: String,
    /// Markdown/plain text body (rendered as text, never raw HTML).
    #[serde(default)]
    pub text: String,
    /// Normalized canvas x in `[0,1]`.
    pub x: f64,
    /// Normalized canvas y in `[0,1]`.
    pub y: f64,
    /// Acceptance criteria lines for conversion drafts.
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    /// Declared dependency node ids.
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Optional parent goal/task node id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_node_id: Option<String>,
    /// Optional sketch id attached to this node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch_id: Option<String>,
}

/// One graph edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefEdge {
    /// Stable local edge id (unique per brief).
    pub id: String,
    /// Source node id.
    pub from: String,
    /// Target node id.
    pub to: String,
    /// Edge kind.
    pub kind: EdgeKind,
    /// Optional plain label.
    #[serde(default)]
    pub label: String,
}

/// Brief graph (bounded).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BriefGraph {
    /// Nodes.
    #[serde(default)]
    pub nodes: Vec<BriefNode>,
    /// Edges.
    #[serde(default)]
    pub edges: Vec<BriefEdge>,
}

/// One bounded vector shape with normalized coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SketchShape {
    /// Shape id unique within its sketch.
    pub id: String,
    /// Shape kind.
    pub kind: SketchShapeKind,
    /// Normalized x in `[0,1]`.
    pub x: f64,
    /// Normalized y in `[0,1]`.
    pub y: f64,
    /// Normalized width in `[0,1]` for boxes/text.
    #[serde(default)]
    pub width: f64,
    /// Normalized height in `[0,1]` for boxes/text.
    #[serde(default)]
    pub height: f64,
    /// Arrow/line end x in `[0,1]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_x: Option<f64>,
    /// Arrow/line end y in `[0,1]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_y: Option<f64>,
    /// Plain label (never rendered as HTML).
    #[serde(default)]
    pub label: String,
}

/// Bounded sketch with normalized canvas dimensions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BriefSketch {
    /// Sketch id unique per brief.
    pub id: String,
    /// Short title.
    pub title: String,
    /// Logical canvas width (aspect only; coordinates stay normalized).
    pub canvas_width: u32,
    /// Logical canvas height (aspect only; coordinates stay normalized).
    pub canvas_height: u32,
    /// Shapes (bounded, sanitized).
    #[serde(default)]
    pub shapes: Vec<SketchShape>,
}

fn default_workspace_value() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

/// One normalized active region on a reference image.
///
/// Coordinates stay normalized `[0,1]` so every device maps the same area over the original
/// pixel dimensions. `html_selector` optionally records the HTML element the region compares to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BriefImageRegion {
    /// Plain label (never rendered as HTML).
    #[serde(default)]
    pub label: String,
    /// Plain note (never rendered as HTML).
    #[serde(default)]
    pub note: String,
    /// Active regions are highlighted; inactive regions stay stored but muted.
    #[serde(default = "default_region_active")]
    pub active: bool,
    /// Optional plain HTML selector used for comparison with an HTML rendering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html_selector: Option<String>,
    /// Normalized x in `[0,1]`.
    pub x: f64,
    /// Normalized y in `[0,1]`.
    pub y: f64,
    /// Normalized width in `(0,1]`.
    pub width: f64,
    /// Normalized height in `(0,1]`.
    pub height: f64,
}

const fn default_region_active() -> bool {
    true
}

/// Pixel rectangle derived from a normalized region over original image dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BriefImagePixelRect {
    /// Left pixel offset.
    pub x: u32,
    /// Top pixel offset.
    pub y: u32,
    /// Pixel width (at least 1).
    pub width: u32,
    /// Pixel height (at least 1).
    pub height: u32,
}

impl BriefImageRegion {
    /// Maps the normalized region onto the image's original pixel dimensions.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn pixel_rect(&self, image_width: u32, image_height: u32) -> BriefImagePixelRect {
        // Coordinates are clamped finite values in `[0,1]`, scaled by a `u32` extent and rounded
        // into the non-negative bounded pixel range before the saturating cast.
        fn scaled(value: f64, extent: u32) -> u32 {
            let raw = (value.clamp(0.0, 1.0) * f64::from(extent)).round();
            if !raw.is_finite() || raw <= 0.0 {
                return 0;
            }
            if raw >= f64::from(u32::MAX) {
                return u32::MAX;
            }
            raw as u32
        }
        let x = scaled(self.x, image_width).min(image_width.saturating_sub(1));
        let y = scaled(self.y, image_height).min(image_height.saturating_sub(1));
        let width = scaled(self.width, image_width)
            .max(1)
            .min(image_width.saturating_sub(x).max(1));
        let height = scaled(self.height, image_height)
            .max(1)
            .min(image_height.saturating_sub(y).max(1));
        BriefImagePixelRect {
            x,
            y,
            width,
            height,
        }
    }
}

/// Validates bounded active regions on a reference image.
///
/// Regions must use normalized `[0,1]` geometry inside the image bounds, bounded plain text and
/// unique ids where supplied by callers. No raw HTML/script markup is accepted.
#[must_use]
pub fn validate_image_regions(regions: &[BriefImageRegion]) -> Vec<BriefError> {
    let mut issues = Vec::new();
    if regions.len() > MAX_IMAGE_REGIONS {
        issues.push(BriefError::new(
            "/regions",
            "too_many",
            format!("At most {MAX_IMAGE_REGIONS} regions are allowed."),
        ));
    }
    for (index, region) in regions.iter().enumerate() {
        let base = format!("/regions/{index}");
        if !region.x.is_finite() || !(0.0..=1.0).contains(&region.x) {
            issues.push(BriefError::new(
                format!("{base}/x"),
                "out_of_range",
                "Coordinate must be within [0,1].",
            ));
        }
        if !region.y.is_finite() || !(0.0..=1.0).contains(&region.y) {
            issues.push(BriefError::new(
                format!("{base}/y"),
                "out_of_range",
                "Coordinate must be within [0,1].",
            ));
        }
        if !region.width.is_finite() || region.width <= 0.0 || region.width > 1.0 {
            issues.push(BriefError::new(
                format!("{base}/width"),
                "out_of_range",
                "Width must be within (0,1].",
            ));
        }
        if !region.height.is_finite() || region.height <= 0.0 || region.height > 1.0 {
            issues.push(BriefError::new(
                format!("{base}/height"),
                "out_of_range",
                "Height must be within (0,1].",
            ));
        }
        if region.x.is_finite()
            && region.y.is_finite()
            && region.width.is_finite()
            && region.height.is_finite()
            && region.width > 0.0
            && region.height > 0.0
            && (region.x + region.width > 1.000_000_1 || region.y + region.height > 1.000_000_1)
        {
            issues.push(BriefError::new(
                format!("{base}/bounds"),
                "out_of_bounds",
                "Region extends beyond the image bounds.",
            ));
        }
        if char_len(&region.label) > MAX_REGION_LABEL_CHARS {
            issues.push(BriefError::new(
                format!("{base}/label"),
                "too_long",
                format!("Must be at most {MAX_REGION_LABEL_CHARS} characters."),
            ));
        }
        if char_len(&region.note) > MAX_REGION_NOTE_CHARS {
            issues.push(BriefError::new(
                format!("{base}/note"),
                "too_long",
                format!("Must be at most {MAX_REGION_NOTE_CHARS} characters."),
            ));
        }
        if has_unsafe_markup(&region.label) || has_unsafe_markup(&region.note) {
            issues.push(BriefError::new(
                base.clone(),
                "unsafe_markup",
                "Raw HTML/script markup is not allowed.",
            ));
        }
        if let Some(selector) = region.html_selector.as_deref() {
            if char_len(selector) > MAX_HTML_SELECTOR_CHARS {
                issues.push(BriefError::new(
                    format!("{base}/html_selector"),
                    "too_long",
                    format!("Must be at most {MAX_HTML_SELECTOR_CHARS} characters."),
                ));
            }
            if selector.chars().any(char::is_control) || has_unsafe_markup(selector) {
                issues.push(BriefError::new(
                    format!("{base}/html_selector"),
                    "invalid_format",
                    "HTML selector must be plain comparison selector text.",
                ));
            }
        }
    }
    issues
}

/// Validates a reference image title/display label.
#[must_use]
pub fn validate_image_title(title: &str) -> Vec<BriefError> {
    let mut issues = Vec::new();
    if char_len(title) > MAX_IMAGE_TITLE_CHARS {
        issues.push(BriefError::new(
            "/title",
            "too_long",
            format!("Must be at most {MAX_IMAGE_TITLE_CHARS} characters."),
        ));
    }
    if has_unsafe_markup(title) {
        issues.push(BriefError::new(
            "/title",
            "unsafe_markup",
            "Raw HTML/script markup is not allowed.",
        ));
    }
    issues
}

/// Complete editable brief content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BriefContent {
    /// Brief title.
    pub title: String,
    /// Markdown/plain description.
    #[serde(default)]
    pub description: String,
    /// Graph nodes/edges.
    #[serde(default)]
    pub graph: BriefGraph,
    /// Sketches.
    #[serde(default)]
    pub sketches: Vec<BriefSketch>,
    /// Brief workspace JSON document (overview, steps, diagrams, data model, prototype, plan).
    #[serde(default = "default_workspace_value")]
    pub workspace: serde_json::Value,
}

impl Default for BriefContent {
    fn default() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            graph: BriefGraph::default(),
            sketches: Vec::new(),
            workspace: default_workspace_value(),
        }
    }
}

fn char_len(value: &str) -> usize {
    value.chars().count()
}

fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_owned();
    }
    value.chars().take(max).collect()
}

/// Detects raw HTML tags or script-bearing URI/handler patterns.
///
/// Plain text/markdown/sketch labels never need raw HTML; comparisons like `1 < 2` remain valid
/// because only `<` followed by a letter or `/` is treated as a tag.
#[must_use]
pub fn has_unsafe_markup(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    for needle in [
        "javascript:",
        "vbscript:",
        "data:text/html",
        "<script",
        "</script",
        "<iframe",
        "<object",
        "<embed",
        "<svg",
        "<style",
        "<link",
        "<meta",
        "onerror=",
        "onload=",
        "onclick=",
        "onmouseover=",
    ] {
        if lower.contains(needle) {
            return true;
        }
    }
    let bytes = value.as_bytes();
    for index in 0..bytes.len().saturating_sub(1) {
        if bytes[index] == b'<' {
            let next = bytes[index + 1];
            if next.is_ascii_alphabetic() || next == b'/' || next == b'!' || next == b'?' {
                return true;
            }
        }
    }
    false
}

/// Returns true when a local id uses only allowed characters and length.
#[must_use]
pub fn is_valid_brief_id(value: &str) -> bool {
    !value.is_empty()
        && char_len(value) <= MAX_ID_CHARS
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// Clamps a coordinate into `[0,1]` (non-finite becomes `0`).
#[must_use]
pub fn clamp_normalized(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn push_issue(
    errors: &mut Vec<BriefError>,
    path: impl Into<String>,
    code: &'static str,
    message: impl Into<String>,
) {
    errors.push(BriefError::new(path, code, message));
}

fn validate_plain_text(
    errors: &mut Vec<BriefError>,
    path: &str,
    value: &str,
    max_chars: usize,
    required: bool,
) {
    let trimmed = value.trim();
    if required && trimmed.is_empty() {
        push_issue(errors, path, "required", "Must not be empty.");
    }
    if char_len(value) > max_chars {
        push_issue(
            errors,
            path,
            "too_long",
            format!("Must be at most {max_chars} characters."),
        );
    }
    if has_unsafe_markup(value) {
        push_issue(
            errors,
            path,
            "unsafe_markup",
            "Raw HTML/script markup is not allowed; use plain text or markdown.",
        );
    }
}

fn validate_coordinate(errors: &mut Vec<BriefError>, path: String, value: f64) {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        push_issue(
            errors,
            path,
            "invalid_coordinate",
            "Normalized coordinate must be finite and within [0, 1].",
        );
    }
}

/// Validates sketch shapes and normalized geometry.
fn validate_sketch_shape(errors: &mut Vec<BriefError>, base: &str, shape: &SketchShape) {
    let path = format!("{base}/shapes");
    if !is_valid_brief_id(&shape.id) {
        push_issue(
            errors,
            format!("{base}/id"),
            "invalid_format",
            "Shape id must be 1..=64 characters of letters, digits, '-', '_' or '.'.",
        );
    }
    validate_plain_text(
        errors,
        &format!("{base}/label"),
        &shape.label,
        MAX_SHAPE_LABEL_CHARS,
        shape.kind == SketchShapeKind::Text,
    );
    validate_coordinate(errors, format!("{base}/x"), shape.x);
    validate_coordinate(errors, format!("{base}/y"), shape.y);
    match shape.kind {
        SketchShapeKind::Rectangle | SketchShapeKind::Ellipse => {
            if !shape.width.is_finite() || shape.width <= 0.0 || shape.width > 1.0 {
                push_issue(
                    errors,
                    format!("{base}/width"),
                    "invalid_coordinate",
                    "Shape width must be finite and within (0, 1].",
                );
            }
            if !shape.height.is_finite() || shape.height <= 0.0 || shape.height > 1.0 {
                push_issue(
                    errors,
                    format!("{base}/height"),
                    "invalid_coordinate",
                    "Shape height must be finite and within (0, 1].",
                );
            }
            if shape.x.is_finite()
                && shape.y.is_finite()
                && shape.width.is_finite()
                && shape.height.is_finite()
                && (shape.x + shape.width > 1.0 + f64::EPSILON
                    || shape.y + shape.height > 1.0 + f64::EPSILON)
            {
                push_issue(
                    errors,
                    path,
                    "invalid_coordinate",
                    "Shape must stay within normalized [0, 1] bounds.",
                );
            }
        }
        SketchShapeKind::Line | SketchShapeKind::Arrow => match (shape.to_x, shape.to_y) {
            (Some(to_x), Some(to_y)) => {
                validate_coordinate(errors, format!("{base}/to_x"), to_x);
                validate_coordinate(errors, format!("{base}/to_y"), to_y);
            }
            _ => push_issue(
                errors,
                format!("{base}/to_x"),
                "required",
                "Line/arrow shapes require finite to_x and to_y.",
            ),
        },
        SketchShapeKind::Text => {
            if !shape.width.is_finite() || shape.width < 0.0 {
                push_issue(
                    errors,
                    format!("{base}/width"),
                    "invalid_coordinate",
                    "Text width must be finite and non-negative.",
                );
            }
            if !shape.height.is_finite() || shape.height < 0.0 {
                push_issue(
                    errors,
                    format!("{base}/height"),
                    "invalid_coordinate",
                    "Text height must be finite and non-negative.",
                );
            }
            if shape.x.is_finite()
                && shape.y.is_finite()
                && shape.width.is_finite()
                && shape.height.is_finite()
                && (shape.x + shape.width > 1.0 + f64::EPSILON
                    || shape.y + shape.height > 1.0 + f64::EPSILON)
            {
                push_issue(
                    errors,
                    path,
                    "invalid_coordinate",
                    "Text must stay within normalized [0, 1] bounds.",
                );
            }
        }
    }
}

#[allow(clippy::too_many_lines)]
fn validate_sketches(errors: &mut Vec<BriefError>, sketches: &[BriefSketch]) {
    if sketches.len() > MAX_SKETCHES {
        push_issue(
            errors,
            "/sketches",
            "too_many",
            format!("At most {MAX_SKETCHES} sketches are allowed."),
        );
    }
    let mut seen_sketch_ids = BTreeSet::new();
    for (index, sketch) in sketches.iter().enumerate() {
        let base = format!("/sketches/{index}");
        if !is_valid_brief_id(&sketch.id) || !seen_sketch_ids.insert(sketch.id.as_str()) {
            push_issue(
                errors,
                format!("{base}/id"),
                "duplicate_id",
                "Sketch ids must be valid and unique.",
            );
        }
        validate_plain_text(
            errors,
            &format!("{base}/title"),
            &sketch.title,
            MAX_SKETCH_TITLE_CHARS,
            true,
        );
        if sketch.canvas_width == 0 || sketch.canvas_width > 10_000 {
            push_issue(
                errors,
                format!("{base}/canvas_width"),
                "out_of_range",
                "Canvas width must be between 1 and 10000.",
            );
        }
        if sketch.canvas_height == 0 || sketch.canvas_height > 10_000 {
            push_issue(
                errors,
                format!("{base}/canvas_height"),
                "out_of_range",
                "Canvas height must be between 1 and 10000.",
            );
        }
        if sketch.shapes.len() > MAX_SHAPES_PER_SKETCH {
            push_issue(
                errors,
                format!("{base}/shapes"),
                "too_many",
                format!("At most {MAX_SHAPES_PER_SKETCH} shapes are allowed per sketch."),
            );
        }
        let mut seen_shape_ids = BTreeSet::new();
        for (shape_index, shape) in sketch.shapes.iter().enumerate() {
            let shape_base = format!("{base}/shapes/{shape_index}");
            if !seen_shape_ids.insert(shape.id.as_str()) {
                push_issue(
                    errors,
                    format!("{shape_base}/id"),
                    "duplicate_id",
                    "Shape ids must be unique within a sketch.",
                );
            }
            validate_sketch_shape(errors, &shape_base, shape);
        }
    }
}

fn acyclic(edges: &[(String, String)]) -> bool {
    let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
    for (from, to) in edges {
        adjacency
            .entry(from.as_str())
            .or_default()
            .push(to.as_str());
        indegree.entry(from.as_str()).or_insert(0);
        *indegree.entry(to.as_str()).or_insert(0) += 1;
    }
    let mut queue: VecDeque<&str> = indegree
        .iter()
        .filter(|(_, degree)| **degree == 0)
        .map(|(node, _)| *node)
        .collect();
    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        if let Some(targets) = adjacency.get(node) {
            for target in targets {
                if let Some(degree) = indegree.get_mut(target) {
                    *degree = degree.saturating_sub(1);
                    if *degree == 0 {
                        queue.push_back(target);
                    }
                }
            }
        }
    }
    visited == indegree.len()
}

#[allow(clippy::too_many_lines)]
fn validate_graph(errors: &mut Vec<BriefError>, graph: &BriefGraph, sketch_ids: &BTreeSet<&str>) {
    if graph.nodes.len() > MAX_NODES {
        push_issue(
            errors,
            "/graph/nodes",
            "too_many",
            format!("At most {MAX_NODES} nodes are allowed."),
        );
    }
    if graph.edges.len() > MAX_EDGES {
        push_issue(
            errors,
            "/graph/edges",
            "too_many",
            format!("At most {MAX_EDGES} edges are allowed."),
        );
    }
    let mut node_ids: BTreeSet<&str> = BTreeSet::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        let base = format!("/graph/nodes/{index}");
        if !is_valid_brief_id(&node.id) {
            push_issue(
                errors,
                format!("{base}/id"),
                "invalid_format",
                "Node id must be 1..=64 characters of letters, digits, '-', '_' or '.'.",
            );
        } else if !node_ids.insert(node.id.as_str()) {
            push_issue(
                errors,
                format!("{base}/id"),
                "duplicate_id",
                "Node ids must be unique.",
            );
        }
        validate_plain_text(
            errors,
            &format!("{base}/title"),
            &node.title,
            MAX_NODE_TITLE_CHARS,
            true,
        );
        validate_plain_text(
            errors,
            &format!("{base}/text"),
            &node.text,
            MAX_NODE_TEXT_CHARS,
            false,
        );
        validate_coordinate(errors, format!("{base}/x"), node.x);
        validate_coordinate(errors, format!("{base}/y"), node.y);
        if node.acceptance_criteria.len() > MAX_ACCEPTANCE_ITEMS {
            push_issue(
                errors,
                format!("{base}/acceptance_criteria"),
                "too_many",
                format!("At most {MAX_ACCEPTANCE_ITEMS} acceptance criteria are allowed."),
            );
        }
        for (criterion_index, criterion) in node.acceptance_criteria.iter().enumerate() {
            let criterion_path = format!("{base}/acceptance_criteria/{criterion_index}");
            let trimmed = criterion.trim();
            if trimmed.is_empty() {
                push_issue(
                    errors,
                    &criterion_path,
                    "required",
                    "Acceptance criterion must not be empty.",
                );
            }
            if char_len(criterion) > MAX_ACCEPTANCE_ITEM_CHARS {
                push_issue(
                    errors,
                    &criterion_path,
                    "too_long",
                    format!("Must be at most {MAX_ACCEPTANCE_ITEM_CHARS} characters."),
                );
            }
            if has_unsafe_markup(criterion) {
                push_issue(
                    errors,
                    &criterion_path,
                    "unsafe_markup",
                    "Raw HTML/script markup is not allowed.",
                );
            }
        }
        if node.dependencies.len() > MAX_DEPENDENCIES {
            push_issue(
                errors,
                format!("{base}/dependencies"),
                "too_many",
                format!("At most {MAX_DEPENDENCIES} dependencies are allowed."),
            );
        }
        for (dep_index, dep) in node.dependencies.iter().enumerate() {
            if !is_valid_brief_id(dep) {
                push_issue(
                    errors,
                    format!("{base}/dependencies/{dep_index}"),
                    "invalid_format",
                    "Dependency must be a valid node id.",
                );
            } else if dep == &node.id {
                push_issue(
                    errors,
                    format!("{base}/dependencies/{dep_index}"),
                    "cycle",
                    "A node cannot depend on itself.",
                );
            }
        }
        if let Some(parent) = node.parent_node_id.as_deref()
            && (!is_valid_brief_id(parent) || parent == node.id)
        {
            push_issue(
                errors,
                format!("{base}/parent_node_id"),
                "invalid_reference",
                "Parent must be another valid node id.",
            );
        }
        if let Some(sketch_id) = node.sketch_id.as_deref()
            && !sketch_ids.contains(sketch_id)
        {
            push_issue(
                errors,
                format!("{base}/sketch_id"),
                "invalid_reference",
                "Sketch does not exist in this brief.",
            );
        }
        if node.kind == NodeKind::Sketch && node.sketch_id.is_none() {
            push_issue(
                errors,
                format!("{base}/sketch_id"),
                "required",
                "Sketch nodes must reference a bounded sketch.",
            );
        }
    }

    // Cross-node references and cycles for node.dependencies and parent links.
    let node_map: BTreeMap<&str, &BriefNode> = graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let mut dependency_pairs: Vec<(String, String)> = Vec::new();
    let mut parent_pairs: Vec<(String, String)> = Vec::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        let base = format!("/graph/nodes/{index}");
        let mut seen_deps = BTreeSet::new();
        for (dep_index, dep) in node.dependencies.iter().enumerate() {
            if !seen_deps.insert(dep.as_str()) {
                push_issue(
                    errors,
                    format!("{base}/dependencies/{dep_index}"),
                    "duplicate_id",
                    "Dependencies must be unique.",
                );
            }
            if is_valid_brief_id(dep) && dep != &node.id {
                if node_map.contains_key(dep.as_str()) {
                    dependency_pairs.push((node.id.clone(), dep.clone()));
                } else {
                    push_issue(
                        errors,
                        format!("{base}/dependencies/{dep_index}"),
                        "invalid_reference",
                        "Dependency node does not exist.",
                    );
                }
            }
        }
        if let Some(parent) = node.parent_node_id.as_deref()
            && is_valid_brief_id(parent)
            && parent != node.id
        {
            match node_map.get(parent) {
                Some(parent_node)
                    if matches!(parent_node.kind, NodeKind::Goal | NodeKind::Task) =>
                {
                    parent_pairs.push((node.id.clone(), parent.to_owned()));
                }
                Some(_) => push_issue(
                    errors,
                    format!("{base}/parent_node_id"),
                    "invalid_reference",
                    "Parent node must be a goal or task node.",
                ),
                None => push_issue(
                    errors,
                    format!("{base}/parent_node_id"),
                    "invalid_reference",
                    "Parent node does not exist.",
                ),
            }
        }
    }
    if !dependency_pairs.is_empty() && !acyclic(&dependency_pairs) {
        push_issue(
            errors,
            "/graph/nodes",
            "cycle",
            "Node dependencies must be acyclic.",
        );
    }
    if !parent_pairs.is_empty() && !acyclic(&parent_pairs) {
        push_issue(
            errors,
            "/graph/nodes",
            "cycle",
            "Parent/child relations must be acyclic.",
        );
    }

    let mut edge_ids = BTreeSet::new();
    let mut dependency_edges: Vec<(String, String)> = Vec::new();
    for (index, edge) in graph.edges.iter().enumerate() {
        let base = format!("/graph/edges/{index}");
        if !is_valid_brief_id(&edge.id) || !edge_ids.insert(edge.id.as_str()) {
            push_issue(
                errors,
                format!("{base}/id"),
                "duplicate_id",
                "Edge ids must be valid and unique.",
            );
        }
        if !node_map.contains_key(edge.from.as_str()) {
            push_issue(
                errors,
                format!("{base}/from"),
                "invalid_reference",
                "Edge source node does not exist.",
            );
        }
        if !node_map.contains_key(edge.to.as_str()) {
            push_issue(
                errors,
                format!("{base}/to"),
                "invalid_reference",
                "Edge target node does not exist.",
            );
        }
        if edge.from == edge.to {
            push_issue(errors, &base, "cycle", "Self-loop edges are not allowed.");
        }
        validate_plain_text(
            errors,
            &format!("{base}/label"),
            &edge.label,
            MAX_SHAPE_LABEL_CHARS,
            false,
        );
        if edge.kind == EdgeKind::Dependency
            && node_map.contains_key(edge.from.as_str())
            && node_map.contains_key(edge.to.as_str())
            && edge.from != edge.to
        {
            dependency_edges.push((edge.from.clone(), edge.to.clone()));
        }
    }
    if !dependency_edges.is_empty() && !acyclic(&dependency_edges) {
        push_issue(
            errors,
            "/graph/edges",
            "cycle",
            "Dependency edges must form an acyclic graph.",
        );
    }
}

fn check_workspace_string(
    errors: &mut Vec<BriefError>,
    object: &serde_json::Value,
    base: &str,
    field: &str,
    max_chars: usize,
    required: bool,
) {
    let path = format!("{base}/{field}");
    match object.get(field) {
        Some(serde_json::Value::String(text)) => {
            if required && text.trim().is_empty() {
                push_issue(errors, path, "invalid_format", "Value must not be empty.");
            } else if text.chars().count() > max_chars {
                push_issue(
                    errors,
                    path,
                    "too_long",
                    format!("Value must be at most {max_chars} characters."),
                );
            }
        }
        Some(serde_json::Value::Null) if !required => {}
        Some(_) => push_issue(errors, path, "invalid_type", "Value must be a string."),
        None if required => push_issue(errors, path, "invalid_format", "Value is required."),
        None => {}
    }
}

fn validate_workspace_screen_sections(
    errors: &mut Vec<BriefError>,
    screen: &serde_json::Value,
    base: &str,
) {
    let Some(sections_value) = screen.get("sections") else {
        push_issue(
            errors,
            format!("{base}/sections"),
            "invalid_format",
            "Screen sections are required.",
        );
        return;
    };
    let Some(sections) = sections_value.as_array() else {
        push_issue(
            errors,
            format!("{base}/sections"),
            "invalid_type",
            "Sections must be an array.",
        );
        return;
    };
    if sections.len() > 50 {
        push_issue(
            errors,
            format!("{base}/sections"),
            "too_long",
            "A screen may have at most 50 sections.",
        );
    }
    for (section_index, section) in sections.iter().enumerate() {
        let section_base = format!("{base}/sections/{section_index}");
        if !section.is_object() {
            push_issue(
                errors,
                section_base,
                "invalid_type",
                "Section must be an object.",
            );
            continue;
        }
        check_workspace_string(
            errors,
            section,
            &section_base,
            "id",
            MAX_WORKSPACE_ID_CHARS,
            true,
        );
        check_workspace_string(errors, section, &section_base, "kind", 80, false);
        check_workspace_string(
            errors,
            section,
            &section_base,
            "title",
            MAX_WORKSPACE_TITLE_CHARS,
            false,
        );
        check_workspace_string(
            errors,
            section,
            &section_base,
            "text",
            MAX_WORKSPACE_TEXT_CHARS,
            false,
        );
    }
}

fn validate_workspace_screens(
    errors: &mut Vec<BriefError>,
    workspace: &serde_json::Value,
) -> BTreeSet<String> {
    let mut screen_ids = BTreeSet::new();
    let Some(screens_value) = workspace.get("screens") else {
        return screen_ids;
    };
    let Some(screens) = screens_value.as_array() else {
        push_issue(
            errors,
            "/workspace/screens",
            "invalid_type",
            "Workspace screens must be an array.",
        );
        return screen_ids;
    };
    if screens.len() > MAX_WORKSPACE_SCREENS {
        push_issue(
            errors,
            "/workspace/screens",
            "too_long",
            format!("Workspace screens must be at most {MAX_WORKSPACE_SCREENS} items."),
        );
    }
    for (index, screen) in screens.iter().enumerate() {
        let base = format!("/workspace/screens/{index}");
        if !screen.is_object() {
            push_issue(errors, base, "invalid_type", "Screen must be an object.");
            continue;
        }
        let before = errors.len();
        check_workspace_string(errors, screen, &base, "id", MAX_WORKSPACE_ID_CHARS, true);
        check_workspace_string(
            errors,
            screen,
            &base,
            "title",
            MAX_WORKSPACE_TITLE_CHARS,
            true,
        );
        check_workspace_string(errors, screen, &base, "app_key", 80, false);
        check_workspace_string(errors, screen, &base, "route", 500, false);
        check_workspace_string(errors, screen, &base, "layout", 80, false);
        if errors.len() == before
            && let Some(id) = screen.get("id").and_then(serde_json::Value::as_str)
            && !screen_ids.insert(id.to_owned())
        {
            push_issue(
                errors,
                format!("{base}/id"),
                "duplicate",
                "Screen id must be unique.",
            );
        }
        validate_workspace_screen_sections(errors, screen, &base);
    }
    screen_ids
}

fn validate_workspace_node_fields(
    errors: &mut Vec<BriefError>,
    node: &serde_json::Value,
    base: &str,
) -> bool {
    let before = errors.len();
    check_workspace_string(errors, node, base, "id", MAX_WORKSPACE_ID_CHARS, true);
    check_workspace_string(errors, node, base, "kind", 80, true);
    check_workspace_string(errors, node, base, "title", MAX_WORKSPACE_TITLE_CHARS, true);
    check_workspace_string(
        errors,
        node,
        base,
        "summary",
        MAX_WORKSPACE_TEXT_CHARS,
        false,
    );
    check_workspace_string(
        errors,
        node,
        base,
        "detail",
        MAX_WORKSPACE_TEXT_CHARS,
        false,
    );
    check_workspace_string(
        errors,
        node,
        base,
        "parent_id",
        MAX_WORKSPACE_ID_CHARS,
        false,
    );
    check_workspace_string(
        errors,
        node,
        base,
        "screen_id",
        MAX_WORKSPACE_ID_CHARS,
        false,
    );
    errors.len() == before
}

fn validate_workspace_nodes(
    errors: &mut Vec<BriefError>,
    workspace: &serde_json::Value,
    screen_ids: &BTreeSet<String>,
) {
    let Some(nodes_value) = workspace.get("spec_nodes") else {
        return;
    };
    let Some(nodes) = nodes_value.as_array() else {
        push_issue(
            errors,
            "/workspace/spec_nodes",
            "invalid_type",
            "Workspace spec_nodes must be an array.",
        );
        return;
    };
    if nodes.len() > MAX_WORKSPACE_SPEC_NODES {
        push_issue(
            errors,
            "/workspace/spec_nodes",
            "too_long",
            format!("Workspace spec_nodes must be at most {MAX_WORKSPACE_SPEC_NODES} items."),
        );
    }
    let mut node_ids = BTreeSet::new();
    let mut parent_refs: Vec<(String, String)> = Vec::new();
    let mut screen_refs: Vec<(String, String)> = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let base = format!("/workspace/spec_nodes/{index}");
        if !node.is_object() {
            push_issue(errors, base, "invalid_type", "Spec node must be an object.");
            continue;
        }
        if !validate_workspace_node_fields(errors, node, &base) {
            continue;
        }
        if let Some(id) = node.get("id").and_then(serde_json::Value::as_str)
            && !node_ids.insert(id.to_owned())
        {
            push_issue(
                errors,
                format!("{base}/id"),
                "duplicate",
                "Spec node id must be unique.",
            );
        }
        if let Some(parent) = node.get("parent_id").and_then(serde_json::Value::as_str)
            && !parent.trim().is_empty()
        {
            parent_refs.push((format!("{base}/parent_id"), parent.to_owned()));
        }
        if let Some(screen) = node.get("screen_id").and_then(serde_json::Value::as_str)
            && !screen.trim().is_empty()
        {
            screen_refs.push((format!("{base}/screen_id"), screen.to_owned()));
        }
    }
    for (path, parent) in parent_refs {
        if !node_ids.contains(&parent) {
            push_issue(
                errors,
                path,
                "invalid_reference",
                "Parent spec node does not exist.",
            );
        }
    }
    for (path, screen) in screen_refs {
        if !screen_ids.contains(&screen) {
            push_issue(
                errors,
                path,
                "invalid_reference",
                "Linked screen does not exist.",
            );
        }
    }
    validate_workspace_edges(errors, workspace, &node_ids);
}

fn validate_workspace_edges(
    errors: &mut Vec<BriefError>,
    workspace: &serde_json::Value,
    node_ids: &BTreeSet<String>,
) {
    let Some(edges_value) = workspace.get("spec_edges") else {
        return;
    };
    let Some(edges) = edges_value.as_array() else {
        push_issue(
            errors,
            "/workspace/spec_edges",
            "invalid_type",
            "Workspace spec_edges must be an array.",
        );
        return;
    };
    if edges.len() > MAX_WORKSPACE_SPEC_EDGES {
        push_issue(
            errors,
            "/workspace/spec_edges",
            "too_long",
            format!("Workspace spec_edges must be at most {MAX_WORKSPACE_SPEC_EDGES} items."),
        );
    }
    let mut edge_ids = BTreeSet::new();
    for (index, edge) in edges.iter().enumerate() {
        let base = format!("/workspace/spec_edges/{index}");
        if !edge.is_object() {
            push_issue(errors, base, "invalid_type", "Spec edge must be an object.");
            continue;
        }
        let before = errors.len();
        check_workspace_string(errors, edge, &base, "id", MAX_WORKSPACE_ID_CHARS, true);
        check_workspace_string(errors, edge, &base, "from", MAX_WORKSPACE_ID_CHARS, true);
        check_workspace_string(errors, edge, &base, "to", MAX_WORKSPACE_ID_CHARS, true);
        check_workspace_string(errors, edge, &base, "kind", 80, false);
        check_workspace_string(
            errors,
            edge,
            &base,
            "label",
            MAX_WORKSPACE_TITLE_CHARS,
            false,
        );
        if errors.len() != before {
            continue;
        }
        if let Some(id) = edge.get("id").and_then(serde_json::Value::as_str)
            && !edge_ids.insert(id.to_owned())
        {
            push_issue(
                errors,
                format!("{base}/id"),
                "duplicate",
                "Spec edge id must be unique.",
            );
        }
        for end in ["from", "to"] {
            if let Some(id) = edge.get(end).and_then(serde_json::Value::as_str)
                && !node_ids.contains(id)
            {
                push_issue(
                    errors,
                    format!("{base}/{end}"),
                    "invalid_reference",
                    "Referenced spec node does not exist.",
                );
            }
        }
    }
}

fn validate_workspace_v2(errors: &mut Vec<BriefError>, workspace: &serde_json::Value) {
    let has_v2 = workspace
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .is_some_and(|version| version >= 2)
        || ["spec_nodes", "spec_edges", "screens"]
            .iter()
            .any(|key| workspace.get(*key).is_some());
    if !has_v2 {
        return;
    }
    let screen_ids = validate_workspace_screens(errors, workspace);
    validate_workspace_nodes(errors, workspace, &screen_ids);
    if let Some(overview) = workspace.get("overview")
        && !overview.is_object()
    {
        push_issue(
            errors,
            "/workspace/overview",
            "invalid_type",
            "Workspace overview must be an object.",
        );
    }
}

/// Validates complete brief content, returning deterministic issues.
#[must_use]
pub fn validate_content(content: &BriefContent) -> Vec<BriefError> {
    let mut errors = Vec::new();
    validate_plain_text(&mut errors, "/title", &content.title, MAX_TITLE_CHARS, true);
    validate_plain_text(
        &mut errors,
        "/description",
        &content.description,
        MAX_DESCRIPTION_CHARS,
        false,
    );
    validate_sketches(&mut errors, &content.sketches);
    let sketch_ids: BTreeSet<&str> = content.sketches.iter().map(|s| s.id.as_str()).collect();
    validate_graph(&mut errors, &content.graph, &sketch_ids);
    if !content.workspace.is_object() {
        push_issue(
            &mut errors,
            "/workspace",
            "invalid_type",
            "Workspace must be a JSON object.",
        );
    } else if serde_json::to_vec(&content.workspace)
        .map_or(true, |bytes| bytes.len() > MAX_WORKSPACE_BYTES)
    {
        push_issue(
            &mut errors,
            "/workspace",
            "too_long",
            format!("Workspace must be at most {MAX_WORKSPACE_BYTES} bytes."),
        );
    } else {
        validate_workspace_v2(&mut errors, &content.workspace);
    }
    errors.sort_by(|left, right| {
        (left.path.as_str(), left.code, left.message.as_str()).cmp(&(
            right.path.as_str(),
            right.code,
            right.message.as_str(),
        ))
    });
    errors.dedup();
    errors
}

/// Normalizes a single acceptance criterion (trim, strip list markers, collapse whitespace).
#[must_use]
pub fn normalize_criterion(value: &str) -> String {
    let trimmed = value.trim();
    let without_marker = trimmed
        .strip_prefix("- [ ]")
        .or_else(|| trimmed.strip_prefix("- [x]"))
        .or_else(|| trimmed.strip_prefix("- [X]"))
        .or_else(|| trimmed.strip_prefix("- "))
        .or_else(|| trimmed.strip_prefix("* "))
        .unwrap_or(trimmed);
    let collapsed = without_marker
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    truncate_chars(&collapsed, MAX_ACCEPTANCE_ITEM_CHARS)
}

/// Normalizes, dedupes and caps acceptance criteria preserving order.
#[must_use]
pub fn normalize_acceptance_criteria(items: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for item in items {
        let normalized = normalize_criterion(item);
        if normalized.is_empty() {
            continue;
        }
        if seen.insert(normalized.to_ascii_lowercase()) {
            result.push(normalized);
            if result.len() >= MAX_ACCEPTANCE_ITEMS {
                break;
            }
        }
    }
    result
}

/// Extracts acceptance criteria from node-declared criteria plus markdown list lines in node text.
#[must_use]
pub fn extract_acceptance_criteria(node: &BriefNode) -> Vec<String> {
    let mut items = node.acceptance_criteria.clone();
    for line in node.text.lines() {
        let trimmed = line.trim_start();
        let is_list = trimmed.starts_with("- [ ]")
            || trimmed.starts_with("- [x]")
            || trimmed.starts_with("- [X]")
            || trimmed.starts_with("- ")
            || trimmed.starts_with("* ");
        if is_list {
            items.push(trimmed.to_owned());
        }
    }
    normalize_acceptance_criteria(&items)
}

/// Joins acceptance criteria into the plain-text task field (one bullet per line).
#[must_use]
pub fn acceptance_criteria_text(items: &[String]) -> String {
    normalize_acceptance_criteria(items)
        .into_iter()
        .map(|item| format!("- {item}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Clamps and trims brief content in place (server-side sanitization plus UI parity).
pub fn normalize_content(content: &mut BriefContent) {
    if content.workspace.is_null() {
        content.workspace = default_workspace_value();
    }
    content.title = truncate_chars(content.title.trim(), MAX_TITLE_CHARS);
    content.description = content
        .description
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if char_len(&content.description) > MAX_DESCRIPTION_CHARS {
        content.description = truncate_chars(&content.description, MAX_DESCRIPTION_CHARS);
    }
    content.description = content
        .description
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    for sketch in &mut content.sketches {
        sketch.title = truncate_chars(sketch.title.trim(), MAX_SKETCH_TITLE_CHARS);
        sketch.canvas_width = sketch.canvas_width.clamp(1, 10_000);
        sketch.canvas_height = sketch.canvas_height.clamp(1, 10_000);
        if sketch.shapes.len() > MAX_SHAPES_PER_SKETCH {
            sketch.shapes.truncate(MAX_SHAPES_PER_SKETCH);
        }
        for shape in &mut sketch.shapes {
            shape.label = truncate_chars(shape.label.trim(), MAX_SHAPE_LABEL_CHARS);
            shape.x = clamp_normalized(shape.x);
            shape.y = clamp_normalized(shape.y);
            match shape.kind {
                SketchShapeKind::Rectangle | SketchShapeKind::Ellipse => {
                    shape.width = clamp_normalized(shape.width);
                    shape.height = clamp_normalized(shape.height);
                    shape.width = shape.width.min(1.0 - shape.x);
                    shape.height = shape.height.min(1.0 - shape.y);
                    shape.to_x = None;
                    shape.to_y = None;
                }
                SketchShapeKind::Line | SketchShapeKind::Arrow => {
                    shape.width = 0.0;
                    shape.height = 0.0;
                    shape.to_x = Some(clamp_normalized(shape.to_x.unwrap_or(shape.x)));
                    shape.to_y = Some(clamp_normalized(shape.to_y.unwrap_or(shape.y)));
                }
                SketchShapeKind::Text => {
                    shape.width = clamp_normalized(shape.width).min(1.0 - shape.x);
                    shape.height = clamp_normalized(shape.height).min(1.0 - shape.y);
                    shape.to_x = None;
                    shape.to_y = None;
                }
            }
        }
    }
    if content.sketches.len() > MAX_SKETCHES {
        content.sketches.truncate(MAX_SKETCHES);
    }
    if content.graph.nodes.len() > MAX_NODES {
        content.graph.nodes.truncate(MAX_NODES);
    }
    if content.graph.edges.len() > MAX_EDGES {
        content.graph.edges.truncate(MAX_EDGES);
    }
    for node in &mut content.graph.nodes {
        node.title = truncate_chars(node.title.trim(), MAX_NODE_TITLE_CHARS);
        if char_len(&node.text) > MAX_NODE_TEXT_CHARS {
            node.text = truncate_chars(&node.text, MAX_NODE_TEXT_CHARS);
        }
        node.text = node.text.replace("\r\n", "\n").replace('\r', "\n");
        node.x = clamp_normalized(node.x);
        node.y = clamp_normalized(node.y);
        node.acceptance_criteria = normalize_acceptance_criteria(&node.acceptance_criteria);
        node.dependencies = normalize_id_list(&node.dependencies, MAX_DEPENDENCIES);
    }
    for edge in &mut content.graph.edges {
        edge.label = truncate_chars(edge.label.trim(), MAX_SHAPE_LABEL_CHARS);
    }
}

fn normalize_id_list(ids: &[String], max: usize) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for id in ids {
        let trimmed = id.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
            result.push(trimmed.to_owned());
            if result.len() >= max {
                break;
            }
        }
    }
    result
}

/// Kind of task draft produced by conversion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversionDraft {
    /// Source graph node id.
    pub node_id: String,
    /// Editable task title.
    pub title: String,
    /// Editable description.
    pub description: String,
    /// Task kind.
    pub kind: TaskKind,
    /// Priority (`-1_000_000..=1_000_000`).
    pub priority: i32,
    /// Optional role key.
    pub role_key: Option<String>,
    /// Normalized acceptance criteria.
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    /// Dependencies referencing other draft `node_id`s.
    #[serde(default)]
    pub dependency_node_ids: Vec<String>,
    /// Parent goal/task draft `node_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_node_id: Option<String>,
    /// True when this draft is a parent/goal task that may own children.
    #[serde(default)]
    pub is_goal: bool,
}

/// Default task kind for a converted node kind.
#[must_use]
pub const fn default_task_kind_for_node(kind: NodeKind) -> TaskKind {
    match kind {
        NodeKind::Sketch => TaskKind::VisualTask,
        NodeKind::Decision => TaskKind::Audit,
        _ => TaskKind::Implementation,
    }
}

/// Validates a selected node id list against a graph.
#[must_use]
pub fn validate_selection(graph: &BriefGraph, selected: &[String]) -> Vec<BriefError> {
    let mut errors = Vec::new();
    if selected.is_empty() {
        push_issue(
            &mut errors,
            "/node_ids",
            "required",
            "Select at least one node to convert.",
        );
    }
    if selected.len() > MAX_NODES {
        push_issue(
            &mut errors,
            "/node_ids",
            "too_many",
            format!("At most {MAX_NODES} nodes can be converted at once."),
        );
    }
    let ids: BTreeSet<&str> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
    let mut seen = BTreeSet::new();
    for (index, node_id) in selected.iter().enumerate() {
        if !seen.insert(node_id.as_str()) {
            push_issue(
                &mut errors,
                format!("/node_ids/{index}"),
                "duplicate_id",
                "Selected node ids must be unique.",
            );
        }
        if !ids.contains(node_id.as_str()) {
            push_issue(
                &mut errors,
                format!("/node_ids/{index}"),
                "invalid_reference",
                "Selected node does not exist in this brief revision.",
            );
        }
    }
    errors
}

/// Builds default conversion drafts for selected node ids (preview; never writes).
///
/// # Errors
///
/// Returns deterministic validation issues when the selection is empty, duplicated or references
/// unknown nodes.
pub fn preview_conversion(
    content: &BriefContent,
    selected: &[String],
    graph_extra: &BTreeMap<String, String>,
) -> Result<Vec<ConversionDraft>, Vec<BriefError>> {
    let errors = validate_selection(&content.graph, selected);
    if !errors.is_empty() {
        return Err(errors);
    }
    let selected_set: BTreeSet<&str> = selected.iter().map(String::as_str).collect();
    let node_map: BTreeMap<&str, &BriefNode> = content
        .graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    let mut drafts = Vec::new();
    for node_id in selected {
        let Some(node) = node_map.get(node_id.as_str()) else {
            continue;
        };
        let mut dependency_node_ids: Vec<String> = node
            .dependencies
            .iter()
            .filter(|dep| selected_set.contains(dep.as_str()))
            .cloned()
            .collect();
        for edge in &content.graph.edges {
            if edge.kind == EdgeKind::Dependency
                && edge.from == node.id
                && selected_set.contains(edge.to.as_str())
            {
                dependency_node_ids.push(edge.to.clone());
            }
        }
        dependency_node_ids = normalize_id_list(&dependency_node_ids, MAX_DEPENDENCIES);
        let parent_node_id = node
            .parent_node_id
            .as_ref()
            .filter(|parent| selected_set.contains(parent.as_str()))
            .cloned();
        let mut description = node.text.trim().to_owned();
        if let Some(extra) = graph_extra.get(&node.id)
            && !extra.trim().is_empty()
        {
            if !description.is_empty() {
                description.push_str("\n\n");
            }
            description.push_str(extra.trim());
        }
        if char_len(&description) > MAX_CONVERSION_DESCRIPTION_CHARS {
            description = truncate_chars(&description, MAX_CONVERSION_DESCRIPTION_CHARS);
        }
        drafts.push(ConversionDraft {
            node_id: node.id.clone(),
            title: truncate_chars(node.title.trim(), MAX_TITLE_CHARS),
            description,
            kind: default_task_kind_for_node(node.kind),
            priority: if node.kind == NodeKind::Goal { 10 } else { 0 },
            role_key: None,
            acceptance_criteria: extract_acceptance_criteria(node),
            dependency_node_ids,
            parent_node_id,
            is_goal: node.kind == NodeKind::Goal,
        });
    }
    Ok(drafts)
}

/// Validates editable conversion drafts (selection references, title/text bounds, dependency and
/// parent/child goal rules).
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn validate_conversion_drafts(drafts: &[ConversionDraft]) -> Vec<BriefError> {
    let mut errors = Vec::new();
    if drafts.is_empty() {
        push_issue(
            &mut errors,
            "/drafts",
            "required",
            "At least one conversion draft is required.",
        );
        return errors;
    }
    if drafts.len() > MAX_NODES {
        push_issue(
            &mut errors,
            "/drafts",
            "too_many",
            format!("At most {MAX_NODES} conversion drafts are allowed."),
        );
    }
    let all_ids: BTreeSet<&str> = drafts
        .iter()
        .filter(|draft| is_valid_brief_id(&draft.node_id))
        .map(|draft| draft.node_id.as_str())
        .collect();
    let mut reported_ids = BTreeSet::new();
    for (index, draft) in drafts.iter().enumerate() {
        let base = format!("/drafts/{index}");
        if !is_valid_brief_id(&draft.node_id) || !reported_ids.insert(draft.node_id.as_str()) {
            push_issue(
                &mut errors,
                format!("{base}/node_id"),
                "duplicate_id",
                "Draft node ids must be valid and unique.",
            );
        }
        validate_plain_text(
            &mut errors,
            &format!("{base}/title"),
            &draft.title,
            MAX_TITLE_CHARS,
            true,
        );
        validate_plain_text(
            &mut errors,
            &format!("{base}/description"),
            &draft.description,
            MAX_CONVERSION_DESCRIPTION_CHARS,
            false,
        );
        if draft.priority < -1_000_000 || draft.priority > 1_000_000 {
            push_issue(
                &mut errors,
                format!("{base}/priority"),
                "out_of_range",
                "Priority must be between -1000000 and 1000000.",
            );
        }
        if let Some(role_key) = draft.role_key.as_deref() {
            if char_len(role_key) > MAX_ROLE_KEY_CHARS {
                push_issue(
                    &mut errors,
                    format!("{base}/role_key"),
                    "too_long",
                    format!("Role key must be at most {MAX_ROLE_KEY_CHARS} characters."),
                );
            }
            if !role_key
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '-' | '_'))
            {
                push_issue(
                    &mut errors,
                    format!("{base}/role_key"),
                    "invalid_format",
                    "Role key must be lowercase letters, digits, '-' or '_'.",
                );
            }
        }
        if draft.acceptance_criteria.len() > MAX_ACCEPTANCE_ITEMS {
            push_issue(
                &mut errors,
                format!("{base}/acceptance_criteria"),
                "too_many",
                format!("At most {MAX_ACCEPTANCE_ITEMS} acceptance criteria are allowed."),
            );
        }
        for (criterion_index, criterion) in draft.acceptance_criteria.iter().enumerate() {
            let criterion_path = format!("{base}/acceptance_criteria/{criterion_index}");
            if criterion.trim().is_empty() {
                push_issue(
                    &mut errors,
                    &criterion_path,
                    "required",
                    "Acceptance criterion must not be empty.",
                );
            }
            if char_len(criterion) > MAX_ACCEPTANCE_ITEM_CHARS {
                push_issue(
                    &mut errors,
                    &criterion_path,
                    "too_long",
                    format!("Must be at most {MAX_ACCEPTANCE_ITEM_CHARS} characters."),
                );
            }
            if has_unsafe_markup(criterion) {
                push_issue(
                    &mut errors,
                    &criterion_path,
                    "unsafe_markup",
                    "Raw HTML/script markup is not allowed.",
                );
            }
        }
        if draft.dependency_node_ids.len() > MAX_DEPENDENCIES {
            push_issue(
                &mut errors,
                format!("{base}/dependency_node_ids"),
                "too_many",
                format!("At most {MAX_DEPENDENCIES} dependencies are allowed."),
            );
        }
        let mut seen_deps = BTreeSet::new();
        for (dep_index, dep) in draft.dependency_node_ids.iter().enumerate() {
            if dep == &draft.node_id {
                push_issue(
                    &mut errors,
                    format!("{base}/dependency_node_ids/{dep_index}"),
                    "cycle",
                    "A draft cannot depend on itself.",
                );
            } else if !seen_deps.insert(dep.as_str()) {
                push_issue(
                    &mut errors,
                    format!("{base}/dependency_node_ids/{dep_index}"),
                    "duplicate_id",
                    "Dependencies must be unique.",
                );
            } else if !all_ids.contains(dep.as_str()) {
                push_issue(
                    &mut errors,
                    format!("{base}/dependency_node_ids/{dep_index}"),
                    "invalid_reference",
                    "Dependency must reference another selected draft node.",
                );
            }
        }
    }
    let draft_map: BTreeMap<&str, &ConversionDraft> = drafts
        .iter()
        .map(|draft| (draft.node_id.as_str(), draft))
        .collect();
    let mut dependency_pairs = Vec::new();
    let mut parent_pairs = Vec::new();
    for (index, draft) in drafts.iter().enumerate() {
        let base = format!("/drafts/{index}");
        for dep in &draft.dependency_node_ids {
            if draft_map.contains_key(dep.as_str()) && dep != &draft.node_id {
                dependency_pairs.push((draft.node_id.clone(), dep.clone()));
            }
        }
        if let Some(parent) = draft.parent_node_id.as_deref() {
            if parent == draft.node_id {
                push_issue(
                    &mut errors,
                    format!("{base}/parent_node_id"),
                    "cycle",
                    "A draft cannot be its own parent.",
                );
            } else if let Some(parent_draft) = draft_map.get(parent) {
                if !parent_draft.is_goal {
                    push_issue(
                        &mut errors,
                        format!("{base}/parent_node_id"),
                        "invalid_reference",
                        "Parent draft must be marked as a goal.",
                    );
                }
                parent_pairs.push((draft.node_id.clone(), parent.to_owned()));
            } else {
                push_issue(
                    &mut errors,
                    format!("{base}/parent_node_id"),
                    "invalid_reference",
                    "Parent draft must reference another selected goal draft.",
                );
            }
        }
    }
    if !dependency_pairs.is_empty() && !acyclic(&dependency_pairs) {
        push_issue(
            &mut errors,
            "/drafts",
            "cycle",
            "Draft dependencies must be acyclic.",
        );
    }
    if !parent_pairs.is_empty() && !acyclic(&parent_pairs) {
        push_issue(
            &mut errors,
            "/drafts",
            "cycle",
            "Parent/child goal relations must be acyclic.",
        );
    }
    errors.sort_by(|left, right| {
        (left.path.as_str(), left.code, left.message.as_str()).cmp(&(
            right.path.as_str(),
            right.code,
            right.message.as_str(),
        ))
    });
    errors.dedup();
    errors
}

/// Normalizes editable drafts (trim, acceptance criteria dedupe, bounded strings).
#[must_use]
pub fn normalize_conversion_drafts(drafts: &[ConversionDraft]) -> Vec<ConversionDraft> {
    drafts
        .iter()
        .map(|draft| ConversionDraft {
            node_id: draft.node_id.trim().to_owned(),
            title: truncate_chars(draft.title.trim(), MAX_TITLE_CHARS),
            description: {
                let normalized = draft.description.replace("\r\n", "\n").replace('\r', "\n");
                truncate_chars(normalized.trim_end(), MAX_CONVERSION_DESCRIPTION_CHARS)
            },
            kind: draft.kind,
            priority: draft.priority.clamp(-1_000_000, 1_000_000),
            role_key: draft
                .role_key
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| truncate_chars(value, MAX_ROLE_KEY_CHARS)),
            acceptance_criteria: normalize_acceptance_criteria(&draft.acceptance_criteria),
            dependency_node_ids: normalize_id_list(&draft.dependency_node_ids, MAX_DEPENDENCIES),
            parent_node_id: draft
                .parent_node_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            is_goal: draft.is_goal,
        })
        .collect()
}

/// Validates an optional `Idempotency-Key` / request key (1..=200 printable characters).
///
/// # Errors
///
/// Returns a validation issue when the key is empty, too long or contains control characters.
pub fn validate_idempotency_key(value: &str) -> Result<(), BriefError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || char_len(trimmed) > MAX_IDEMPOTENCY_KEY_CHARS
        || trimmed.chars().any(char::is_control)
    {
        return Err(BriefError::new(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        ));
    }
    Ok(())
}

/// Deterministic link key for one brief node/revision conversion.
#[must_use]
pub fn conversion_link_key(brief_id: &str, revision: u64, node_id: &str) -> String {
    format!("brief:{brief_id}:rev:{revision}:node:{node_id}")
}

/// Deterministic request fingerprint used for idempotent conversion commits/audits.
#[must_use]
pub fn conversion_request_fingerprint(
    brief_id: &str,
    revision: u64,
    drafts: &[ConversionDraft],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(brief_id.as_bytes());
    hasher.update(b":");
    hasher.update(revision.to_string().as_bytes());
    for draft in drafts {
        hasher.update(b"|");
        hasher.update(draft.node_id.as_bytes());
        hasher.update(b":");
        hasher.update(draft.title.as_bytes());
        hasher.update(b":");
        hasher.update(draft.kind.as_str().as_bytes());
        hasher.update(b":");
        hasher.update(draft.priority.to_string().as_bytes());
        hasher.update(b":");
        hasher.update(draft.description.as_bytes());
        hasher.update(b":");
        hasher.update(draft.acceptance_criteria.join("\n").as_bytes());
        hasher.update(b":");
        hasher.update(draft.dependency_node_ids.join(",").as_bytes());
        hasher.update(b":");
        hasher.update(draft.parent_node_id.as_deref().unwrap_or("").as_bytes());
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    format!("sha256:{hex}")
}

#[cfg(test)]
#[allow(clippy::assert_is_empty)]
mod tests {
    use super::*;

    fn node(id: &str, kind: NodeKind) -> BriefNode {
        BriefNode {
            id: id.to_owned(),
            kind,
            title: format!("Node {id}"),
            text: String::new(),
            x: 0.5,
            y: 0.5,
            acceptance_criteria: Vec::new(),
            dependencies: Vec::new(),
            parent_node_id: None,
            sketch_id: None,
        }
    }

    fn edge(id: &str, from: &str, to: &str, kind: EdgeKind) -> BriefEdge {
        BriefEdge {
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            kind,
            label: String::new(),
        }
    }

    fn valid_content() -> BriefContent {
        let mut sketch_node = node("sk", NodeKind::Sketch);
        sketch_node.sketch_id = Some("sketch-1".to_owned());
        BriefContent {
            title: "Checkout brief".to_owned(),
            description: "## Goal\n- keep it plain".to_owned(),
            graph: BriefGraph {
                nodes: vec![
                    node("a", NodeKind::Task),
                    node("b", NodeKind::Goal),
                    sketch_node,
                ],
                edges: vec![edge("e1", "a", "b", EdgeKind::Flow)],
            },
            sketches: vec![BriefSketch {
                id: "sketch-1".to_owned(),
                title: "Proposal".to_owned(),
                canvas_width: 640,
                canvas_height: 480,
                shapes: vec![SketchShape {
                    id: "s1".to_owned(),
                    kind: SketchShapeKind::Rectangle,
                    x: 0.1,
                    y: 0.1,
                    width: 0.3,
                    height: 0.2,
                    to_x: None,
                    to_y: None,
                    label: "Button".to_owned(),
                }],
            }],
            workspace: default_workspace_value(),
        }
    }

    #[test]
    fn validates_valid_content_and_rejects_bad_kinds_ids_caps() {
        let content = valid_content();
        assert!(
            validate_content(&content).is_empty(),
            "{:?}",
            validate_content(&content)
        );
        let mut bad = content.clone();
        bad.graph.nodes.push(node("a", NodeKind::Note));
        assert!(
            validate_content(&bad)
                .iter()
                .any(|e| e.code() == "duplicate_id")
        );
        let mut bad = content.clone();
        bad.graph
            .edges
            .push(edge("e", "a", "missing", EdgeKind::Flow));
        assert!(
            validate_content(&bad)
                .iter()
                .any(|e| e.code() == "invalid_reference")
        );
        let mut bad = content.clone();
        bad.graph.nodes = (0..=MAX_NODES)
            .map(|i| node(&format!("n{i}"), NodeKind::Task))
            .collect();
        assert!(
            validate_content(&bad)
                .iter()
                .any(|e| e.code() == "too_many")
        );
        assert_eq!(
            NodeKind::parse("machine_graph"),
            Some(NodeKind::MachineGraph)
        );
        assert_eq!(EdgeKind::parse("transition"), Some(EdgeKind::Transition));
    }

    #[test]
    fn dependency_edges_and_node_dependencies_are_acyclic_but_flow_cycles_allowed() {
        let mut content = valid_content();
        content.graph.nodes = vec![
            node("a", NodeKind::Dependency),
            node("b", NodeKind::Dependency),
        ];
        content.graph.edges = vec![
            edge("e1", "a", "b", EdgeKind::Dependency),
            edge("e2", "b", "a", EdgeKind::Dependency),
        ];
        let errors = validate_content(&content);
        assert!(errors.iter().any(|e| e.code() == "cycle"));

        let mut flow = valid_content();
        flow.graph.nodes = vec![
            node("a", NodeKind::Flowchart),
            node("b", NodeKind::Flowchart),
        ];
        flow.graph.edges = vec![
            edge("e1", "a", "b", EdgeKind::Flow),
            edge("e2", "b", "a", EdgeKind::Flow),
        ];
        assert!(validate_content(&flow).is_empty());

        let mut machine = valid_content();
        machine.graph.nodes = vec![
            node("a", NodeKind::MachineGraph),
            node("b", NodeKind::MachineGraph),
        ];
        machine.graph.edges = vec![
            edge("e1", "a", "b", EdgeKind::Transition),
            edge("e2", "b", "a", EdgeKind::Transition),
        ];
        assert!(validate_content(&machine).is_empty());

        let mut node_deps = valid_content();
        node_deps.graph.edges.clear();
        node_deps.graph.nodes[0].dependencies = vec!["b".to_owned()];
        node_deps.graph.nodes[1].dependencies = vec!["a".to_owned()];
        assert!(
            validate_content(&node_deps)
                .iter()
                .any(|e| e.code() == "cycle")
        );
    }

    #[test]
    fn rejects_unsafe_markup_and_bad_sketch_coordinates_and_clamps() {
        let mut content = valid_content();
        content.description = "Hello <script>alert(1)</script>".to_owned();
        assert!(
            validate_content(&content)
                .iter()
                .any(|e| e.code() == "unsafe_markup")
        );
        content.description = "1 < 2 and 3 > 2".to_owned();
        assert!(validate_content(&content).is_empty());

        let mut bad_sketch = valid_content();
        bad_sketch.sketches[0].shapes[0].x = 0.9;
        bad_sketch.sketches[0].shapes[0].width = 0.5;
        assert!(
            validate_content(&bad_sketch)
                .iter()
                .any(|e| e.code() == "invalid_coordinate")
        );
        bad_sketch.sketches[0].shapes[0].x = f64::NAN;
        assert!(
            validate_content(&bad_sketch)
                .iter()
                .any(|e| e.code() == "invalid_coordinate")
        );

        let mut clamped = valid_content();
        clamped.title = format!("  {}  ", "x".repeat(300));
        clamped.sketches[0].shapes[0].x = 0.9;
        clamped.sketches[0].shapes[0].width = 0.5;
        clamped.graph.nodes[0].x = 5.0;
        clamped.description = "a\r\nb".to_owned();
        normalize_content(&mut clamped);
        assert_eq!(clamped.title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(clamped.description, "a\nb");
        assert_eq!(clamped.graph.nodes[0].x, 1.0);
        assert_eq!(clamped.sketches[0].shapes[0].x, 0.9);
        assert!((clamped.sketches[0].shapes[0].width - 0.1).abs() < 1e-9);
        assert!(validate_content(&clamped).is_empty());
    }

    #[test]
    fn bidi_markup_text_bounds_and_plain_labels() {
        let mut content = valid_content();
        content.graph.nodes[0].text = "x".repeat(MAX_NODE_TEXT_CHARS + 1);
        assert!(
            validate_content(&content)
                .iter()
                .any(|e| e.code() == "too_long")
        );
        content.graph.nodes[0].text = "javascript:alert(1)".to_owned();
        assert!(
            validate_content(&content)
                .iter()
                .any(|e| e.code() == "unsafe_markup")
        );
    }

    #[test]
    fn conversion_preview_selection_norms_acceptance_and_validates_goals() {
        let mut content = valid_content();
        content.graph.nodes = vec![
            {
                let mut goal = node("goal", NodeKind::Goal);
                goal.title = "Goal".to_owned();
                goal.text = "Goal text".to_owned();
                goal
            },
            {
                let mut task = node("task", NodeKind::Task);
                task.title = "Task".to_owned();
                task.text = "Do it\n- [ ] works\n- works\n- [x] Works".to_owned();
                task.dependencies = vec!["goal".to_owned()];
                task.parent_node_id = Some("goal".to_owned());
                task
            },
            node("ignored", NodeKind::Note),
        ];
        content.graph.edges = vec![edge("e1", "task", "goal", EdgeKind::Dependency)];
        let selected = vec!["task".to_owned(), "goal".to_owned()];
        let drafts = preview_conversion(&content, &selected, &BTreeMap::new()).expect("drafts");
        assert_eq!(drafts.len(), 2);
        let task = drafts.iter().find(|d| d.node_id == "task").unwrap();
        assert_eq!(task.acceptance_criteria, vec!["works"]);
        assert_eq!(task.dependency_node_ids, vec!["goal"]);
        assert_eq!(task.parent_node_id.as_deref(), Some("goal"));
        let goal = drafts.iter().find(|d| d.node_id == "goal").unwrap();
        assert!(goal.is_goal);
        assert!(validate_conversion_drafts(&drafts).is_empty());

        let missing = validate_selection(&content.graph, &["nope".to_owned()]);
        assert!(missing.iter().any(|e| e.code() == "invalid_reference"));
        assert!(
            validate_selection(&content.graph, &[])
                .iter()
                .any(|e| e.code() == "required")
        );

        let mut bad_parent = drafts.clone();
        bad_parent[0].parent_node_id = Some("task".to_owned());
        let errors = validate_conversion_drafts(&bad_parent);
        assert!(errors.iter().any(|e| e.code() == "cycle"));
        let mut non_goal_parent = drafts.clone();
        let task_index = non_goal_parent
            .iter()
            .position(|d| d.node_id == "task")
            .unwrap();
        let goal_index = non_goal_parent
            .iter()
            .position(|d| d.node_id == "goal")
            .unwrap();
        non_goal_parent[task_index].parent_node_id = Some("task".to_owned());
        non_goal_parent[goal_index].parent_node_id = Some("task".to_owned());
        assert!(
            validate_conversion_drafts(&non_goal_parent)
                .iter()
                .any(|e| e.code() == "cycle" || e.code() == "invalid_reference")
        );
    }

    #[test]
    fn idempotency_and_fingerprint_are_deterministic_and_bounded() {
        let drafts = vec![ConversionDraft {
            node_id: "task".to_owned(),
            title: "Task".to_owned(),
            description: "desc".to_owned(),
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: Some("programmer".to_owned()),
            acceptance_criteria: vec!["works".to_owned()],
            dependency_node_ids: vec![],
            parent_node_id: None,
            is_goal: false,
        }];
        let first = conversion_request_fingerprint("brief-1", 2, &drafts);
        let second = conversion_request_fingerprint("brief-1", 2, &drafts);
        assert_eq!(first, second);
        assert!(first.starts_with("sha256:"));
        assert_ne!(first, conversion_request_fingerprint("brief-1", 3, &drafts));
        assert_eq!(
            conversion_link_key("brief-1", 2, "task"),
            "brief:brief-1:rev:2:node:task"
        );
        assert!(validate_idempotency_key("key-1").is_ok());
        assert!(validate_idempotency_key("  ").is_err());
        assert!(validate_idempotency_key(&"k".repeat(201)).is_err());
    }

    #[test]
    fn workspace_v2_shape_validation_rejects_malformed_drafts() {
        let valid = BriefContent {
            title: "Brief".to_owned(),
            workspace: serde_json::json!({
                "schema_version": 2,
                "overview": { "summary": "Demo" },
                "screens": [{
                    "id": "screen-home",
                    "app_key": "public",
                    "route": "/",
                    "title": "Home",
                    "layout": "public_home",
                    "sections": [{ "id": "sec-1", "kind": "hero", "title": "Hero" }]
                }],
                "spec_nodes": [
                    { "id": "page-home", "kind": "page", "title": "Home", "screen_id": "screen-home" },
                    { "id": "act-search", "parent_id": "page-home", "kind": "action", "title": "Search", "screen_id": "screen-home" }
                ],
                "spec_edges": [
                    { "id": "edge-1", "from": "page-home", "to": "act-search", "kind": "triggers" }
                ]
            }),
            ..Default::default()
        };
        assert!(validate_content(&valid).is_empty());

        let bad_shapes = BriefContent {
            title: "Brief".to_owned(),
            workspace: serde_json::json!({
                "schema_version": 2,
                "screens": {},
                "spec_nodes": [null, { "id": "dup", "kind": "page", "title": "A", "screen_id": "missing" }, { "id": "dup", "kind": "page", "title": "B" }],
                "spec_edges": [{ "id": "e", "from": "dup", "to": "missing" }]
            }),
            ..Default::default()
        };
        let errors = validate_content(&bad_shapes);
        let paths: Vec<&str> = errors.iter().map(|error| error.path.as_str()).collect();
        assert!(paths.contains(&"/workspace/screens"), "{paths:?}");
        assert!(paths.contains(&"/workspace/spec_nodes/0"), "{paths:?}");
        assert!(
            paths.contains(&"/workspace/spec_nodes/1/screen_id"),
            "{paths:?}"
        );
        assert!(paths.contains(&"/workspace/spec_nodes/2/id"), "{paths:?}");
        assert!(paths.contains(&"/workspace/spec_edges/0/to"), "{paths:?}");
    }

    #[test]
    fn workspace_cap_boundary_accepts_exact_7_mib_and_rejects_one_byte_over() {
        let cap = MAX_WORKSPACE_BYTES;
        assert!(cap <= 7 * 1024 * 1024);
        assert!(cap < 8 * 1024 * 1024);
        let skeleton = serde_json::json!({ "schema_version": 2, "padding": "" });
        let overhead = serde_json::to_vec(&skeleton)
            .expect("serialize skeleton")
            .len();
        let pad = MAX_WORKSPACE_BYTES - overhead;
        let exact = BriefContent {
            title: "Boundary".to_owned(),
            workspace: serde_json::json!({ "schema_version": 2, "padding": "x".repeat(pad) }),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_vec(&exact.workspace)
                .expect("serialize exact workspace")
                .len(),
            MAX_WORKSPACE_BYTES
        );
        assert!(validate_content(&exact).is_empty());

        let over = BriefContent {
            title: "Boundary".to_owned(),
            workspace: serde_json::json!({ "schema_version": 2, "padding": "x".repeat(pad + 1) }),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_vec(&over.workspace)
                .expect("serialize oversized workspace")
                .len(),
            MAX_WORKSPACE_BYTES + 1
        );
        let errors = validate_content(&over);
        assert!(
            errors
                .iter()
                .any(|error| error.path == "/workspace" && error.code == "too_long"),
            "{errors:?}"
        );
    }
}
