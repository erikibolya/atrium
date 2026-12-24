//! Atrium Brief wire contracts: brief documents, graphs, sketches, revisions, optimistic updates
//! and conversion preview/commit DTOs (P8-01).
//!
//! Request DTOs are strict (`deny_unknown_fields`); response DTOs tolerate additive fields.
//! Event type names are additive open strings exported as constants so the committed schema
//! export stays stable until the orchestrator regenerates it.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use atrium_core::TaskKind as CoreTaskKind;
use atrium_core::brief as core_brief;

use crate::common::{CursorPage, weak_etag};
use crate::domain::TaskKind;
use crate::ids::{AccountId, ProjectId, TaskId};
use crate::tasks::TaskView;
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue};

/// Canonical brief schema version accepted by this build.
pub const BRIEF_SCHEMA_VERSION: u32 = core_brief::BRIEF_SCHEMA_VERSION;
/// Maximum nodes per brief.
pub const MAX_BRIEF_NODES: usize = core_brief::MAX_NODES;
/// Maximum edges per brief.
pub const MAX_BRIEF_EDGES: usize = core_brief::MAX_EDGES;
/// Maximum sketches per brief.
pub const MAX_BRIEF_SKETCHES: usize = core_brief::MAX_SKETCHES;
/// Maximum brief title characters.
pub const MAX_BRIEF_TITLE_CHARS: usize = core_brief::MAX_TITLE_CHARS;
/// Maximum brief description characters.
pub const MAX_BRIEF_DESCRIPTION_CHARS: usize = core_brief::MAX_DESCRIPTION_CHARS;
/// Maximum serialized workspace JSON bytes.
pub const MAX_BRIEF_WORKSPACE_BYTES: usize = core_brief::MAX_WORKSPACE_BYTES;
/// Maximum reference images per brief.
pub const MAX_BRIEF_IMAGES: usize = core_brief::MAX_BRIEF_IMAGES;
/// Maximum active regions per reference image.
pub const MAX_IMAGE_REGIONS: usize = core_brief::MAX_IMAGE_REGIONS;
/// Maximum reference image title characters.
pub const MAX_IMAGE_TITLE_CHARS: usize = core_brief::MAX_IMAGE_TITLE_CHARS;

/// Additive brief realtime event names (open event type strings).
pub mod brief_events {
    /// Brief created.
    pub const BRIEF_CREATED: &str = "brief.created";
    /// Brief content updated (new revision).
    pub const BRIEF_UPDATED: &str = "brief.updated";
    /// Primary or reference designation changed.
    pub const BRIEF_CLASSIFIED: &str = "brief.classified";
    /// Brief archived.
    pub const BRIEF_ARCHIVED: &str = "brief.archived";
    /// Selected nodes converted to tasks/goals.
    pub const BRIEF_CONVERTED: &str = "brief.converted";
    /// Brief submitted for review.
    pub const BRIEF_SUBMITTED: &str = "brief.submitted";
    /// Brief approved by a human.
    pub const BRIEF_APPROVED: &str = "brief.approved";
    /// Changes requested on a brief.
    pub const BRIEF_CHANGES_REQUESTED: &str = "brief.changes_requested";
    /// Brief revision restored.
    pub const BRIEF_REVISION_RESTORED: &str = "brief.revision_restored";
    /// Brief link added/removed.
    pub const BRIEF_LINK_CHANGED: &str = "brief.link_changed";
    /// Reference image imported into a brief.
    pub const BRIEF_IMAGE_IMPORTED: &str = "brief.image_imported";
    /// Reference image metadata/regions updated.
    pub const BRIEF_IMAGE_UPDATED: &str = "brief.image_updated";
}

/// Wire brief lifecycle status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BriefStatus {
    /// Editable draft.
    Draft,
    /// Submitted for human review.
    InReview,
    /// Human-approved immutable snapshot.
    Approved,
    /// Human requested changes; editable again.
    ChangesRequested,
}

impl BriefStatus {
    /// Every status in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Draft,
        Self::InReview,
        Self::Approved,
        Self::ChangesRequested,
    ];

    /// Stable `snake_case` wire name.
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

impl From<core_brief::BriefStatus> for BriefStatus {
    fn from(value: core_brief::BriefStatus) -> Self {
        match value {
            core_brief::BriefStatus::Draft => Self::Draft,
            core_brief::BriefStatus::InReview => Self::InReview,
            core_brief::BriefStatus::Approved => Self::Approved,
            core_brief::BriefStatus::ChangesRequested => Self::ChangesRequested,
        }
    }
}

