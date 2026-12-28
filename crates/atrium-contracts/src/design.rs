//! Minimal forward Design Studio resource DTOs.
//!
//! Design Studio is human-only: humans decide variants and no design mutation or approval ever
//! triggers an automatic merge. Design artifacts share the artifact store but use separate domain
//! models from visual evidence.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::common::{CursorPage, Metadata};
use crate::domain::FailureClass;
use crate::ids::{
    AccountId, ArtifactId, CommandId, DesignDecisionId, DesignStudyId, DesignVariantId, ProjectId,
    RenderRequestId, TaskId, UUID_V7_PATTERN, is_canonical_uuid_v7,
};
use crate::renderer::{
    RenderLimits, RenderManifest, RenderVariantRequest, RendererAdapter, Viewport,
};
use crate::tasks::TaskView;
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_optional_text, push_required_text};

/// Design study lifecycle status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignStudyStatus {
    /// Draft brief being authored.
    Draft,
    /// Brief approved and variants can be rendered.
    BriefReady,
    /// Automatic AI generation is queued or running.
    Generating,
    /// Variants are being rendered.
    Rendering,
    /// Variants are ready for a human decision.
    AwaitingDecision,
    /// A human approved a variant.
    Approved,
    /// A human rejected the study.
    Rejected,
    /// Automatic AI generation failed; visible to humans for retry/editing.
    Failed,
}

/// Design variant status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignVariantStatus {
    /// Requested but not rendered.
    Pending,
    /// Rendered and ready for review.
    Ready,
    /// Approved as the selected variant.
    Approved,
    /// Rejected by a human.
    Rejected,
}

/// Human design decision kind.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignDecisionKind {
    /// Approve the design brief.
    ApproveBrief,
    /// Approve a rendered variant as selected.
    ApproveVariant,
    /// Reject a variant.
    RejectVariant,
    /// Request a new revision/round.
    RequestRevision,
}

/// Design study read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignStudyView {
    /// Study id.
    pub id: DesignStudyId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Backing design task when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Study title.
    pub title: String,
    /// Brief text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
    /// Study status.
    pub status: DesignStudyStatus,
    /// Selected variant when approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_variant_id: Option<DesignVariantId>,
    /// Creating account.
    pub created_by: AccountId,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Design variant read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignVariantView {
    /// Variant id.
    pub id: DesignVariantId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Variant display name.
    pub name: String,
    /// Variant status.
    pub status: DesignVariantStatus,
    /// Render manifest artifact id when rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_artifact_id: Option<ArtifactId>,
    /// Preview/screenshot artifact id when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_artifact_id: Option<ArtifactId>,
    /// Structured variant metadata (viewport, route, theme, adapter versions).
    #[serde(default)]
    pub metadata: Metadata,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Design decision read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignDecisionView {
    /// Decision id.
    pub id: DesignDecisionId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Variant id when the decision concerns one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Decision kind.
    pub decision: DesignDecisionKind,
    /// Account that made the decision (always human).
    pub decided_by: AccountId,
    /// Optional feedback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Implementation task created from an approved variant, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implementation_task_id: Option<TaskId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// A single screenshot whose text may be used for design generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignCaptureSource {
    /// Uploaded screenshot.
    pub capture_id: crate::ids::CaptureId,
    /// Original visual round, distinct from a design iteration.
    pub round_id: crate::ids::RoundId,
}

/// Minimal `POST /api/v1/projects/{project_id}/design/studies` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDesignStudyRequest {
    /// Study title.
    pub title: String,
    /// Brief text (required for explicit human brief approval at creation).
    pub brief: String,
    /// Only the selected description and notes are shared with the generator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_capture: Option<DesignCaptureSource>,
}

impl Validate for CreateDesignStudyRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/title", &self.title, 200);
        push_required_text(&mut issues, "/brief", &self.brief, MAX_DESIGN_BRIEF_CHARS);
        issues
    }
}

/// Maximum brief text characters (request validation cap).
pub const MAX_DESIGN_BRIEF_CHARS: usize = 16_000;
/// Maximum decision feedback characters.
pub const MAX_DESIGN_FEEDBACK_CHARS: usize = 8_000;
/// Maximum design comment characters.
pub const MAX_DESIGN_COMMENT_CHARS: usize = 4_000;
/// Maximum variants accepted in one render request.
pub const MAX_DESIGN_RENDER_VARIANTS: usize = 8;

