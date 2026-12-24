//! Design Studio study -> Atrium Brief origin link DTOs.
//!
//! A study created from a Brief stores the originating project, Brief document, immutable
//! revision, node/step, screen and selection state. Reopening the study resolves the link against
//! the project-scoped Brief without mutating Brief approval or knowledge state; missing or
//! outdated targets resolve to explicit revision-changed / removed / missing states so clients can
//! offer a safe return to project content.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::common::Metadata;
use crate::design::{DesignRoundId, DesignStudyDetailView};
use crate::ids::{DesignStudyId, DesignVariantId, ProjectId};
use crate::validation::{Validate, ValidationIssue, push_optional_text, push_required_text};

/// Default origin screen identifier used by Brief authoring clients.
pub const DEFAULT_BRIEF_DESIGN_STUDY_SCREEN: &str = "brief_editor";
/// Maximum origin screen identifier characters.
pub const MAX_BRIEF_LINK_SCREEN_CHARS: usize = 64;
/// Maximum node/step identifier characters.
pub const MAX_BRIEF_LINK_NODE_ID_CHARS: usize = 64;
/// Maximum selected Brief node ids stored in the origin link state.
pub const MAX_BRIEF_LINK_SELECTED_NODE_IDS: usize = 32;
/// Maximum serialized selection state bytes.
pub const MAX_BRIEF_LINK_STATE_BYTES: usize = 8_192;

fn default_screen() -> String {
    DEFAULT_BRIEF_DESIGN_STUDY_SCREEN.to_owned()
}

/// `POST /api/v1/projects/{project_id}/briefs/{brief_id}/design-studies` request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateBriefDesignStudyRequest {
    /// Immutable Brief revision the study originates from.
    pub brief_revision: u64,
    /// Brief graph node/step the study originates from.
    pub node_id: String,
    /// Origin screen identifier (defaults to `brief_editor`).
    #[serde(default = "default_screen")]
    pub screen: String,
    /// Persisted original selection state (small JSON object, e.g. selected node ids).
    #[serde(default)]
    pub state: Metadata,
    /// Optional study title override; derived from the Brief node when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional study brief override; derived from the Brief node when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
}

impl Validate for CreateBriefDesignStudyRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.brief_revision == 0 || i64::try_from(self.brief_revision).is_err() {
            issues.push(ValidationIssue::body(
                "/brief_revision",
                "out_of_range",
                "Must be a positive signed 64-bit revision.",
            ));
        }
        let node_chars = self.node_id.chars().count();
        if self.node_id.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/node_id",
                "required",
                "Must not be empty.",
            ));
        } else if node_chars > MAX_BRIEF_LINK_NODE_ID_CHARS
            || !atrium_core::brief::is_valid_brief_id(&self.node_id)
        {
            issues.push(ValidationIssue::body(
                "/node_id",
                "invalid_format",
                "Must be 1..=64 characters of letters, digits, '-', '_' or '.'.",
            ));
        }
        if !atrium_core::design::is_valid_brief_link_screen(&self.screen) {
            issues.push(ValidationIssue::body(
                "/screen",
                "invalid_format",
                "Must be 1..=64 characters of letters, digits, '_', '-', '.' or ':'.",
            ));
        }
        if let Some(title) = self.title.as_deref() {
            push_required_text(&mut issues, "/title", title, 200);
        }
        push_optional_text(&mut issues, "/brief", self.brief.as_deref(), 16_000);
        let state_bytes = serde_json::to_vec(&self.state).map_or(usize::MAX, |bytes| bytes.len());
        if state_bytes > MAX_BRIEF_LINK_STATE_BYTES {
            issues.push(ValidationIssue::body(
                "/state",
                "too_large",
                format!("Must be at most {MAX_BRIEF_LINK_STATE_BYTES} bytes."),
            ));
        }
        validate_brief_link_state(&self.state, &mut issues);
        issues
    }
}

fn valid_brief_selection_id(id: &str) -> bool {
    id.chars().count() <= MAX_BRIEF_LINK_NODE_ID_CHARS && atrium_core::brief::is_valid_brief_id(id)
}