impl From<BriefStatus> for core_brief::BriefStatus {
    fn from(value: BriefStatus) -> Self {
        match value {
            BriefStatus::Draft => Self::Draft,
            BriefStatus::InReview => Self::InReview,
            BriefStatus::Approved => Self::Approved,
            BriefStatus::ChangesRequested => Self::ChangesRequested,
        }
    }
}

impl fmt::Display for BriefStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Wire node kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BriefNodeKind {
    /// Flowchart step.
    Flowchart,
    /// Dependency graph item.
    Dependency,
    /// Machine graph state.
    MachineGraph,
    /// Task proposal.
    Task,
    /// Goal proposal (parent task).
    Goal,
    /// Note.
    Note,
    /// Decision record.
    Decision,
    /// Design proposal sketch.
    Sketch,
}

impl BriefNodeKind {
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

    /// Stable `snake_case` wire name.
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

    /// Parses a wire name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
    }
}

impl From<core_brief::NodeKind> for BriefNodeKind {
    fn from(value: core_brief::NodeKind) -> Self {
        match value {
            core_brief::NodeKind::Flowchart => Self::Flowchart,
            core_brief::NodeKind::Dependency => Self::Dependency,
            core_brief::NodeKind::MachineGraph => Self::MachineGraph,
            core_brief::NodeKind::Task => Self::Task,
            core_brief::NodeKind::Goal => Self::Goal,
            core_brief::NodeKind::Note => Self::Note,
            core_brief::NodeKind::Decision => Self::Decision,
            core_brief::NodeKind::Sketch => Self::Sketch,
        }
    }
}

impl From<BriefNodeKind> for core_brief::NodeKind {
    fn from(value: BriefNodeKind) -> Self {
        match value {
            BriefNodeKind::Flowchart => Self::Flowchart,
            BriefNodeKind::Dependency => Self::Dependency,
            BriefNodeKind::MachineGraph => Self::MachineGraph,
            BriefNodeKind::Task => Self::Task,
            BriefNodeKind::Goal => Self::Goal,
            BriefNodeKind::Note => Self::Note,
            BriefNodeKind::Decision => Self::Decision,
            BriefNodeKind::Sketch => Self::Sketch,
        }
    }
}

/// Wire edge kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BriefEdgeKind {
    /// Flow transition (cycles allowed).
    Flow,
    /// Dependency edge (acyclic).
    Dependency,
    /// Machine transition (cycles allowed).
    Transition,
}

impl BriefEdgeKind {
    /// Every edge kind in declaration order.
    pub const ALL: &'static [Self] = &[Self::Flow, Self::Dependency, Self::Transition];

    /// Stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flow => "flow",
            Self::Dependency => "dependency",
            Self::Transition => "transition",
        }
    }

    /// Parses a wire name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
    }
}

impl From<core_brief::EdgeKind> for BriefEdgeKind {
    fn from(value: core_brief::EdgeKind) -> Self {
        match value {
            core_brief::EdgeKind::Flow => Self::Flow,
            core_brief::EdgeKind::Dependency => Self::Dependency,
            core_brief::EdgeKind::Transition => Self::Transition,
        }
    }
}

impl From<BriefEdgeKind> for core_brief::EdgeKind {
    fn from(value: BriefEdgeKind) -> Self {
        match value {
            BriefEdgeKind::Flow => Self::Flow,
            BriefEdgeKind::Dependency => Self::Dependency,
            BriefEdgeKind::Transition => Self::Transition,
        }
    }
}

/// Wire sketch shape kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SketchShapeKind {
    /// Rectangle bounding box.
    Rectangle,
    /// Ellipse bounding box.
    Ellipse,
    /// Line.
    Line,
    /// Arrow.
    Arrow,
    /// Plain text label.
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

    /// Stable `snake_case` wire name.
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

    /// Parses a wire name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
    }
}

impl From<core_brief::SketchShapeKind> for SketchShapeKind {
    fn from(value: core_brief::SketchShapeKind) -> Self {
        match value {
            core_brief::SketchShapeKind::Rectangle => Self::Rectangle,
            core_brief::SketchShapeKind::Ellipse => Self::Ellipse,
            core_brief::SketchShapeKind::Line => Self::Line,
            core_brief::SketchShapeKind::Arrow => Self::Arrow,
            core_brief::SketchShapeKind::Text => Self::Text,
        }
    }
}