macro_rules! define_design_id {
    ($(#[$meta:meta])* $name:ident, $doc:literal) => {
        $(#[$meta])*
        #[doc = concat!("UUIDv7 identifier (", $doc, ").")]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(Uuid);

        impl $name {
            /// Creates the identifier from a UUID value.
            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            /// Returns the underlying UUID.
            #[must_use]
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }

            /// Parses a canonical lowercase `UUIDv7` string.
            ///
            /// # Errors
            ///
            /// Returns [`DesignIdError`] for malformed or non-v7 input.
            pub fn parse(value: &str) -> Result<Self, DesignIdError> {
                if !is_canonical_uuid_v7(value) {
                    return Err(DesignIdError);
                }
                Uuid::parse_str(value)
                    .map(Self)
                    .map_err(|_| DesignIdError)
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}", self.0.hyphenated())
            }
        }

        impl FromStr for $name {
            type Err = DesignIdError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::parse(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = DesignIdError;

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
                    "pattern": UUID_V7_PATTERN,
                    "description": format!("UUIDv7 string identifier ({})", $doc),
                })
            }
        }
    };
}

/// Error returned when parsing a design entity identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DesignIdError;

impl fmt::Display for DesignIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("identifier must be a canonical lowercase UUIDv7")
    }
}

impl std::error::Error for DesignIdError {}

define_design_id!(
    /// Design round identifier.
    DesignRoundId,
    "design round id"
);
define_design_id!(
    /// Design render job identifier.
    DesignRenderJobId,
    "design render job id"
);
define_design_id!(
    /// Design comment identifier.
    DesignCommentId,
    "design comment id"
);
define_design_id!(
    /// Design implementation handoff identifier.
    DesignHandoffId,
    "design handoff id"
);
define_design_id!(
    /// Design generation job identifier.
    DesignGenerationJobId,
    "design generation job id"
);

/// Rich Design Studio study workflow state (additive alongside legacy [`DesignStudyStatus`]).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignStudyState {
    /// Brief editable and awaiting human approval.
    Draft,
    /// Brief approved; ready to render/generate.
    BriefApproved,
    /// Automatic AI generation is queued or running.
    Generating,
    /// Render job queued/running.
    Rendering,
    /// Variants ready for a human decision.
    VariantsReady,
    /// Human requested a revision.
    RevisionRequested,
    /// Human approved a variant.
    Approved,
    /// Human rejected variants/study.
    Rejected,
    /// Automatic generation failed; readable failure state for humans.
    GenerationFailed,
    /// Read-only archived study.
    Archived,
}

/// Rich Design Studio round state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignRoundState {
    /// Draft round.
    Draft,
    /// Brief snapshot ready.
    BriefReady,
    /// Render requested/queued.
    RenderRequested,
    /// Render running.
    Rendering,
    /// Variants ready.
    Ready,
    /// Render failed.
    Failed,
    /// Superseded by a revision round.
    Superseded,
}

/// Rich Design Studio variant state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignVariantState {
    /// Pending variant.
    Pending,
    /// Rendered and ready for human review.
    Ready,
    /// Approved/selected by a human.
    Approved,
    /// Rejected by a human.
    Rejected,
    /// Superseded by another approval or revision round.
    Superseded,
}

/// Design render job state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignRenderJobState {
    /// Queued for a worker.
    Queued,
    /// Running on a worker.
    Running,
    /// Succeeded with variants persisted.
    Succeeded,
    /// Failed with typed failure classification.
    Failed,
    /// Cancelled.
    Cancelled,
}

/// Design generation job state.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignGenerationJobState {
    /// Queued for supervisor dispatch / worker claim.
    Queued,
    /// Running on a worker.
    Running,
    /// Succeeded with generated variants persisted.
    Succeeded,
    /// Failed with typed failure classification.
    Failed,
    /// Cancelled.
    Cancelled,
}

/// `PATCH /api/v1/projects/{project_id}/design/studies/{study_id}` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateDesignBriefRequest {
    /// New study title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// New brief text; explicit `null` clears it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub brief: Option<Option<String>>,
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateDesignBriefRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.title.is_none() && self.brief.is_none() {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one of title or brief must be provided.",
            ));
        }
        if let Some(title) = self.title.as_deref() {
            push_required_text(&mut issues, "/title", title, 200);
        }
        if let Some(Some(brief)) = &self.brief {
            push_optional_text(&mut issues, "/brief", Some(brief), MAX_DESIGN_BRIEF_CHARS);
        }
        issues
    }
}

/// Project restrictions that currently prevent a manual renderer claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DesignRenderGate {
    /// The project is archived or inactive.
    ProjectInactive,
    /// The current time falls outside the project's working hours.
    OutsideSchedule,
    /// The loop is stopped, paused, draining or past its deadline.
    LoopPaused,
    /// Only one selected task can run.
    TaskOnly,
    /// Only one selected generation can run.
    GenerationOnly,
}

/// Read-only snapshot for manual previews; no worker identities or credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignRenderAvailability {
    /// Compatible adapters registered on live, authorized project workers.
    pub adapters: Vec<RendererAdapter>,
    /// Current project gate, independent of adapter availability or busy slots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<DesignRenderGate>,
}