fn validate_brief_link_state(state: &Metadata, issues: &mut Vec<ValidationIssue>) {
    if let Some(value) = state.get("selected_node_ids") {
        match value {
            Value::Array(node_ids) => {
                if node_ids.len() > MAX_BRIEF_LINK_SELECTED_NODE_IDS {
                    issues.push(ValidationIssue::body(
                        "/state/selected_node_ids",
                        "too_large",
                        format!(
                            "Must contain at most {MAX_BRIEF_LINK_SELECTED_NODE_IDS} node ids."
                        ),
                    ));
                }
                for (index, node_id) in node_ids.iter().enumerate() {
                    let path = format!("/state/selected_node_ids/{index}");
                    match node_id.as_str() {
                        Some(id) if valid_brief_selection_id(id) => {}
                        Some(_) => issues.push(ValidationIssue::body(
                            path,
                            "invalid_format",
                            "Must be 1..=64 characters of letters, digits, '-', '_' or '.'.",
                        )),
                        None => issues.push(ValidationIssue::body(
                            path,
                            "invalid_type",
                            "Must be a string.",
                        )),
                    }
                }
            }
            _ => issues.push(ValidationIssue::body(
                "/state/selected_node_ids",
                "invalid_type",
                "Must be an array of Brief node ids.",
            )),
        }
    }
    if let Some(value) = state.get("selected_sketch_id") {
        match value {
            Value::Null => {}
            Value::String(id) if valid_brief_selection_id(id) => {}
            Value::String(_) => issues.push(ValidationIssue::body(
                "/state/selected_sketch_id",
                "invalid_format",
                "Must be 1..=64 characters of letters, digits, '-', '_' or '.'.",
            )),
            _ => issues.push(ValidationIssue::body(
                "/state/selected_sketch_id",
                "invalid_type",
                "Must be a string or null.",
            )),
        }
    }
}

/// Resolution state of a persisted Design study -> Brief link.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignBriefLinkTargetState {
    /// Brief and linked node are available at the pinned revision.
    Available,
    /// Brief moved to a newer revision; the linked node still exists in the head revision.
    RevisionChanged,
    /// The linked node was removed from the current Brief head revision.
    NodeRemoved,
    /// The Brief target is archived, deleted or not visible in the study project.
    TargetMissing,
}

impl DesignBriefLinkTargetState {
    /// Stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::RevisionChanged => "revision_changed",
            Self::NodeRemoved => "node_removed",
            Self::TargetMissing => "target_missing",
        }
    }

    /// Parses a wire label.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "available" => Some(Self::Available),
            "revision_changed" => Some(Self::RevisionChanged),
            "node_removed" => Some(Self::NodeRemoved),
            "target_missing" => Some(Self::TargetMissing),
            _ => None,
        }
    }
}

impl From<atrium_core::design::BriefLinkTargetState> for DesignBriefLinkTargetState {
    fn from(value: atrium_core::design::BriefLinkTargetState) -> Self {
        match value {
            atrium_core::design::BriefLinkTargetState::Available => Self::Available,
            atrium_core::design::BriefLinkTargetState::RevisionChanged => Self::RevisionChanged,
            atrium_core::design::BriefLinkTargetState::NodeRemoved => Self::NodeRemoved,
            atrium_core::design::BriefLinkTargetState::TargetMissing => Self::TargetMissing,
        }
    }
}

impl fmt::Display for DesignBriefLinkTargetState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Resolved Design study -> Brief origin link view.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignStudyBriefLinkView {
    /// Linked study id.
    pub study_id: DesignStudyId,
    /// Owning project (same project for study and Brief).
    pub project_id: ProjectId,
    /// Originating Brief document id (`UUIDv7` string).
    pub brief_id: String,
    /// Immutable Brief revision pinned at study creation.
    pub brief_revision: u64,
    /// Originating Brief graph node/step id.
    pub node_id: String,
    /// Screen in the current revision when available; the pinned screen otherwise.
    pub screen: String,
    /// Persisted original selection state.
    #[serde(default)]
    pub state: Metadata,
    /// Approved/selected design variant associated with the link, when one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<DesignVariantId>,
    /// Round owning the selected variant, independent of the current active round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round_id: Option<DesignRoundId>,
    /// Current Brief head revision when visible in the same project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_brief_revision: Option<u64>,
    /// Current Brief title when visible in the same project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief_title: Option<String>,
    /// Linked Brief node title at the pinned revision when resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_title: Option<String>,
    /// True when the Brief head revision differs from the pinned revision.
    pub revision_changed: bool,
    /// True when the linked node exists in the pinned immutable snapshot.
    pub node_present_at_revision: bool,
    /// True when the linked node exists in the current Brief head revision.
    pub node_present_current: bool,
    /// True when the target cannot be opened and a safe project fallback is required.
    pub broken: bool,
    /// True when the link can be opened (available or revision-changed but still present).
    pub target_available: bool,
    /// Deterministic target resolution state.
    pub target_state: DesignBriefLinkTargetState,
}