impl From<SketchShapeKind> for core_brief::SketchShapeKind {
    fn from(value: SketchShapeKind) -> Self {
        match value {
            SketchShapeKind::Rectangle => Self::Rectangle,
            SketchShapeKind::Ellipse => Self::Ellipse,
            SketchShapeKind::Line => Self::Line,
            SketchShapeKind::Arrow => Self::Arrow,
            SketchShapeKind::Text => Self::Text,
        }
    }
}

/// One bounded sketch shape (normalized coordinates, plain label).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SketchShapeView {
    /// Shape id unique within the sketch.
    pub id: String,
    /// Shape kind.
    pub kind: SketchShapeKind,
    /// Normalized x in `[0,1]`.
    pub x: f64,
    /// Normalized y in `[0,1]`.
    pub y: f64,
    /// Normalized width.
    #[serde(default)]
    pub width: f64,
    /// Normalized height.
    #[serde(default)]
    pub height: f64,
    /// Arrow/line end x.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_x: Option<f64>,
    /// Arrow/line end y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_y: Option<f64>,
    /// Plain text label.
    #[serde(default)]
    pub label: String,
}

impl From<core_brief::SketchShape> for SketchShapeView {
    fn from(value: core_brief::SketchShape) -> Self {
        Self {
            id: value.id,
            kind: value.kind.into(),
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
            to_x: value.to_x,
            to_y: value.to_y,
            label: value.label,
        }
    }
}

impl From<SketchShapeView> for core_brief::SketchShape {
    fn from(value: SketchShapeView) -> Self {
        Self {
            id: value.id,
            kind: value.kind.into(),
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
            to_x: value.to_x,
            to_y: value.to_y,
            label: value.label,
        }
    }
}

/// Bounded sketch view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefSketchView {
    /// Sketch id.
    pub id: String,
    /// Sketch title.
    pub title: String,
    /// Logical canvas width.
    pub canvas_width: u32,
    /// Logical canvas height.
    pub canvas_height: u32,
    /// Shapes.
    #[serde(default)]
    pub shapes: Vec<SketchShapeView>,
}

impl From<core_brief::BriefSketch> for BriefSketchView {
    fn from(value: core_brief::BriefSketch) -> Self {
        Self {
            id: value.id,
            title: value.title,
            canvas_width: value.canvas_width,
            canvas_height: value.canvas_height,
            shapes: value.shapes.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<BriefSketchView> for core_brief::BriefSketch {
    fn from(value: BriefSketchView) -> Self {
        Self {
            id: value.id,
            title: value.title,
            canvas_width: value.canvas_width,
            canvas_height: value.canvas_height,
            shapes: value.shapes.into_iter().map(Into::into).collect(),
        }
    }
}

/// One graph node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefNodeView {
    /// Local node id.
    pub id: String,
    /// Node kind.
    pub kind: BriefNodeKind,
    /// Title.
    pub title: String,
    /// Markdown/plain text.
    #[serde(default)]
    pub text: String,
    /// Normalized x in `[0,1]`.
    pub x: f64,
    /// Normalized y in `[0,1]`.
    pub y: f64,
    /// Acceptance criteria.
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    /// Dependency node ids.
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Optional parent node id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_node_id: Option<String>,
    /// Optional sketch id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch_id: Option<String>,
}

impl From<core_brief::BriefNode> for BriefNodeView {
    fn from(value: core_brief::BriefNode) -> Self {
        Self {
            id: value.id,
            kind: value.kind.into(),
            title: value.title,
            text: value.text,
            x: value.x,
            y: value.y,
            acceptance_criteria: value.acceptance_criteria,
            dependencies: value.dependencies,
            parent_node_id: value.parent_node_id,
            sketch_id: value.sketch_id,
        }
    }
}

impl From<BriefNodeView> for core_brief::BriefNode {
    fn from(value: BriefNodeView) -> Self {
        Self {
            id: value.id,
            kind: value.kind.into(),
            title: value.title,
            text: value.text,
            x: value.x,
            y: value.y,
            acceptance_criteria: value.acceptance_criteria,
            dependencies: value.dependencies,
            parent_node_id: value.parent_node_id,
            sketch_id: value.sketch_id,
        }
    }
}

/// One graph edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefEdgeView {
    /// Local edge id.
    pub id: String,
    /// Source node id.
    pub from: String,
    /// Target node id.
    pub to: String,
    /// Edge kind.
    pub kind: BriefEdgeKind,
    /// Plain label.
    #[serde(default)]
    pub label: String,
}

impl From<core_brief::BriefEdge> for BriefEdgeView {
    fn from(value: core_brief::BriefEdge) -> Self {
        Self {
            id: value.id,
            from: value.from,
            to: value.to,
            kind: value.kind.into(),
            label: value.label,
        }
    }
}

impl From<BriefEdgeView> for core_brief::BriefEdge {
    fn from(value: BriefEdgeView) -> Self {
        Self {
            id: value.id,
            from: value.from,
            to: value.to,
            kind: value.kind.into(),
            label: value.label,
        }
    }
}

/// Graph view.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefGraphView {
    /// Nodes.
    #[serde(default)]
    pub nodes: Vec<BriefNodeView>,
    /// Edges.
    #[serde(default)]
    pub edges: Vec<BriefEdgeView>,
}