/// Rich design study view (superset of the legacy [`DesignStudyView`] fields).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignStudyDetailView {
    /// Study id.
    pub id: DesignStudyId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Legacy backing `DesignStudy` task when present (new studies have no task).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Study title.
    pub title: String,
    /// Brief text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
    /// Legacy wire status.
    pub status: DesignStudyStatus,
    /// Rich workflow state.
    pub state: DesignStudyState,
    /// Selected/approved variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_variant_id: Option<DesignVariantId>,
    /// Approving human when the brief is approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief_approved_by: Option<AccountId>,
    /// Brief approval timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief_approved_at: Option<Timestamp>,
    /// Latest/active round id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_round_id: Option<DesignRoundId>,
    /// Latest design generation job id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_job_id: Option<DesignGenerationJobId>,
    /// Latest design generation job state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_state: Option<DesignGenerationJobState>,
    /// Latest generation failure class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_failure_class: Option<FailureClass>,
    /// Latest generation failure code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_failure_code: Option<String>,
    /// Latest generation redacted failure message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_failure_message: Option<String>,
    /// True when the latest generation failure may be retried.
    #[serde(default)]
    pub generation_retryable: bool,
    /// Live manual rendering status on individual study GETs. Does not change the study revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_availability: Option<DesignRenderAvailability>,
    /// Creating account.
    pub created_by: AccountId,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of design studies.
pub type DesignStudyPage = CursorPage<DesignStudyDetailView>;

/// Design round view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignRoundView {
    /// Round id.
    pub id: DesignRoundId,
    /// Owning study.
    pub study_id: DesignStudyId,
    /// Monotonic round number starting at 1.
    pub round_number: u32,
    /// Previous round in the revision chain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_round_id: Option<DesignRoundId>,
    /// Brief snapshot for this round.
    pub brief_snapshot: String,
    /// Renderer adapter selected for the round.
    pub adapter: RendererAdapter,
    /// Adapter configuration.
    #[serde(default)]
    pub adapter_config: Metadata,
    /// Source ref requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Source commit requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Round state.
    pub state: DesignRoundState,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of design rounds.
pub type DesignRoundPage = CursorPage<DesignRoundView>;

/// Rich design variant view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignVariantDetailView {
    /// Variant id.
    pub id: DesignVariantId,
    /// Changes on preview replacement, even when the study revision stays the same.
    pub revision: u64,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Round id.
    pub round_id: DesignRoundId,
    /// Stable variant key from the render plan.
    pub variant_key: String,
    /// Display name.
    pub name: String,
    /// Viewport metadata.
    pub viewport: Viewport,
    /// Route rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// Theme rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Deterministic ordering position.
    pub position: u32,
    /// Legacy variant status.
    pub status: DesignVariantStatus,
    /// Rich variant state.
    pub state: DesignVariantState,
    /// Full normalized render manifest when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<RenderManifest>,
    /// Renderer adapter that produced the variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renderer_adapter: Option<RendererAdapter>,
    /// Renderer adapter version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renderer_version: Option<String>,
    /// Manifest artifact metadata id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_artifact_id: Option<ArtifactId>,
    /// Preview HTML artifact metadata id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_artifact_id: Option<ArtifactId>,
    /// Screenshot artifact metadata id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot_artifact_id: Option<ArtifactId>,
    /// Non-fatal render warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Structured variant/adapter metadata (artifact refs, adapter versions).
    #[serde(default)]
    pub metadata: Metadata,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of design variants.
pub type DesignVariantPage = CursorPage<DesignVariantDetailView>;

/// `POST .../design/studies/{study_id}/decisions` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDesignDecisionRequest {
    /// Human decision kind.
    pub decision: DesignDecisionKind,
    /// Variant id for variant decisions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Revision of the preview reviewed by the human. Omission selects the first version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_variant_revision: Option<u64>,
    /// Human feedback/note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for CreateDesignDecisionRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.expected_variant_revision.is_some() && self.variant_id.is_none() {
            issues.push(ValidationIssue::body(
                "/expected_variant_revision",
                "invalid_value",
                "A preview revision requires a variant.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/feedback",
            self.feedback.as_deref(),
            MAX_DESIGN_FEEDBACK_CHARS,
        );
        match self.decision {
            DesignDecisionKind::ApproveBrief => {
                if self.variant_id.is_some() {
                    issues.push(ValidationIssue::body(
                        "/variant_id",
                        "invalid_value",
                        "Brief decisions must not specify variant_id.",
                    ));
                }
            }
            DesignDecisionKind::ApproveVariant | DesignDecisionKind::RejectVariant => {
                if self.variant_id.is_none() {
                    issues.push(ValidationIssue::body(
                        "/variant_id",
                        "required",
                        "Variant decisions require variant_id.",
                    ));
                }
            }
            DesignDecisionKind::RequestRevision => {}
        }
        if self.decision == DesignDecisionKind::RequestRevision
            && self
                .feedback
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
        {
            issues.push(ValidationIssue::body(
                "/feedback",
                "required",
                "Revision requests require feedback.",
            ));
        }
        issues
    }
}

