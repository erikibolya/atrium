//! Minimal forward Design Studio resource DTOs.
//!
//! Design Studio is human-only: humans decide variants and no design mutation or approval ever
//! triggers an automatic merge. Design artifacts share the artifact store but use separate domain
//! models from visual evidence.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::Metadata;
use crate::ids::{
    AccountId, ArtifactId, DesignDecisionId, DesignStudyId, DesignVariantId, ProjectId, TaskId,
};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_required_text};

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
    /// Variants are being rendered.
    Rendering,
    /// Variants are ready for a human decision.
    AwaitingDecision,
    /// A human approved a variant.
    Approved,
    /// A human rejected the study.
    Rejected,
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

/// Minimal `POST /api/v1/projects/{project_id}/design-studies` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateDesignStudyRequest {
    /// Study title.
    pub title: String,
    /// Optional brief text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
}

impl Validate for CreateDesignStudyRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/title", &self.title, 200);
        issues
    }
}