impl From<core_brief::BriefGraph> for BriefGraphView {
    fn from(value: core_brief::BriefGraph) -> Self {
        Self {
            nodes: value.nodes.into_iter().map(Into::into).collect(),
            edges: value.edges.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<BriefGraphView> for core_brief::BriefGraph {
    fn from(value: BriefGraphView) -> Self {
        Self {
            nodes: value.nodes.into_iter().map(Into::into).collect(),
            edges: value.edges.into_iter().map(Into::into).collect(),
        }
    }
}

/// Empty workspace JSON object used by legacy briefs.
#[must_use]
pub fn empty_brief_workspace() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

/// Editable brief content shared by create/update requests and revision snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefContentView {
    /// Brief title.
    pub title: String,
    /// Markdown/plain description.
    #[serde(default)]
    pub description: String,
    /// Graph.
    #[serde(default)]
    pub graph: BriefGraphView,
    /// Sketches.
    #[serde(default)]
    pub sketches: Vec<BriefSketchView>,
    /// Brief workspace JSON document (overview, steps, diagrams, data model, prototype, plan).
    #[serde(default = "empty_brief_workspace")]
    pub workspace: serde_json::Value,
}

impl Default for BriefContentView {
    fn default() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            graph: BriefGraphView::default(),
            sketches: Vec::new(),
            workspace: empty_brief_workspace(),
        }
    }
}

impl From<core_brief::BriefContent> for BriefContentView {
    fn from(value: core_brief::BriefContent) -> Self {
        Self {
            title: value.title,
            description: value.description,
            graph: value.graph.into(),
            sketches: value.sketches.into_iter().map(Into::into).collect(),
            workspace: value.workspace,
        }
    }
}

impl From<BriefContentView> for core_brief::BriefContent {
    fn from(value: BriefContentView) -> Self {
        Self {
            title: value.title,
            description: value.description,
            graph: value.graph.into(),
            sketches: value.sketches.into_iter().map(Into::into).collect(),
            workspace: value.workspace,
        }
    }
}

impl Validate for BriefContentView {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let core: core_brief::BriefContent = self.clone().into();
        core_brief::validate_content(&core)
            .into_iter()
            .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
            .collect()
    }
}

/// Active document metadata; no graph, sketches, description or workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BriefIndexItem {
    /// Brief UUID.
    pub id: String,
    /// Brief title.
    pub title: String,
    /// Current lifecycle status.
    pub status: BriefStatus,
    /// Current optimistic revision.
    pub revision: u64,
    /// Last change.
    pub updated_at: Timestamp,
    /// Workspace application identifier, if present and bounded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_scope: Option<String>,
    /// Workspace contains a journey node.
    pub has_journeys: bool,
    /// Project's primary document.
    pub is_primary: bool,
    /// Locked reference document.
    pub is_reference: bool,
}

/// Cursor page of active brief metadata.
pub type BriefIndexPage = CursorPage<BriefIndexItem>;

/// Replaces the two mutually exclusive project designations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClassifyBriefRequest {
    /// Make this the project's sole primary document.
    pub is_primary: bool,
    /// Lock this document against ordinary mutations.
    pub is_reference: bool,
    /// Required optimistic concurrency check.
    pub expected_revision: u64,
}

/// Active region view on a reference image with normalized and original-pixel geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BriefImageRegionView {
    /// Server-assigned region id.
    pub id: String,
    /// Plain label.
    pub label: String,
    /// Plain note.
    pub note: String,
    /// Whether the region is active/highlighted.
    pub active: bool,
    /// Optional plain HTML selector for comparison with an HTML rendering.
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
    /// Left offset in original image pixels.
    pub pixel_x: u32,
    /// Top offset in original image pixels.
    pub pixel_y: u32,
    /// Width in original image pixels.
    pub pixel_width: u32,
    /// Height in original image pixels.
    pub pixel_height: u32,
}