/// `POST .../design/studies/{study_id}/variants/{variant_id}/decisions` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariantDecisionRequest {
    /// Human variant decision (`approve_variant`, `reject_variant` or `request_revision`).
    pub decision: DesignDecisionKind,
    /// Revision of the preview reviewed by the human. Omission selects the first version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_variant_revision: Option<u64>,
    /// Human feedback/note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for VariantDecisionRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if matches!(self.decision, DesignDecisionKind::ApproveBrief) {
            issues.push(ValidationIssue::body(
                "/decision",
                "invalid_enum",
                "Variant decision must be approve_variant, reject_variant or request_revision.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/feedback",
            self.feedback.as_deref(),
            MAX_DESIGN_FEEDBACK_CHARS,
        );
        if self.decision == DesignDecisionKind::RequestRevision
            && self
                .feedback
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
        {
            issues.push(ValidationIssue::body(
                "/feedback",
                "required",
                "Revision requests require feedback.",
            ));
        }
        issues
    }
}

/// Rich immutable decision view (includes policy snapshot and credential kind).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignDecisionDetailView {
    /// Decision id.
    pub id: DesignDecisionId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Round id when attached to a round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<DesignRoundId>,
    /// Variant id when attached to a variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Decision kind.
    pub decision: DesignDecisionKind,
    /// Decision verdict label.
    pub verdict: String,
    /// Human account that decided.
    pub decided_by: AccountId,
    /// Credential kind used (`session` or `pat`).
    pub decided_via: String,
    /// Human feedback/note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Implementation task created by a later explicit handoff, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implementation_task_id: Option<TaskId>,
    /// Policy snapshot recorded with the immutable decision.
    #[serde(default)]
    pub policy_snapshot: Metadata,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Cursor page of decisions.
pub type DesignDecisionPage = CursorPage<DesignDecisionDetailView>;

/// Decision response returning the updated study and optional variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignDecisionResponse {
    /// Immutable decision record.
    pub decision: DesignDecisionDetailView,
    /// Study after applying the decision.
    pub study: DesignStudyDetailView,
    /// Variant after applying the decision, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<DesignVariantDetailView>,
    /// Implementation task when handoff happened in the same action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implementation_task_id: Option<TaskId>,
}

/// `POST .../design/studies/{study_id}/renders` request body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestDesignRenderRequest {
    /// Renderer adapter to use.
    pub adapter: RendererAdapter,
    /// Adapter-specific configuration.
    #[serde(default)]
    pub adapter_config: Metadata,
    /// Source commit to render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Source ref to render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Variants to render (ordered, unique ids).
    pub variants: Vec<RenderVariantRequest>,
    /// Resource limits bounded by server caps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<RenderLimits>,
    /// Output path prefix relative to worker output dir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_prefix: Option<String>,
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for RequestDesignRenderRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.source_commit.is_none() && self.source_ref.is_none() {
            issues.push(ValidationIssue::body(
                "/source_commit",
                "required",
                "Provide source_commit or source_ref.",
            ));
        }
        push_optional_text(
            &mut issues,
            "/source_commit",
            self.source_commit.as_deref(),
            128,
        );
        push_optional_text(&mut issues, "/source_ref", self.source_ref.as_deref(), 256);
        if self.variants.is_empty() {
            issues.push(ValidationIssue::body(
                "/variants",
                "required",
                "At least one variant is required.",
            ));
        }
        if self.variants.len() > MAX_DESIGN_RENDER_VARIANTS {
            issues.push(ValidationIssue::body(
                "/variants",
                "too_many",
                format!("Must contain at most {MAX_DESIGN_RENDER_VARIANTS} variants."),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (index, variant) in self.variants.iter().enumerate() {
            for mut issue in variant.validation_issues() {
                issue.path = format!("/variants/{index}{}", issue.path);
                issues.push(issue);
            }
            if !seen.insert(variant.id.as_str()) {
                issues.push(ValidationIssue::body(
                    format!("/variants/{index}/id"),
                    "duplicate",
                    "Variant ids must be unique.",
                ));
            }
        }
        if let Some(limits) = &self.limits {
            for mut issue in limits.validation_issues() {
                issue.path = format!("/limits{}", issue.path);
                issues.push(issue);
            }
        }
        issues
    }
}

/// Render job view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignRenderJobView {
    /// Job id.
    pub id: DesignRenderJobId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Round id.
    pub round_id: DesignRoundId,
    /// Legacy backing `DesignStudy` task id when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Worker command id when enqueued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_id: Option<CommandId>,
    /// Idempotency key for the job.
    pub idempotency_key: String,
    /// Renderer request correlation id.
    pub request_id: RenderRequestId,
    /// Renderer adapter.
    pub adapter: RendererAdapter,
    /// Adapter configuration.
    #[serde(default)]
    pub adapter_config: Metadata,
    /// Source commit requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Source ref requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Requested variants.
    pub variants: Vec<RenderVariantRequest>,
    /// Resource limits.
    pub limits: RenderLimits,
    /// Output prefix.
    pub output_prefix: String,
    /// Job state.
    pub state: DesignRenderJobState,
    /// Delivery attempt count.
    pub attempt: u32,
    /// Infrastructure failures counted separately.
    pub infrastructure_attempts: u32,
    /// Task-attributable failures.
    pub task_attempts: u32,
    /// Classified failure class when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<FailureClass>,
    /// Typed failure code when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    /// Bounded redacted failure message when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_message: Option<String>,
    /// Whether a human may retry the job.
    pub retryable: bool,
    /// Normalized manifest when succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_manifest: Option<RenderManifest>,
    /// Non-fatal warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Adapter versions reported.
    #[serde(default)]
    pub adapter_versions: Vec<Metadata>,
    /// Referenced artifact metadata summary (ids/paths/hashes only).
    #[serde(default)]
    pub artifact_refs: Vec<Metadata>,
    /// Creating human account.
    pub created_by: AccountId,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Start timestamp when claimed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Finish timestamp when terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of render jobs.
pub type DesignRenderJobPage = CursorPage<DesignRenderJobView>;

/// Render request response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RequestDesignRenderResponse {
    /// Queued or replayed job.
    pub job: DesignRenderJobView,
    /// Study after state transition.
    pub study: DesignStudyDetailView,
    /// True when an existing job/command was returned idempotently.
    pub replayed: bool,
}