/// Response to creating a study from a Brief node/step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CreateBriefDesignStudyResponse {
    /// Created Design Studio study (auto-approved brief, generation queued).
    pub study: DesignStudyDetailView,
    /// Persisted and resolved origin link.
    pub brief_link: DesignStudyBriefLinkView,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_design_study_request_validates_strict_fields() {
        let mut request = CreateBriefDesignStudyRequest {
            brief_revision: 1,
            node_id: "task".to_owned(),
            screen: default_screen(),
            state: Metadata::new(),
            title: None,
            brief: None,
        };
        assert!(request.validate().is_ok());
        request.screen = String::new();
        assert!(request.validate().is_err());
        request.screen = default_screen();
        request.node_id = "bad node".to_owned();
        assert!(request.validate().is_err());
        request.node_id = "task".to_owned();
        request.brief_revision = 0;
        assert!(request.validate().is_err());
        request.brief_revision = u64::MAX;
        assert!(request.validate().is_err());
        assert!(
            serde_json::from_value::<CreateBriefDesignStudyRequest>(serde_json::json!({
                "brief_revision": 1,
                "node_id": "task",
                "extra": true
            }))
            .is_err()
        );
        let decoded: CreateBriefDesignStudyRequest = serde_json::from_value(serde_json::json!({
            "brief_revision": 1,
            "node_id": "task"
        }))
        .expect("defaults");
        assert_eq!(decoded.screen, DEFAULT_BRIEF_DESIGN_STUDY_SCREEN);

        let mut state_request = CreateBriefDesignStudyRequest {
            brief_revision: 1,
            node_id: "task".to_owned(),
            screen: default_screen(),
            state: serde_json::json!({
                "selected_node_ids": ["task", "sk"],
                "selected_sketch_id": null
            })
            .as_object()
            .expect("state object")
            .clone(),
            title: None,
            brief: None,
        };
        assert!(state_request.validate().is_ok());
        state_request.state = serde_json::json!({
            "selected_node_ids": "task",
            "selected_sketch_id": "sketch-1"
        })
        .as_object()
        .expect("state object")
        .clone();
        assert!(state_request.validate().is_err());
        state_request.state = serde_json::json!({
            "selected_node_ids": ["task", "bad node"],
            "selected_sketch_id": "sketch-1"
        })
        .as_object()
        .expect("state object")
        .clone();
        assert!(state_request.validate().is_err());
        state_request.state = serde_json::json!({
            "selected_node_ids": ["task"],
            "selected_sketch_id": 42
        })
        .as_object()
        .expect("state object")
        .clone();
        assert!(state_request.validate().is_err());
        let too_many = (0..=MAX_BRIEF_LINK_SELECTED_NODE_IDS)
            .map(|index| format!("node-{index}"))
            .collect::<Vec<_>>();
        state_request.state = serde_json::json!({ "selected_node_ids": too_many })
            .as_object()
            .expect("state object")
            .clone();
        assert!(state_request.validate().is_err());
        state_request.state = Metadata::new();
        state_request.screen = "bad screen".to_owned();
        assert!(state_request.validate().is_err());
        state_request.screen = default_screen();
        state_request.state = serde_json::json!({
            "selected_sketch_id": "../escape"
        })
        .as_object()
        .expect("state object")
        .clone();
        assert!(state_request.validate().is_err());
        state_request.state = serde_json::json!({
            "selected_node_ids": vec!["task"; MAX_BRIEF_LINK_STATE_BYTES]
        })
        .as_object()
        .expect("state object")
        .clone();
        assert!(state_request.validate().is_err());
    }
}