/// Input region accepted when creating/updating reference image regions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefImageRegionInput {
    /// Plain label.
    #[serde(default)]
    pub label: String,
    /// Plain note.
    #[serde(default)]
    pub note: String,
    /// Whether the region is active/highlighted (defaults to true).
    #[serde(default = "default_region_active")]
    pub active: bool,
    /// Optional plain HTML selector for comparison with an HTML rendering.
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

impl From<BriefImageRegionInput> for core_brief::BriefImageRegion {
    fn from(value: BriefImageRegionInput) -> Self {
        Self {
            label: value.label,
            note: value.note,
            active: value.active,
            html_selector: value.html_selector,
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
        }
    }
}

impl BriefImageRegionView {
    /// Builds a wire region view mapped onto the image's original pixel dimensions.
    #[must_use]
    pub fn from_core(
        id: String,
        value: &core_brief::BriefImageRegion,
        image_width: u32,
        image_height: u32,
    ) -> Self {
        let rect = value.pixel_rect(image_width, image_height);
        Self {
            id,
            label: value.label.clone(),
            note: value.note.clone(),
            active: value.active,
            html_selector: value.html_selector.clone(),
            x: value.x,
            y: value.y,
            width: value.width,
            height: value.height,
            pixel_x: rect.x,
            pixel_y: rect.y,
            pixel_width: rect.width,
            pixel_height: rect.height,
        }
    }
}

/// Reference image metadata view (never carries binary bytes, storage keys or tokens).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BriefImageView {
    /// Image attachment id.
    pub id: String,
    /// Owning brief.
    pub brief_id: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Artifact metadata id holding the private original.
    pub artifact_id: String,
    /// Original artifact content hash (`sha256:<hex>`).
    pub sha256: String,
    /// Safe display filename.
    pub filename: String,
    /// Original MIME type.
    pub mime: String,
    /// Original byte size.
    pub size_bytes: u64,
    /// Original image width in pixels.
    pub width: u32,
    /// Original image height in pixels.
    pub height: u32,
    /// Optional display title.
    pub title: String,
    /// True when the original artifact is active and its blob verifies.
    pub available: bool,
    /// Typed unavailable reason when `available` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    /// True when a preview artifact is active and its blob verifies.
    pub preview_available: bool,
    /// Access-checked content URL for on-demand loading of only the selected image.
    pub content_url: String,
    /// Access-checked preview URL kept for degraded/fallback display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    /// Active regions mapped to original image pixels.
    #[serde(default)]
    pub regions: Vec<BriefImageRegionView>,
    /// Optimistic revision of image metadata/regions.
    pub revision: u64,
    /// Importing account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Import timestamp.
    pub created_at: Timestamp,
    /// Last metadata/region update timestamp.
    pub updated_at: Timestamp,
}

/// Import response for a brief reference image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BriefImageImportResponse {
    /// Persisted image metadata view.
    pub image: BriefImageView,
    /// True when the same synthesized/content hash was already attached (no duplicate rows).
    pub deduplicated: bool,
}

/// `PATCH /api/v1/projects/{project_id}/briefs/{brief_id}/images/{image_id}` request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateBriefImageRequest {
    /// New optional display title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Replacement active region list (when present, replaces all regions atomically).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<Vec<BriefImageRegionInput>>,
    /// Expected current image revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateBriefImageRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.title.is_none() && self.regions.is_none() {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one mutable field must be provided.",
            ));
        }
        if let Some(title) = self.title.as_deref() {
            for error in core_brief::validate_image_title(title) {
                issues.push(ValidationIssue::body(
                    error.path(),
                    error.code(),
                    error.message(),
                ));
            }
        }
        if let Some(regions) = &self.regions {
            let core_regions: Vec<core_brief::BriefImageRegion> = regions
                .iter()
                .cloned()
                .map(core_brief::BriefImageRegion::from)
                .collect();
            for error in core_brief::validate_image_regions(&core_regions) {
                issues.push(ValidationIssue::body(
                    error.path(),
                    error.code(),
                    error.message(),
                ));
            }
        }
        issues
    }
}