/// Visual screenshot/annotation context item passed to the generation worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignGenerationVisualEvidence {
    /// Short label (page title, annotation note summary or filename).
    pub label: String,
    /// Bounded context note.
    #[serde(default)]
    pub note: String,
    /// Screenshot/artifact metadata id when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_id: Option<ArtifactId>,
    /// Sniffed MIME type when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
}

/// Design generation job view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignGenerationJobView {
    /// Job id.
    pub id: DesignGenerationJobId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Round id.
    pub round_id: DesignRoundId,
    /// Backing `DesignStudy` task id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Worker command id when enqueued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_id: Option<CommandId>,
    /// Idempotency key for the job.
    pub idempotency_key: String,
    /// Deterministic plan hash.
    pub plan_hash: String,
    /// Renderer request correlation id.
    pub request_id: RenderRequestId,
    /// Source ref requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Source commit requested/resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_commit: Option<String>,
    /// Worker-owned isolated branch/ref produced by generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolated_ref: Option<String>,
    /// Isolated commit produced by generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolated_commit: Option<String>,
    /// Requested candidate variants (2-3).
    pub variants: Vec<RenderVariantRequest>,
    /// Resource limits.
    pub limits: RenderLimits,
    /// Output prefix.
    pub output_prefix: String,
    /// Job state.
    pub state: DesignGenerationJobState,
    /// Delivery attempt count.
    pub attempt: u32,
    /// Infrastructure failures counted separately.
    pub infrastructure_attempts: u32,
    /// Task-attributable generation failures counted separately.
    pub task_attempts: u32,
    /// Classified failure class when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<FailureClass>,
    /// Typed failure code when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    /// Bounded redacted failure message when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_message: Option<String>,
    /// Whether a human may retry the job.
    pub retryable: bool,
    /// Normalized manifest when succeeded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_manifest: Option<RenderManifest>,
    /// Non-fatal warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Adapter versions reported.
    #[serde(default)]
    pub adapter_versions: Vec<Metadata>,
    /// Referenced artifact metadata summary (ids/paths/hashes only).
    #[serde(default)]
    pub artifact_refs: Vec<Metadata>,
    /// Generation metadata (source refs/commits, isolation, session stats).
    #[serde(default)]
    pub metadata: Metadata,
    /// Creating human account.
    pub created_by: AccountId,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Start timestamp when claimed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Finish timestamp when terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of design generation jobs.
pub type DesignGenerationJobPage = CursorPage<DesignGenerationJobView>;

/// Retry a render or generation, or cancel generation, for the current study revision.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignJobActionRequest {
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

/// Request body for explicit human-requested design generation (2-3 candidates).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestDesignGenerationRequest {
    /// Number of candidate variants (2 or 3; defaults to 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_count: Option<u8>,
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for RequestDesignGenerationRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(count) = self.variant_count
            && !(2..=3).contains(&count)
        {
            issues.push(ValidationIssue::body(
                "/variant_count",
                "out_of_range",
                "Must be 2 or 3.",
            ));
        }
        issues
    }
}

/// Design generation request/retry/cancel response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignGenerationResponse {
    /// Queued or replayed generation job.
    pub job: DesignGenerationJobView,
    /// Study after state transition.
    pub study: DesignStudyDetailView,
    /// True when an existing job/command was returned idempotently.
    pub replayed: bool,
}

/// Comment create request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDesignCommentRequest {
    /// Optional round reference in the same study.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<DesignRoundId>,
    /// Optional variant reference in the same study.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Comment body.
    pub body: String,
}

