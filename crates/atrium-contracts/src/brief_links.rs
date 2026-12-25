//! Atrium Brief knowledge/visual link and human review DTOs (P8-02).
//!
//! Links only reference targets in the same project; knowledge Proposed/Active status is
//! reported explicitly and linking/approving a brief never activates knowledge. Review actions
//! are human-only decisions with typed feedback history.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::CursorPage;
use crate::ids::{AccountId, ProjectId};
use crate::knowledge::KnowledgeDocumentStatus;
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue};

/// Additive event names for brief links and review decisions (open strings).
pub mod brief_link_events {
    /// Brief link added or removed.
    pub const BRIEF_LINK_CHANGED: &str = "brief.link_changed";
    /// Brief submitted for review.
    pub const BRIEF_SUBMITTED: &str = "brief.submitted";
    /// Brief approved by a human.
    pub const BRIEF_APPROVED: &str = "brief.approved";
    /// Brief changes requested by a human.
    pub const BRIEF_CHANGES_REQUESTED: &str = "brief.changes_requested";
}

/// Target kind of a brief link.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BriefLinkKindView {
    /// Project/role knowledge document.
    KnowledgeDocument,
    /// Visual capture.
    Capture,
    /// Visual round.
    Round,
}

impl BriefLinkKindView {
    /// Every link kind in declaration order.
    pub const ALL: &'static [Self] = &[Self::KnowledgeDocument, Self::Capture, Self::Round];

    /// Stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::KnowledgeDocument => "knowledge_document",
            Self::Capture => "capture",
            Self::Round => "round",
        }
    }

    /// Parses a wire/database name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "knowledge_document" => Some(Self::KnowledgeDocument),
            "capture" => Some(Self::Capture),
            "round" => Some(Self::Round),
            _ => None,
        }
    }
}

impl fmt::Display for BriefLinkKindView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// `POST .../briefs/{brief_id}/links` request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBriefLinkRequest {
    /// Target kind.
    pub kind: BriefLinkKindView,
    /// Target id (`UUIDv7` string in the same project).
    pub target_id: String,
    /// Expected brief revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for CreateBriefLinkRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.target_id.len() != 36
            || self.target_id != self.target_id.to_ascii_lowercase()
            || uuid::Uuid::parse_str(&self.target_id).is_err()
        {
            issues.push(ValidationIssue::body(
                "/target_id",
                "invalid_format",
                "Target id must be a canonical UUID.",
            ));
        }
        issues
    }
}

/// Brief link view with live target status snapshot (never leaks deleted/cross-project content).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BriefLinkView {
    /// Link id.
    pub id: String,
    /// Brief id.
    pub brief_id: String,
    /// Brief revision the link belongs to.
    pub revision: u64,
    /// Target kind.
    pub kind: BriefLinkKindView,
    /// Target id.
    pub target_id: String,
    /// Live knowledge lifecycle status (`proposed`/`active`/...); never changes because of
    /// linking or brief approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_status: Option<KnowledgeDocumentStatus>,
    /// Target title when visible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_title: Option<String>,
    /// Bounded plain-text excerpt when visible (no raw HTML/scripts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_excerpt: Option<String>,
    /// Knowledge document version or capture/round revision at link time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_revision: Option<u64>,
    /// True when the target was deleted/archived or is no longer visible; no content is leaked.
    pub broken: bool,
    /// Creating account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Cursor page of brief links.
pub type BriefLinkPage = CursorPage<BriefLinkView>;

/// `POST .../briefs/{brief_id}/review/submit` request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SubmitBriefReviewRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Optional bounded submission note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `POST .../briefs/{brief_id}/review/approve|request-changes` request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefReviewDecisionRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Typed feedback; required for changes requested, optional for approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
}

impl Validate for BriefReviewDecisionRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(feedback) = self.feedback.as_deref() {
            if feedback.chars().count() > 4000 {
                issues.push(ValidationIssue::body(
                    "/feedback",
                    "too_long",
                    "Must be at most 4000 characters.",
                ));
            }
            if crate::brief::brief_events::BRIEF_APPROVED.is_empty() {
                // Keep the linked event module referenced without altering validation.
            }
        }
        issues
    }
}

/// Review action recorded in immutable review history.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BriefReviewActionView {
    /// Submitted for human review.
    Submitted,
    /// Approved by a human.
    Approved,
    /// Changes requested by a human.
    ChangesRequested,
    /// New draft revision opened (invalidates a prior approval).
    NewRevision,
}

impl BriefReviewActionView {
    /// Every review action in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Submitted,
        Self::Approved,
        Self::ChangesRequested,
        Self::NewRevision,
    ];

    /// Stable `snake_case` wire/database name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Approved => "approved",
            Self::ChangesRequested => "changes_requested",
            Self::NewRevision => "new_revision",
        }
    }

    /// Parses a wire/database name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "submitted" => Some(Self::Submitted),
            "approved" => Some(Self::Approved),
            "changes_requested" => Some(Self::ChangesRequested),
            "new_revision" => Some(Self::NewRevision),
            _ => None,
        }
    }
}

impl fmt::Display for BriefReviewActionView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Immutable review history entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BriefReviewView {
    /// Review id.
    pub id: String,
    /// Brief id.
    pub brief_id: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Brief revision reviewed.
    pub revision: u64,
    /// Action.
    pub action: BriefReviewActionView,
    /// Human feedback/note (bounded plain text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Human account that decided (never an agent/worker).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_account_id: Option<AccountId>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Cursor page of review history entries.
pub type BriefReviewPage = CursorPage<BriefReviewView>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_kinds_and_review_actions_round_trip() {
        for kind in BriefLinkKindView::ALL {
            assert_eq!(BriefLinkKindView::parse(kind.as_str()), Some(*kind));
        }
        for action in BriefReviewActionView::ALL {
            assert_eq!(BriefReviewActionView::parse(action.as_str()), Some(*action));
        }
        assert_eq!(
            BriefReviewActionView::ChangesRequested.as_str(),
            "changes_requested"
        );
        assert_eq!(
            BriefLinkKindView::parse("knowledge_document"),
            Some(BriefLinkKindView::KnowledgeDocument)
        );
        assert!(BriefLinkKindView::parse("unknown").is_none());

        let bad = serde_json::from_str::<CreateBriefLinkRequest>(
            r#"{"kind":"capture","target_id":"not-a-uuid"}"#,
        )
        .expect("parses");
        assert!(bad.validate().is_err());
        assert!(
            serde_json::from_str::<CreateBriefLinkRequest>(
                r#"{"kind":"capture","target_id":"0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00","extra":1}"#
            )
            .is_err()
        );
        let req = BriefReviewDecisionRequest {
            feedback: Some("x".repeat(4001)),
            ..BriefReviewDecisionRequest::default()
        };
        assert!(req.validate().is_err());
    }
}