/// Brief document read model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BriefDocumentView {
    /// Project's primary document.
    #[serde(default)]
    pub is_primary: bool,
    /// Locked reference document.
    #[serde(default)]
    pub is_reference: bool,
    /// Brief id (`UUIDv7` string).
    pub id: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Title.
    pub title: String,
    /// Markdown/plain description.
    pub description: String,
    /// Schema version.
    pub schema_version: u32,
    /// Current revision (optimistic concurrency).
    pub revision: u64,
    /// Current lifecycle status.
    pub status: BriefStatus,
    /// Graph.
    pub graph: BriefGraphView,
    /// Sketches.
    #[serde(default)]
    pub sketches: Vec<BriefSketchView>,
    /// Brief workspace JSON document.
    #[serde(default = "empty_brief_workspace")]
    pub workspace: serde_json::Value,
    /// Creating account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Last updating account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<AccountId>,
    /// Creating timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Last human-approved revision (immutable snapshot).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_revision: Option<u64>,
    /// Approving account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<AccountId>,
    /// Approval timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<Timestamp>,
    /// Soft-archive timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<Timestamp>,
}

/// Weak `ETag` helper for a brief revision.
#[must_use]
pub fn brief_etag(revision: u64) -> String {
    weak_etag(revision)
}

/// `POST /api/v1/projects/{project_id}/briefs` request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBriefRequest {
    /// Title.
    pub title: String,
    /// Markdown/plain description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<BriefGraphView>,
    /// Sketches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketches: Vec<BriefSketchView>,
    /// Optional workspace JSON document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<serde_json::Value>,
}

impl CreateBriefRequest {
    /// Converts into the editable content shape.
    #[must_use]
    pub fn into_content(self) -> BriefContentView {
        BriefContentView {
            title: self.title,
            description: self.description.unwrap_or_default(),
            graph: self.graph.unwrap_or_default(),
            sketches: self.sketches,
            workspace: self.workspace.unwrap_or_else(empty_brief_workspace),
        }
    }
}

impl Validate for CreateBriefRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        self.clone().into_content().validation_issues()
    }
}

/// `PATCH /api/v1/projects/{project_id}/briefs/{brief_id}` request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateBriefRequest {
    /// New title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// New description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// New graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<BriefGraphView>,
    /// New sketches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketches: Option<Vec<BriefSketchView>>,
    /// New workspace JSON document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<serde_json::Value>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateBriefRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let has_mutation = self.title.is_some()
            || self.description.is_some()
            || self.graph.is_some()
            || self.sketches.is_some()
            || self.workspace.is_some();
        if !has_mutation {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one mutable field must be provided.",
            ));
        }
        if let Some(title) = self.title.as_deref() {
            if title.trim().is_empty() {
                issues.push(ValidationIssue::body(
                    "/title",
                    "required",
                    "Must not be empty.",
                ));
            }
            if title.chars().count() > MAX_BRIEF_TITLE_CHARS {
                issues.push(ValidationIssue::body(
                    "/title",
                    "too_long",
                    format!("Must be at most {MAX_BRIEF_TITLE_CHARS} characters."),
                ));
            }
        }
        if let Some(description) = self.description.as_deref() {
            if description.chars().count() > MAX_BRIEF_DESCRIPTION_CHARS {
                issues.push(ValidationIssue::body(
                    "/description",
                    "too_long",
                    format!("Must be at most {MAX_BRIEF_DESCRIPTION_CHARS} characters."),
                ));
            }
            if core_brief::has_unsafe_markup(description) {
                issues.push(ValidationIssue::body(
                    "/description",
                    "unsafe_markup",
                    "Raw HTML/script markup is not allowed; use plain text or markdown.",
                ));
            }
        }
        if let Some(graph) = &self.graph {
            let probe = BriefContentView {
                title: "probe".to_owned(),
                description: String::new(),
                graph: graph.clone(),
                sketches: self.sketches.clone().unwrap_or_default(),
                workspace: empty_brief_workspace(),
            };
            for issue in probe.validation_issues() {
                if issue.path.starts_with("/graph") {
                    issues.push(issue);
                }
            }
        }
        if let Some(sketches) = &self.sketches {
            let probe = BriefContentView {
                title: "probe".to_owned(),
                description: String::new(),
                graph: self.graph.clone().unwrap_or_default(),
                sketches: sketches.clone(),
                workspace: empty_brief_workspace(),
            };
            for issue in probe.validation_issues() {
                if issue.path.starts_with("/sketches") {
                    issues.push(issue);
                }
            }
        }
        if let Some(workspace) = &self.workspace {
            let probe = BriefContentView {
                title: "probe".to_owned(),
                description: String::new(),
                graph: BriefGraphView::default(),
                sketches: Vec::new(),
                workspace: workspace.clone(),
            };
            for issue in probe.validation_issues() {
                if issue.path.starts_with("/workspace") {
                    issues.push(issue);
                }
            }
        }
        issues
    }
}