impl Validate for CreateDesignCommentRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/body", &self.body, MAX_DESIGN_COMMENT_CHARS);
        issues
    }
}

/// Design comment view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignCommentView {
    /// Comment id.
    pub id: DesignCommentId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Optional round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<DesignRoundId>,
    /// Optional variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Author account.
    pub author_account_id: AccountId,
    /// Redacted/bounded comment body.
    pub body: String,
    /// Resolved flag.
    pub resolved: bool,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of comments.
pub type DesignCommentPage = CursorPage<DesignCommentView>;

/// Per-study Design Studio activity entry for the activity rail.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignStudyActivityView {
    /// Study id.
    pub study_id: DesignStudyId,
    /// Study title.
    pub title: String,
    /// Legacy wire status.
    pub status: DesignStudyStatus,
    /// Rich study workflow state.
    pub state: DesignStudyState,
    /// Study revision.
    pub revision: u64,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Active/latest round id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_round_id: Option<DesignRoundId>,
    /// Latest render/generation job id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_job_id: Option<DesignRenderJobId>,
    /// Latest render/generation job state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_job_state: Option<DesignRenderJobState>,
    /// Latest job failure code when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    /// Latest job failure class label when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<String>,
    /// Whether the latest failed job may be retried.
    pub retryable: bool,
    /// True while automatic/AI generation is pending or running.
    pub generating: bool,
    /// True while a render/generation job is queued or running.
    pub rendering: bool,
    /// True when rendered variants await a human decision.
    pub awaiting_decision: bool,
    /// True when the study or latest render failed.
    pub failed: bool,
    /// Total variant count across rounds.
    pub variant_count: u32,
    /// New/ready variants awaiting a human decision.
    pub new_variants_ready: u32,
    /// Pending variants.
    pub pending_variants: u32,
    /// Approved variants.
    pub approved_variants: u32,
    /// Rejected/superseded variants.
    pub rejected_variants: u32,
}

/// Project Design Studio activity counts derived from the same per-study snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignStudioActivityCounts {
    /// Total studies.
    pub total: u32,
    /// Studies in `brief_ready` (legacy status).
    pub brief_ready: u32,
    /// Studies generating automatically.
    pub generating: u32,
    /// Studies rendering.
    pub rendering: u32,
    /// Studies awaiting a human variant decision.
    pub awaiting_decision: u32,
    /// Studies approved by a human.
    pub approved: u32,
    /// Studies rejected by a human.
    pub rejected: u32,
    /// Studies with a failed latest render.
    pub failed: u32,
    /// Ready variants awaiting decisions across studies.
    pub new_variants_ready: u32,
}

/// Project Design Studio activity rail projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignStudioActivityView {
    /// Project id.
    pub project_id: ProjectId,
    /// Snapshot generation timestamp.
    pub generated_at: Timestamp,
    /// Aggregate counts.
    pub counts: DesignStudioActivityCounts,
    /// Per-study activity entries ordered by most recently updated first.
    #[serde(default)]
    pub studies: Vec<DesignStudyActivityView>,
}

/// Explicit human implementation handoff request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDesignHandoffRequest {
    /// Approved variant (defaults to the study selected variant).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Approve-variant decision being handed off (defaults to latest matching decision).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<DesignDecisionId>,
    /// Optional title override; deterministic core plan title is used when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional description override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional acceptance criteria override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Expected study revision (also accepted via `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for CreateDesignHandoffRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(&mut issues, "/title", self.title.as_deref(), 200);
        push_optional_text(
            &mut issues,
            "/description",
            self.description.as_deref(),
            16_000,
        );
        push_optional_text(
            &mut issues,
            "/acceptance_criteria",
            self.acceptance_criteria.as_deref(),
            16_000,
        );
        issues
    }
}

/// One materialized artifact reference linked to an implementation handoff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignHandoffReferenceView {
    /// Role (`manifest`, `preview`, `screenshot`).
    pub role: String,
    /// Artifact metadata id.
    pub artifact_id: ArtifactId,
    /// Content hash.
    pub sha256: String,
    /// Sniffed MIME type.
    pub mime: String,
    /// Byte size.
    pub size_bytes: u64,
    /// Artifact kind when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

/// Implementation handoff view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignHandoffView {
    /// Handoff id.
    pub id: DesignHandoffId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Approved variant id.
    pub variant_id: DesignVariantId,
    /// Approving decision id.
    pub decision_id: DesignDecisionId,
    /// Created implementation task id.
    pub implementation_task_id: TaskId,
    /// Idempotency key used for the handoff.
    pub idempotency_key: String,
    /// True when one or more references require P4-07 rebuild/recovery.
    pub pending_rebuild: bool,
    /// Materialized artifact references (same project, metadata only).
    #[serde(default)]
    pub references: Vec<DesignHandoffReferenceView>,
    /// Handoff creator.
    pub created_by: AccountId,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Handoff response including the created Implementation task view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CreateDesignHandoffResponse {
    /// Persisted handoff.
    pub handoff: DesignHandoffView,
    /// Created (or existing) Implementation Backlog task.
    pub implementation_task: TaskView,
    /// True when an existing handoff/task was returned idempotently.
    pub replayed: bool,
}

/// Design render job requested/retried event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignRenderJobEventPayload {
    /// Job id.
    pub job_id: DesignRenderJobId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Round id.
    pub round_id: DesignRoundId,
    /// Worker command id when enqueued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_id: Option<CommandId>,
    /// Job state.
    pub state: DesignRenderJobState,
    /// Typed failure code when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    /// Failure class label when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<String>,
}

/// Design generation job requested/started/completed/failed/cancelled event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignGenerationJobEventPayload {
    /// Generation job id.
    pub job_id: DesignGenerationJobId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Round id.
    pub round_id: DesignRoundId,
    /// Worker command id when enqueued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_id: Option<CommandId>,
    /// Job state.
    pub state: DesignGenerationJobState,
    /// Number of candidate variants in the plan/result.
    #[serde(default)]
    pub variant_count: u32,
    /// Typed failure code when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    /// Failure class label when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<String>,
    /// Whether a human may retry the failed job.
    #[serde(default)]
    pub retryable: bool,
    /// Bounded redacted failure message when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_message: Option<String>,
}

/// Implementation handoff event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignHandoffEventPayload {
    /// Handoff id.
    pub handoff_id: DesignHandoffId,
    /// Study id.
    pub study_id: DesignStudyId,
    /// Variant id.
    pub variant_id: DesignVariantId,
    /// Decision id.
    pub decision_id: DesignDecisionId,
    /// Implementation task id.
    pub implementation_task_id: TaskId,
    /// Pending rebuild marker.
    pub pending_rebuild: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn uuid7() -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let value = COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("0193b7a2-5c1e-7f30-9a44-{value:012x}")
    }

    #[test]
    fn new_design_requests_are_strict_and_validate() {
        let body = json!({
            "decision": "approve_variant",
            "variant_id": uuid7(),
            "feedback": "Looks good"
        });
        let request: CreateDesignDecisionRequest = serde_json::from_value(body).expect("decode");
        assert!(request.validate().is_ok());
        let unknown = serde_json::from_value::<CreateDesignDecisionRequest>(json!({
            "decision": "approve_brief", "extra": true
        }));
        assert!(unknown.is_err());
        let bad = CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::ApproveVariant,
            variant_id: None,
            feedback: None,
            expected_revision: None,
        };
        assert!(bad.validate().is_err());
        let revision = CreateDesignDecisionRequest {
            expected_variant_revision: None,
            decision: DesignDecisionKind::RequestRevision,
            variant_id: None,
            feedback: Some(" ".to_owned()),
            expected_revision: None,
        };
        assert!(revision.validate().is_err());
        assert!(
            VariantDecisionRequest {
                expected_variant_revision: None,
                decision: DesignDecisionKind::ApproveBrief,
                feedback: None,
                expected_revision: None,
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn render_request_validation_bounds_and_strict_fields() {
        let variant = RenderVariantRequest {
            id: "desktop".to_owned(),
            name: "Desktop 1440".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("light".to_owned()),
        };
        let request = RequestDesignRenderRequest {
            adapter: RendererAdapter::StaticHtml,
            adapter_config: Metadata::new(),
            source_commit: Some("a".repeat(40)),
            source_ref: None,
            variants: vec![variant.clone()],
            limits: Some(RenderLimits::default()),
            output_prefix: Some("design/out".to_owned()),
            expected_revision: Some(1),
        };
        assert!(request.validate().is_ok());
        let mut duplicate = request.clone();
        duplicate.variants.push(variant.clone());
        assert!(duplicate.validate().is_err());
        let mut too_many = request.clone();
        too_many.variants = (0..=MAX_DESIGN_RENDER_VARIANTS)
            .map(|index| RenderVariantRequest {
                id: format!("v{index}"),
                ..variant.clone()
            })
            .collect();
        assert!(too_many.validate().is_err());
        assert!(
            serde_json::from_value::<RequestDesignRenderRequest>(json!({
                "adapter": "static-html", "variants": [], "extra": 1
            }))
            .is_err()
        );
    }

    #[test]
    fn design_detail_dtos_round_trip_and_schema() {
        let id = DesignStudyId::parse(&uuid7()).expect("study id");
        let project_id = ProjectId::parse(&uuid7()).expect("project id");
        let task_id = TaskId::parse(&uuid7()).expect("task id");
        let account_id = AccountId::parse(&uuid7()).expect("account id");
        let round_id = DesignRoundId::parse(&uuid7()).expect("round id");
        let now = Timestamp::from_unix_millis(1_800_000_000_000).expect("ts");
        let study = DesignStudyDetailView {
            id,
            project_id,
            task_id: Some(task_id),
            title: "Checkout".to_owned(),
            brief: Some("Cleaner checkout".to_owned()),
            status: DesignStudyStatus::BriefReady,
            state: DesignStudyState::BriefApproved,
            selected_variant_id: None,
            brief_approved_by: Some(account_id),
            brief_approved_at: Some(now),
            active_round_id: Some(round_id),
            generation_job_id: None,
            generation_state: None,
            generation_failure_class: None,
            generation_failure_code: None,
            generation_failure_message: None,
            generation_retryable: false,
            render_availability: Some(DesignRenderAvailability {
                adapters: vec![RendererAdapter::StaticHtml],
                gate: Some(DesignRenderGate::LoopPaused),
            }),
            created_by: account_id,
            revision: 2,
            created_at: now,
            updated_at: now,
        };
        let json = serde_json::to_value(&study).expect("encode");
        let decoded: DesignStudyDetailView = serde_json::from_value(json).expect("decode");
        assert_eq!(decoded, study);
        let schema =
            serde_json::to_value(schemars::schema_for!(DesignStudyDetailView)).expect("schema");
        assert!(schema["properties"]["state"].is_object());
        let round = DesignRoundView {
            id: round_id,
            study_id: id,
            round_number: 1,
            previous_round_id: None,
            brief_snapshot: "Cleaner checkout".to_owned(),
            adapter: RendererAdapter::StaticHtml,
            adapter_config: Metadata::new(),
            source_ref: Some("dev".to_owned()),
            source_commit: None,
            state: DesignRoundState::BriefReady,
            created_at: now,
            updated_at: now,
        };
        let decoded: DesignRoundView =
            serde_json::from_value(serde_json::to_value(&round).expect("round"))
                .expect("decode round");
        assert_eq!(decoded, round);
        let handoff_ref = DesignHandoffReferenceView {
            role: "preview".to_owned(),
            artifact_id: ArtifactId::parse(&uuid7()).expect("artifact"),
            sha256: format!("sha256:{}", "a".repeat(64)),
            mime: "text/html".to_owned(),
            size_bytes: 123,
            kind: Some("preview_html".to_owned()),
        };
        let decoded: DesignHandoffReferenceView =
            serde_json::from_value(serde_json::to_value(&handoff_ref).expect("handoff ref"))
                .expect("decode ref");
        assert_eq!(decoded, handoff_ref);
        assert!(DesignRoundId::parse("not-a-uuid").is_err());
    }

    #[test]
    fn decision_response_and_handoff_response_roundtrip() {
        let uuid = uuid7();
        let account = AccountId::parse(&uuid).expect("account");
        let study_id = DesignStudyId::parse(&uuid7()).expect("study");
        let variant_id = DesignVariantId::parse(&uuid7()).expect("variant");
        let decision_id = DesignDecisionId::parse(&uuid7()).expect("decision");
        let task_id = TaskId::parse(&uuid7()).expect("task");
        let project_id = ProjectId::parse(&uuid7()).expect("project");
        let round_id = DesignRoundId::parse(&uuid7()).expect("round");
        let handoff_id = DesignHandoffId::parse(&uuid7()).expect("handoff");
        let now = Timestamp::from_unix_millis(1_800_000_000_000).expect("ts");
        let payload = DesignHandoffEventPayload {
            handoff_id,
            study_id,
            variant_id,
            decision_id,
            implementation_task_id: task_id,
            pending_rebuild: false,
        };
        let decoded: DesignHandoffEventPayload =
            serde_json::from_value(serde_json::to_value(&payload).expect("encode"))
                .expect("decode");
        assert_eq!(decoded, payload);
        let job_payload = DesignRenderJobEventPayload {
            job_id: DesignRenderJobId::parse(&uuid7()).expect("job"),
            study_id,
            round_id,
            command_id: Some(CommandId::parse(&uuid7()).expect("command")),
            state: DesignRenderJobState::Failed,
            failure_code: Some("timeout".to_owned()),
            failure_class: Some("infrastructure".to_owned()),
        };
        let decoded: DesignRenderJobEventPayload =
            serde_json::from_value(serde_json::to_value(&job_payload).expect("encode"))
                .expect("decode");
        assert_eq!(decoded, job_payload);
        let handoff = DesignHandoffView {
            id: handoff_id,
            project_id,
            study_id,
            variant_id,
            decision_id,
            implementation_task_id: task_id,
            idempotency_key: "handoff-key".to_owned(),
            pending_rebuild: false,
            references: vec![DesignHandoffReferenceView {
                role: "preview".to_owned(),
                artifact_id: ArtifactId::parse(&uuid7()).expect("artifact"),
                sha256: format!("sha256:{}", "b".repeat(64)),
                mime: "text/html".to_owned(),
                size_bytes: 10,
                kind: Some("preview_html".to_owned()),
            }],
            created_by: account,
            created_at: now,
        };
        let decoded: DesignHandoffView =
            serde_json::from_value(serde_json::to_value(&handoff).expect("handoff"))
                .expect("decode");
        assert_eq!(decoded, handoff);
    }
}