/// `POST .../briefs/{brief_id}/archive` request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchiveBriefRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

/// Brief list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional status filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<BriefStatus>,
    /// Optional text query (max 200 chars).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    /// Include archived briefs (`true`) or exclude them (default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_archived: Option<bool>,
}

/// Cursor page of briefs.
pub type BriefPage = CursorPage<BriefDocumentView>;

/// Immutable brief revision snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BriefRevisionView {
    /// Brief id.
    pub brief_id: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Revision number.
    pub revision: u64,
    /// Schema version.
    pub schema_version: u32,
    /// Status captured in the snapshot.
    pub status: BriefStatus,
    /// Content snapshot.
    pub content: BriefContentView,
    /// Actor that created the revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Cursor page of brief revisions.
pub type BriefRevisionPage = CursorPage<BriefRevisionView>;

/// `POST .../briefs/{brief_id}/revisions/{revision}/restore` request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RestoreBriefRevisionRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

/// Conversion preview request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConversionPreviewRequest {
    /// Selected graph node ids.
    pub node_ids: Vec<String>,
}

/// One editable conversion draft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConversionDraftView {
    /// Source node id.
    pub node_id: String,
    /// Task title.
    pub title: String,
    /// Task description.
    #[serde(default)]
    pub description: String,
    /// Task kind.
    pub kind: TaskKind,
    /// Priority.
    #[serde(default)]
    pub priority: i32,
    /// Optional role key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Acceptance criteria.
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    /// Dependencies referencing other draft node ids.
    #[serde(default)]
    pub dependency_node_ids: Vec<String>,
    /// Optional parent goal draft node id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_node_id: Option<String>,
    /// Marked as goal parent task.
    #[serde(default)]
    pub is_goal: bool,
}

impl From<core_brief::ConversionDraft> for ConversionDraftView {
    fn from(value: core_brief::ConversionDraft) -> Self {
        Self {
            node_id: value.node_id,
            title: value.title,
            description: value.description,
            kind: TaskKind::from(value.kind),
            priority: value.priority,
            role_key: value.role_key,
            acceptance_criteria: value.acceptance_criteria,
            dependency_node_ids: value.dependency_node_ids,
            parent_node_id: value.parent_node_id,
            is_goal: value.is_goal,
        }
    }
}

impl From<ConversionDraftView> for core_brief::ConversionDraft {
    fn from(value: ConversionDraftView) -> Self {
        Self {
            node_id: value.node_id,
            title: value.title,
            description: value.description,
            kind: CoreTaskKind::from(value.kind),
            priority: value.priority,
            role_key: value.role_key,
            acceptance_criteria: value.acceptance_criteria,
            dependency_node_ids: value.dependency_node_ids,
            parent_node_id: value.parent_node_id,
            is_goal: value.is_goal,
        }
    }
}

impl Validate for ConversionDraftView {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let drafts = core_brief::normalize_conversion_drafts(&[self.clone().into()]);
        core_brief::validate_conversion_drafts(&drafts)
            .into_iter()
            .map(|error| {
                let path = error
                    .path()
                    .strip_prefix("/drafts/0")
                    .unwrap_or(error.path())
                    .to_owned();
                ValidationIssue::body(path, error.code(), error.message())
            })
            .filter(|issue| {
                // Single-draft validation intentionally rejects cross-draft references elsewhere.
                issue.code != "invalid_reference" || !issue.path.contains("dependency")
            })
            .collect()
    }
}

/// Conversion preview response (no writes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ConversionPreviewResponse {
    /// Brief id.
    pub brief_id: String,
    /// Brief revision previewed.
    pub revision: u64,
    /// Editable drafts.
    pub drafts: Vec<ConversionDraftView>,
}

/// Conversion commit request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConversionCommitRequest {
    /// Editable drafts (may be edited from the preview).
    pub drafts: Vec<ConversionDraftView>,
    /// Expected brief revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for ConversionCommitRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        if self.drafts.len() > MAX_BRIEF_NODES {
            return vec![ValidationIssue::body(
                "/drafts",
                "too_many",
                format!("At most {MAX_BRIEF_NODES} conversion drafts are allowed."),
            )];
        }
        let mut issues = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (index, draft) in self.drafts.iter().enumerate() {
            if !seen.insert(draft.node_id.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/drafts/{index}/node_id"),
                    "duplicate_id",
                    "Draft node ids must be valid and unique.",
                ));
            }
            let core_draft = core_brief::ConversionDraft::from(draft.clone());
            for issue in core_brief::validate_conversion_drafts(std::slice::from_ref(&core_draft)) {
                // Cross-draft references are validated below with full context.
                if issue.code() == "invalid_reference"
                    && (issue.path().contains("dependency") || issue.path().contains("parent"))
                {
                    continue;
                }
                let path = if issue.path().starts_with("/drafts/") {
                    error_path_for_index(index, issue.path())
                } else {
                    issue.path().to_owned()
                };
                issues.push(ValidationIssue::body(path, issue.code(), issue.message()));
            }
        }
        if issues.is_empty() {
            let drafts: Vec<core_brief::ConversionDraft> =
                self.drafts.iter().cloned().map(Into::into).collect();
            let drafts = core_brief::normalize_conversion_drafts(&drafts);
            for issue in core_brief::validate_conversion_drafts(&drafts) {
                issues.push(ValidationIssue::body(
                    issue.path(),
                    issue.code(),
                    issue.message(),
                ));
            }
        }
        issues
    }
}

fn error_path_for_index(index: usize, path: &str) -> String {
    let rest = path.strip_prefix("/drafts/0").unwrap_or(path);
    let base = format!("/drafts/{index}");
    if rest.is_empty() {
        base
    } else {
        format!("{base}{rest}")
    }
}

/// Link from a converted brief node/revision to a task/goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BriefNodeLinkView {
    /// Link id.
    pub id: String,
    /// Brief id.
    pub brief_id: String,
    /// Source revision.
    pub revision: u64,
    /// Source node id.
    pub node_id: String,
    /// Created task id.
    pub task_id: TaskId,
    /// Parent goal task id when the draft has a parent draft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<TaskId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Conversion commit response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ConversionCommitResponse {
    /// Brief id.
    pub brief_id: String,
    /// Brief revision converted.
    pub revision: u64,
    /// Persisted node links (idempotent by brief+revision+node).
    pub links: Vec<BriefNodeLinkView>,
    /// Created or existing tasks (Backlog; never auto-queued).
    pub tasks: Vec<TaskView>,
    /// True when every requested link already existed.
    pub replayed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_names_are_additive_dotted_strings() {
        for name in [
            brief_events::BRIEF_CREATED,
            brief_events::BRIEF_UPDATED,
            brief_events::BRIEF_ARCHIVED,
            brief_events::BRIEF_CONVERTED,
        ] {
            assert!(name.starts_with("brief."));
            assert!(crate::events::EventType::parse(name).is_ok());
        }
        assert_eq!(brief_events::BRIEF_CREATED, "brief.created");
    }

    #[test]
    fn content_validation_delegates_to_core_and_rejects_unknown_fields() {
        let content = BriefContentView {
            title: "Brief".to_owned(),
            description: "Plain".to_owned(),
            graph: BriefGraphView {
                nodes: vec![BriefNodeView {
                    id: "a".to_owned(),
                    kind: BriefNodeKind::Task,
                    title: "Task".to_owned(),
                    text: String::new(),
                    x: 0.2,
                    y: 0.3,
                    acceptance_criteria: vec![],
                    dependencies: vec![],
                    parent_node_id: None,
                    sketch_id: None,
                }],
                edges: vec![],
            },
            sketches: vec![],
            workspace: empty_brief_workspace(),
        };
        assert!(content.validate().is_ok());
        let bad = BriefContentView {
            title: "Brief".to_owned(),
            description: "<script>alert(1)</script>".to_owned(),
            graph: BriefGraphView::default(),
            sketches: vec![],
            workspace: empty_brief_workspace(),
        };
        assert!(bad.validate().is_err());
        let parsed = serde_json::from_str::<CreateBriefRequest>(r#"{"title":"ok","unknown":true}"#);
        assert!(parsed.is_err());
        let statuses: Vec<&str> = BriefStatus::ALL.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            statuses,
            vec!["draft", "in_review", "approved", "changes_requested"]
        );
    }
}
